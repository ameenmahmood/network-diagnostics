"""Regression checks for measurement validity and owned-child limits."""
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import resource_probe as probe
import loopback_resource_probe as loopback


class LoopbackPairs(unittest.TestCase):
    def test_handle_windows_keep_boundaries_and_missing_samples_explicit(self):
        samples = [(0.2, 100), (4.9, 104), (5, 106), (9.9, 108), (30, 109), (60, 120)]
        windows = loopback.summarize_handle_windows(samples, (0, 5, 10, 30, 60))
        self.assertEqual(windows, [
            {"start_seconds": 0, "end_seconds": 5, "samples": 2,
             "handle_count_range": [100, 104], "last_handle_count": 104},
            {"start_seconds": 5, "end_seconds": 10, "samples": 2,
             "handle_count_range": [106, 108], "last_handle_count": 108},
            {"start_seconds": 10, "end_seconds": 30, "samples": 0,
             "handle_count_range": None, "last_handle_count": None},
            {"start_seconds": 30, "end_seconds": 60, "samples": 1,
             "handle_count_range": [109, 109], "last_handle_count": 109},
        ])

    def test_counterbalanced_runs_reverse_order_with_separate_directories(self):
        calls = []

        def run_case(cli, root, mode, interval, processors):
            calls.append((root.name, mode, interval))
            return {
                "coverage": {"missing_due_slots": 0},
                "cpu_percent_of_logical_capacity": 0.2 if mode == "sampled" else 0.1,
                "api_invocations": 60,
                "dispatch_lateness_ms_p95": 12 if mode == "sampled" else 10,
            }

        with tempfile.TemporaryDirectory(prefix="synthetic-loopback-test-") as directory:
            with patch.object(loopback, "run_case", side_effect=run_case):
                pairs = loopback.run_counterbalanced("synthetic-cli", Path(directory), 4)
        self.assertEqual(calls, [
            ("pair-1", "control", None), ("pair-1", "sampled", 0.25),
            ("pair-2", "sampled", 0.25), ("pair-2", "control", None),
        ])
        self.assertEqual([pair["order"] for pair in pairs], [
            ("control", "sampled"), ("sampled", "control"),
        ])
        for pair in pairs:
            self.assertEqual(pair["sampled_minus_control"], {
                "missing_due_slots": 0, "cpu_percentage_points": 0.1,
                "dispatch_lateness_p95_ms": 2,
            })

    def test_incomplete_invocations_and_missing_cpu_do_not_produce_deltas(self):
        cases = {
            "control": {
                "coverage": {"missing_due_slots": 0}, "cpu_percent_of_logical_capacity": 0.1,
                "api_invocations": 60, "dispatch_lateness_ms_p95": 10,
            },
            "sampled": {
                "coverage": {"missing_due_slots": 2}, "cpu_percent_of_logical_capacity": None,
                "api_invocations": 58, "dispatch_lateness_ms_p95": 11,
            },
        }
        self.assertEqual(loopback.compare_pair(cases), {
            "missing_due_slots": 2, "cpu_percentage_points": None,
            "dispatch_lateness_p95_ms": None,
        })


class ProbeContracts(unittest.TestCase):
    def test_session_inspection_reconciles_fixture_counts_and_window(self):
        case = {
            "case": "check-session-4-0", "exit_code": 0, "timed_out": False,
            "output_limited": False,
        }
        payload = {
            "format_version": 1, "status": "passed", "state": "completed",
            "target_count": 4, "observation_count": 4, "event_count": 1,
            "end_coverage": {
                "stop_reason": "duration", "stop_horizon_ns": 1_000_000_000,
                "actual_end_ns": 1_000_000_000, "expected_slots_per_target": 1,
                "missing_due_slots": 0, "coverage_complete": True,
            },
        }
        with tempfile.TemporaryDirectory(prefix="synthetic-probe-test-") as directory:
            root = Path(directory)
            output = root / f"{case['case']}.stdout.json"
            output.write_text(probe.json.dumps(payload), encoding="utf-8")
            probe.validate_result(root, case, "check-session", 4)
            self.assertTrue(case["contract_checked"])
            self.assertEqual(case["session_check_observations"], 4)
            payload["end_coverage"]["expected_slots_per_target"] = 2
            output.write_text(probe.json.dumps(payload), encoding="utf-8")
            with self.assertRaises(ValueError):
                probe.validate_result(root, case.copy(), "check-session", 4)

    def test_source_and_onedrive_are_refused_but_sibling_is_allowed(self):
        repository = Path(tempfile.gettempdir()) / "synthetic-source"
        with self.assertRaises(ValueError):
            probe.check_external(repository / "output", repository)
        with self.assertRaises(ValueError):
            probe.check_external(repository.parent / "OneDrive" / "output", repository)
        sibling = repository.parent / "synthetic-source-external"
        self.assertEqual(probe.check_external(sibling, repository), sibling.resolve())

    def test_bounded_output_read_and_input_hash_detect_change(self):
        with tempfile.TemporaryDirectory(prefix="synthetic-probe-test-") as directory:
            root = Path(directory)
            output = root / "case.stdout.json"
            output.write_text('{"ok":true}', encoding="utf-8")
            self.assertEqual(probe.read_result(root, {"case": "case"}), {"ok": True})
            before = probe.digest(output)
            output.write_text('{"ok":false}', encoding="utf-8")
            self.assertNotEqual(before, probe.digest(output))
            with patch.object(probe, "MAX_OUTPUT_BYTES", 2), self.assertRaises(ValueError):
                probe.read_result(root, {"case": "case"})

    def test_padding_preserves_json_and_refuses_clobber(self):
        with tempfile.TemporaryDirectory(prefix="synthetic-probe-test-") as directory:
            root = Path(directory)
            source, destination = root / "source.json", root / "padded.json"
            source.write_text('{"synthetic":true}', encoding="utf-8")
            before = probe.digest(source)
            probe.padded_copy(source, destination, 4096)
            self.assertEqual(destination.stat().st_size, 4096)
            self.assertEqual(probe.digest(source), before)
            self.assertTrue(probe.json.loads(destination.read_bytes())["synthetic"])
            with self.assertRaises(FileExistsError):
                probe.padded_copy(source, destination, 4096)
            with self.assertRaises(ValueError):
                probe.padded_copy(source, root / "too-small.json", 1)

    @unittest.skipUnless(os.name == "nt", "Windows process counters only")
    def test_denied_counters_remain_missing_with_native_error(self):
        class DeniedCounters:
            def __init__(self, _):
                self.errors = {5}

            def memory(self):
                return None

            def cpu_seconds(self):
                return None

            def close(self):
                pass

        with tempfile.TemporaryDirectory(prefix="synthetic-probe-test-") as directory:
            with patch.object(probe, "WindowsCounters", DeniedCounters):
                result = probe.measure([sys.executable, "-c", "pass"], "denied",
                                       Path(directory), os.environ.copy())
            self.assertIsNone(result["cpu_seconds"])
            self.assertIsNone(result["max_observed_os_peak_working_set_bytes"])
            self.assertIsNone(result["max_sampled_private_bytes"])
            self.assertEqual(result["counter_native_errors"], [5])

    @unittest.skipUnless(os.name == "nt", "Windows process counters only")
    def test_exited_child_output_is_still_checked_for_limits(self):
        with tempfile.TemporaryDirectory(prefix="synthetic-probe-test-") as directory:
            with patch.object(probe, "MAX_OUTPUT_BYTES", 16):
                result = probe.measure([sys.executable, "-c", "print('x' * 128)"], "output",
                                       Path(directory), os.environ.copy())
            self.assertTrue(result["output_limited"])

    @unittest.skipUnless(os.name == "nt", "Windows process counters only")
    def test_real_owned_process_counters_and_timeout_are_explicit(self):
        with tempfile.TemporaryDirectory(prefix="synthetic-probe-test-") as directory:
            root = Path(directory)
            # A sleeping child gives the query-only handle a stable read window.
            handles = []
            result = probe.measure([sys.executable, "-c", "import time; time.sleep(0.1)"],
                                   "counter", root, os.environ.copy(),
                                   observe=lambda _, counters, __: handles.append(counters.handle_count()))
            self.assertEqual(result["exit_code"], 0)
            self.assertFalse(result["timed_out"])
            self.assertIsNotNone(result["cpu_seconds"])
            self.assertGreater(result["memory_samples"], 0)
            self.assertGreater(result["max_observed_os_peak_working_set_bytes"], 0)
            self.assertGreater(result["max_observed_os_peak_commit_bytes"], 0)
            self.assertTrue(any(value is not None and value > 0 for value in handles))
            with patch.object(probe, "TIMEOUT_SECONDS", 0.05):
                limited = probe.measure([sys.executable, "-c", "import time; time.sleep(10)"],
                                        "timeout", root, os.environ.copy())
            self.assertTrue(limited["timed_out"])
            self.assertNotEqual(limited["exit_code"], 0)

    @unittest.skipUnless(os.name == "nt", "Windows process counters only")
    def test_wait_only_control_collects_cpu_without_periodic_memory_queries(self):
        with tempfile.TemporaryDirectory(prefix="synthetic-probe-test-") as directory:
            with patch.object(probe.WindowsCounters, "memory", side_effect=AssertionError):
                result = probe.measure([sys.executable, "-c", "pass"], "control", Path(directory),
                                       os.environ.copy(), sample_interval=None)
            self.assertEqual(result["exit_code"], 0)
            self.assertIsNotNone(result["cpu_seconds"])
            self.assertEqual(result["memory_samples"], 0)
            self.assertIsNone(result["max_sampled_private_bytes"])


if __name__ == "__main__":
    unittest.main()
