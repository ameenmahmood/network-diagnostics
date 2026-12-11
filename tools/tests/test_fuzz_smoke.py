"""Real bounded synthetic children verify watchdog/limit/exit ownership contracts."""
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from fuzz_smoke import artifact_size, engine_evidence, supervise


class SmokeSupervisor(unittest.TestCase):
    def run_child(self, program, **limits):
        with tempfile.TemporaryDirectory(prefix="synthetic-fuzz-supervisor-") as directory:
            root = Path(directory)
            sentinel = root / "owner-sentinel"
            sentinel.write_bytes(b"preserve")
            result = supervise([sys.executable, "-B", "-c", program], root,
                               root / "child.log", watchdog=10, **limits)
            self.assertEqual(sentinel.read_bytes(), b"preserve")
            return result

    def test_output_larger_than_pipe_buffer_does_not_deadlock_and_exit_is_preserved(self):
        result = self.run_child("import sys; sys.stdout.write('x'*131072); sys.exit(7)")
        self.assertEqual(result["exit_code"], 7)
        self.assertEqual(result["stop_reason"], "completed")

    def test_watchdog_terminates_and_waits_for_owned_child(self):
        with tempfile.TemporaryDirectory(prefix="synthetic-fuzz-watchdog-") as directory:
            root = Path(directory)
            result = supervise([sys.executable, "-B", "-c", "import time; time.sleep(30)"],
                               root, root / "child.log", watchdog=0.2)
            self.assertEqual(result["stop_reason"], "watchdog")
            self.assertNotEqual(result["exit_code"], 0)

    def test_storage_and_output_breaches_are_distinct(self):
        result = self.run_child("from pathlib import Path; import time; "
                                "Path('artifact').write_bytes(b'x'*8192); time.sleep(30)",
                                storage_limit=1024)
        self.assertEqual(result["stop_reason"], "storage_limit")
        result = self.run_child("import sys,time; sys.stdout.write('x'*8192); "
                                "sys.stdout.flush(); time.sleep(30)", output_limit=1024)
        self.assertEqual(result["stop_reason"], "output_limit")
        self.assertNotEqual(result["exit_code"], 0)

    def test_entry_budget_bounds_scan_work(self):
        with tempfile.TemporaryDirectory(prefix="synthetic-fuzz-entry-budget-") as directory:
            root = Path(directory)
            for index in range(3):
                (root / str(index)).write_bytes(b"synthetic")
            with self.assertRaises(ValueError):
                artifact_size(root, max_entries=2)

    def test_missing_done_or_instrumentation_cannot_claim_engine_evidence(self):
        with tempfile.TemporaryDirectory(prefix="synthetic-fuzz-log-") as directory:
            log = Path(directory) / "engine.log"
            log.write_text("#100 DONE cov: 12 ft: 24\n", encoding="utf-8")
            evidence = engine_evidence(log)
            self.assertEqual(evidence["executions"], 100)
            self.assertFalse(evidence["coverage_counters_loaded"])
            log.write_text("ordinary output\n", encoding="utf-8")
            self.assertIsNone(engine_evidence(log)["executions"])


if __name__ == "__main__":
    unittest.main()
