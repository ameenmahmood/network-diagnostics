"""Regression checks for measurement validity and owned-child limits."""
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import resource_probe as probe


class ProbeContracts(unittest.TestCase):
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
