"""Explicit bounded offline Windows experiment, not a stress/soak benchmark.

Uses only stdlib and existing release binaries. Generated artifacts stay under
LOCALAPPDATA/NetworkDiagnosticDev/resource-probes. No network or cleanup command.
"""
import argparse
import ctypes
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time

MIB = 1024 * 1024
MAX_ARTIFACT_BYTES = 512 * MIB
MAX_OUTPUT_BYTES = 8 * MIB
REPLAY_LIMIT = 64 * MIB
TIMEOUT_SECONDS = 60
SAMPLE_SECONDS = 0.01
FIXTURE_SESSION = "synthetic-resource-v1"


class MemoryCounters(ctypes.Structure):
    _fields_ = [("cb", ctypes.c_uint32), ("PageFaultCount", ctypes.c_uint32)] + [
        (name, ctypes.c_size_t) for name in (
            "PeakWorkingSetSize", "WorkingSetSize", "QuotaPeakPagedPoolUsage",
            "QuotaPagedPoolUsage", "QuotaPeakNonPagedPoolUsage",
            "QuotaNonPagedPoolUsage", "PagefileUsage", "PeakPagefileUsage", "PrivateUsage",
        )
    ]


class WindowsCounters:
    """Own one query-only process handle; never retain pointers across API calls.

    Popen owns its separate launch/wait handle. Close only our OpenProcess handle
    after the final synchronous memory/CPU query, including error/timeout paths.
    Denied/missing counters are None plus numeric errors, never synthetic zeroes.
    """
    def __init__(self, pid):
        self.kernel = ctypes.WinDLL("kernel32", use_last_error=True)
        self.kernel.OpenProcess.argtypes = [ctypes.c_uint32, ctypes.c_int, ctypes.c_uint32]
        self.kernel.OpenProcess.restype = ctypes.c_void_p
        self.kernel.CloseHandle.argtypes = [ctypes.c_void_p]
        self.kernel.CloseHandle.restype = ctypes.c_int
        self.kernel.K32GetProcessMemoryInfo.argtypes = [
            ctypes.c_void_p, ctypes.POINTER(MemoryCounters), ctypes.c_uint32]
        self.kernel.K32GetProcessMemoryInfo.restype = ctypes.c_int
        self.kernel.GetProcessTimes.argtypes = [ctypes.c_void_p] + [
            ctypes.POINTER(ctypes.c_uint64)] * 4
        self.kernel.GetProcessTimes.restype = ctypes.c_int
        self.kernel.GetProcessHandleCount.argtypes = [ctypes.c_void_p, ctypes.POINTER(ctypes.c_uint32)]
        self.kernel.GetProcessHandleCount.restype = ctypes.c_int
        self.errors = set()
        self.handle = self.kernel.OpenProcess(0x1000, False, pid)
        if not self.handle:
            self.errors.add(ctypes.get_last_error())

    def memory(self):
        if not self.handle:
            return None
        counters = MemoryCounters()
        counters.cb = ctypes.sizeof(counters)
        if not self.kernel.K32GetProcessMemoryInfo(self.handle, ctypes.byref(counters), counters.cb):
            self.errors.add(ctypes.get_last_error())
            return None
        return {
            "os_peak_working_set_bytes": counters.PeakWorkingSetSize,
            "os_peak_commit_bytes": counters.PeakPagefileUsage,
            "sampled_private_bytes": counters.PrivateUsage,
        }

    def cpu_seconds(self):
        if not self.handle:
            return None
        values = [ctypes.c_uint64() for _ in range(4)]
        if not self.kernel.GetProcessTimes(self.handle, *[ctypes.byref(v) for v in values]):
            self.errors.add(ctypes.get_last_error())
            return None
        return (values[2].value + values[3].value) / 10_000_000

    def handle_count(self):
        if not self.handle:
            return None
        value = ctypes.c_uint32()
        if not self.kernel.GetProcessHandleCount(self.handle, ctypes.byref(value)):
            self.errors.add(ctypes.get_last_error())
            return None
        return value.value

    def close(self):
        if self.handle:
            if not self.kernel.CloseHandle(self.handle):
                self.errors.add(ctypes.get_last_error())
            self.handle = None


def digest(path):
    result = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(MIB), b""):
            result.update(block)
    return result.hexdigest()


def check_external(path, repository):
    resolved = path.resolve()
    if resolved.is_relative_to(repository.resolve()) or any(
            "onedrive" in part.lower() for part in resolved.parts):
        raise ValueError("experiment output must be outside source/OneDrive")
    return resolved


def artifact_bytes(root):
    # Only the freshly allocated experiment directory, never the source tree.
    total = sum(p.stat().st_size for p in root.rglob("*") if p.is_file())
    if total > MAX_ARTIFACT_BYTES:
        raise ValueError("experiment artifact budget exceeded")
    return total


def measure(command, label, root, env, *, sample_interval=SAMPLE_SECONDS, observe=None,
            timeout_seconds=None):
    output = root / f"{label}.stdout.json"
    error = root / f"{label}.stderr.txt"
    maxima = {}
    samples = 0
    timed_out = False
    output_limited = False
    timeout = TIMEOUT_SECONDS if timeout_seconds is None else timeout_seconds
    start = time.perf_counter()
    # File redirection avoids pipe deadlock. Child output is also watched/capped;
    # this is cooperative monitoring, not a kernel-enforced filesystem quota.
    with output.open("xb") as out, error.open("xb") as err:
        with subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=out, stderr=err,
                              env=env, shell=False, creationflags=subprocess.CREATE_NO_WINDOW) as child:
            counters = WindowsCounters(child.pid)
            try:
                while True:
                    memory = counters.memory() if sample_interval is not None else None
                    if memory is not None:
                        samples += 1
                        for name, value in memory.items():
                            maxima[name] = max(maxima.get(name, 0), value)
                    output_limited = output.stat().st_size + error.stat().st_size > MAX_OUTPUT_BYTES
                    if child.poll() is not None:
                        break
                    elapsed = time.perf_counter() - start
                    remaining = timeout - elapsed
                    timed_out = remaining <= 0
                    if timed_out or output_limited:
                        child.kill()  # Only the process created above.
                        child.wait()
                        break
                    if observe is not None:
                        observe(elapsed, counters, memory)
                    if sample_interval is None:
                        # The control waits without periodic memory/handle queries.
                        try:
                            child.wait(timeout=remaining)
                        except subprocess.TimeoutExpired:
                            timed_out = True
                            child.kill()
                            child.wait()
                        output_limited = output.stat().st_size + error.stat().st_size > MAX_OUTPUT_BYTES
                        break
                    time.sleep(min(sample_interval, remaining))
                cpu = counters.cpu_seconds()
            finally:
                if child.poll() is None:
                    child.kill()
                    child.wait()
                counters.close()
    wall = time.perf_counter() - start
    # Never copy imported text, native messages, paths or environment into report.
    return {
        "case": label, "exit_code": child.returncode,
        "wall_seconds": round(wall, 6), "cpu_seconds": cpu,
        "max_observed_os_peak_working_set_bytes": maxima.get("os_peak_working_set_bytes"),
        "max_observed_os_peak_commit_bytes": maxima.get("os_peak_commit_bytes"),
        "max_sampled_private_bytes": maxima.get("sampled_private_bytes"),
        "memory_samples": samples, "counter_native_errors": sorted(counters.errors),
        "timed_out": timed_out, "output_limited": output_limited,
    }


def read_result(root, result):
    path = root / f"{result['case']}.stdout.json"
    if path.stat().st_size > MAX_OUTPUT_BYTES:
        raise ValueError("output exceeded read budget")
    return json.loads(path.read_text(encoding="utf-8"))


def validate_result(root, result, kind, rows, expected_groups=4, expected_events=1,
                    expected_replies=None):
    if result["timed_out"] or result["output_limited"]:
        raise ValueError("owned child exceeded experiment budget")
    if kind == "oversize":
        error_path = root / f"{result['case']}.stderr.txt"
        error = error_path.read_bytes() if error_path.stat().st_size < 256 else b""
        valid = (result["exit_code"] != 0
                 and (root / f"{result['case']}.stdout.json").stat().st_size == 0
                 and b"recording exceeds the 64 MiB input limit" in error)
        if not valid:
            raise ValueError("oversized input did not produce the bounded rejection")
        result["contract_checked"] = True
        return
    value = read_result(root, result)
    if kind == "fixture":
        valid = result["exit_code"] == 0 and value == {
            "fixture_version": 1, "provenance": "synthetic", "rows": rows}
    elif kind == "dense_fixture":
        valid = result["exit_code"] == 0 and value == {
            "fixture_version": 1, "provenance": "synthetic", "rows": 16384,
            "shape": "dense_paths_events_v1", "groups": 4096, "events": 65536}
    elif kind == "replay":
        replies = rows if expected_replies is None else expected_replies
        valid = (result["exit_code"] == 0 and value["observation_count"] == rows
                 and value["provenance"] == "replay"
                 and value["reported_source_provenance"] == "synthetic"
                 and len(value["groups"]) == expected_groups
                 and value["recorded_event_count"] == expected_events
                 and value["coverage"]["complete_within_window"] is True
                 and sum(g["raw"]["replies"] for g in value["groups"]) == replies
                 and sum(g["raw"]["timeouts"] for g in value["groups"]) == rows - replies
                 and all(g["raw"]["other"] == 0 for g in value["groups"]))
        result["replay_groups"] = len(value["groups"])
        result["replay_events"] = value["recorded_event_count"]
    elif kind == "check":
        valid = ((value["status"] == "passed" and result["exit_code"] == 0)
                 or (value["status"] == "inconclusive"
                     and value["reason"] == "budget_exhausted" and result["exit_code"] != 0))
        result["check_status"] = value["status"]
        result["check_reason"] = value["reason"]
    elif kind == "check-session":
        horizon = (rows // 4) * 1_000_000_000
        valid = result["exit_code"] == 0 and value == {
            "format_version": 1, "status": "passed", "state": "completed",
            "target_count": 4, "observation_count": rows, "event_count": 1,
            "end_coverage": {
                "stop_reason": "duration", "stop_horizon_ns": horizon,
                "actual_end_ns": horizon, "expected_slots_per_target": rows // 4,
                "missing_due_slots": 0, "coverage_complete": True,
            },
        }
        result["session_check_status"] = value["status"]
        result["session_check_observations"] = value["observation_count"]
    else:
        entries = value["entries"]
        valid = (result["exit_code"] == 0 and len(entries) == 2
                 and all(e["validation"] in ("legacy", "not_checked") for e in entries)
                 and all(e["inspection"]["status"] in ("passed", "inconclusive") for e in entries))
        result["inspection_statuses"] = [e["inspection"]["status"] for e in entries]
        result["inspection_reasons"] = [e["inspection"]["reason"] for e in entries]
    if not valid:
        raise ValueError("synthetic command result did not meet the declared contract")
    result["contract_checked"] = True


def padded_copy(source, destination, size):
    if source.stat().st_size > size:
        raise ValueError("source already exceeds padding target")
    with source.open("rb") as input_file, destination.open("xb") as output:
        shutil.copyfileobj(input_file, output, MIB)
        remaining = size - output.tell()
        while remaining:
            block = min(remaining, MIB)
            output.write(b" " * block)
            remaining -= block


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", required=True, type=Path)
    parser.add_argument("--fixture", required=True, type=Path)
    parser.add_argument("--quick", action="store_true", help="small harness smoke instead of size series")
    args = parser.parse_args()
    if os.name != "nt":
        parser.error("Windows measurement only; portable helper tests remain available")
    repository = Path(__file__).resolve().parent.parent
    parent = check_external(Path(os.environ["LOCALAPPDATA"]) / "NetworkDiagnosticDev/resource-probes", repository)
    parent.mkdir(parents=True, exist_ok=True)
    if shutil.disk_usage(parent).free < 2 * 1024 * MIB:
        raise ValueError("experiment requires at least 2 GiB free space")
    root = Path(tempfile.mkdtemp(prefix="synthetic-v3-", dir=parent))
    binaries = {key: value.resolve(strict=True) for key, value in {
        "cli": args.cli, "fixture": args.fixture}.items()}
    report = {"experiment_version": 3, "provenance": "synthetic",
              "utc_started": datetime.now(timezone.utc).isoformat(),
              "binary_sha256": {key: digest(path) for key, path in binaries.items()},
              "sample_interval_seconds": SAMPLE_SECONDS, "cases": [], "fixtures": []}
    rows_series = [256, 1024] if args.quick else [1024, 16384, 131072]
    repetitions = 1 if args.quick else 3
    baseline_env = os.environ.copy()
    for rows in rows_series:
        fixture_root = root / f"rows-{rows}"
        env = baseline_env | {"LOCALAPPDATA": str(fixture_root)}
        generated = measure([str(binaries["fixture"]), str(fixture_root), str(rows)],
                            f"fixture-{rows}", root, env)
        validate_result(root, generated, "fixture", rows)
        report["cases"].append(generated)
        database = fixture_root / "NetworkDiagnostic/data/sessions.sqlite"
        recording = fixture_root / "recording.json"
        copies = [database.with_name(f"sessions.sqlite.pre-v2-{n:x}.sqlite") for n in (1, 2)]
        if artifact_bytes(root) + 2 * database.stat().st_size > MAX_ARTIFACT_BYTES:
            raise ValueError("backup copies would exceed experiment artifact budget")
        for path in copies:
            shutil.copyfile(database, path)
        tracked = [database, recording, *copies]
        before = [digest(path) for path in tracked]
        report["fixtures"].append({"rows": rows, "database_bytes": database.stat().st_size,
                                   "recording_bytes": recording.stat().st_size, "backup_count": 2})
        artifact_bytes(root)
        for attempt in range(repetitions):
            for kind, command in (
                ("check", ["storage", "check"]),
                ("check-session", ["storage", "check-session", FIXTURE_SESSION]),
                ("replay", ["replay", "--input", str(recording)]),
                ("inventory", ["storage", "backups", "list"]),
            ):
                result = measure([str(binaries["cli"]), *command], f"{kind}-{rows}-{attempt}", root, env)
                validate_result(root, result, kind, rows)
                report["cases"].append(result)
                artifact_bytes(root)
        if before != [digest(path) for path in tracked]:
            raise ValueError("read command changed a synthetic input")
    if not args.quick:
        # Valid trailing whitespace tests the whole-file byte boundary without
        # adding records, invented network activity or a second semantic corpus.
        if artifact_bytes(root) + 2 * REPLAY_LIMIT + 1 > MAX_ARTIFACT_BYTES:
            raise ValueError("boundary files would exceed experiment artifact budget")
        boundary = root / "at-replay-limit.json"
        oversized = root / "over-replay-limit.json"
        padded_copy(recording, boundary, REPLAY_LIMIT)
        padded_copy(recording, oversized, REPLAY_LIMIT + 1)
        before = [digest(path) for path in (boundary, oversized)]
        no_runtime = root / "replay-must-not-create-runtime"
        env = baseline_env | {"LOCALAPPDATA": str(no_runtime)}
        for attempt in range(repetitions):
            result = measure([str(binaries["cli"]), "replay", "--input", str(boundary)],
                             f"replay-byte-limit-{attempt}", root, env)
            validate_result(root, result, "replay", rows_series[-1])
            report["cases"].append(result)
        result = measure([str(binaries["cli"]), "replay", "--input", str(oversized)],
                         "replay-oversize", root, env)
        validate_result(root, result, "oversize", rows_series[-1])
        report["cases"].append(result)
        if no_runtime.exists() or before != [digest(path) for path in (boundary, oversized)]:
            raise ValueError("boundary replay changed input/runtime")
        report["replay_boundary_bytes"] = [REPLAY_LIMIT, REPLAY_LIMIT + 1]
        report["boundary_runtime_absent"] = True
        if artifact_bytes(root) + 16 * MIB + repetitions * MAX_OUTPUT_BYTES > MAX_ARTIFACT_BYTES:
            raise ValueError("dense shape would exceed experiment artifact budget")
        dense_root = root / "dense-paths-events"
        dense_runtime = dense_root / "must-not-create-runtime"
        env = baseline_env | {"LOCALAPPDATA": str(dense_runtime)}
        generated = measure([str(binaries["fixture"]), str(dense_root), "16384", "dense"],
                            "dense-fixture", root, env)
        validate_result(root, generated, "dense_fixture", 16384)
        report["cases"].append(generated)
        dense_recording = dense_root / "recording.json"
        if dense_recording.stat().st_size > 16 * MIB:
            raise ValueError("dense input exceeded its declared fixture bound")
        before = digest(dense_recording)
        for attempt in range(repetitions):
            result = measure([str(binaries["cli"]), "replay", "--input", str(dense_recording)],
                             f"dense-replay-{attempt}", root, env)
            validate_result(root, result, "replay", 16384, expected_groups=4096,
                            expected_events=65536, expected_replies=12288)
            report["cases"].append(result)
            artifact_bytes(root)
        if dense_runtime.exists() or digest(dense_recording) != before:
            raise ValueError("dense replay changed input/runtime")
        report["dense_shape"] = {"shape_version": 1, "rows": 16384, "groups": 4096,
                                 "events": 65536, "input_bytes": dense_recording.stat().st_size}
        report["dense_runtime_absent"] = True
    report["inputs_unchanged"] = True
    report["artifact_bytes"] = artifact_bytes(root)
    report["utc_finished"] = datetime.now(timezone.utc).isoformat()
    with (root / "report.json").open("x", encoding="utf-8") as output:
        json.dump(report, output, indent=2)
        output.write("\n")
    print(f"Synthetic resource report: {root / 'report.json'}")
    print("No probes, pruning, real diagnostic data or system changes. Artifacts retained locally.")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, KeyError, TypeError):
        print("Synthetic experiment failed; local artifacts retained. No imported error text emitted.", file=sys.stderr)
        sys.exit(1)
