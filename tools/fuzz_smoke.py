"""Explicit Windows-only synthetic fuzz smoke; no install/build/network commands.

Launch only the two prebuilt adapters, sequentially. Logs/corpora stay in a fresh
external directory. Limits are polled safeguards, not kernel resource quotas.
"""
import argparse
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import time

from resource_probe import WindowsCounters, check_external, digest

MIB = 1024 * 1024
TARGETS = ("recording_parse", "recording_replay")
MAX_BYTES = 256 * MIB
MAX_LOG_BYTES = 8 * MIB
MAX_ENTRIES = 25000
WATCHDOG_SECONDS = 90
POLL_SECONDS = 0.02


def artifact_size(root, max_entries=MAX_ENTRIES):
    """Bound scan work; never follow links/reparse points from generated data."""
    pending, total, entries = [root], 0, 0
    while pending:
        with os.scandir(pending.pop()) as children:
            for child in children:
                entries += 1
                if entries > max_entries:
                    raise ValueError("campaign entry limit exceeded")
                info = child.stat(follow_symlinks=False)
                if child.is_symlink() or getattr(info, "st_file_attributes", 0) & 0x400:
                    raise ValueError("campaign link/reparse point refused")
                if child.is_dir(follow_symlinks=False):
                    pending.append(Path(child.path))
                elif child.is_file(follow_symlinks=False):
                    total += info.st_size
                else:
                    raise ValueError("campaign file type refused")
    return total


def supervise(command, root, log, *, env=None, watchdog=WATCHDOG_SECONDS,
              storage_limit=MAX_BYTES, output_limit=MAX_LOG_BYTES):
    """Own one direct child, its log and a separate query-only counter handle.

    The production caller disables libFuzzer workers/fork mode. Kill/wait only
    this child on every exceptional path; never enumerate unrelated processes.
    File redirection avoids pipe deadlock and introduces no in-memory queue.
    """
    start = time.perf_counter()
    reason, maxima, samples, cpu, errors = "completed", {}, 0, None, []
    counters = None
    with log.open("xb") as output:
        with subprocess.Popen(command, cwd=root, env=env, stdin=subprocess.DEVNULL,
                              stdout=output, stderr=subprocess.STDOUT, shell=False,
                              creationflags=subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0) as child:
            try:
                if os.name == "nt":
                    counters = WindowsCounters(child.pid)
                while True:
                    if counters is not None:
                        memory = counters.memory()
                        if memory is not None:
                            samples += 1
                            for name, value in memory.items():
                                maxima[name] = max(maxima.get(name, 0), value)
                    if artifact_size(root) > storage_limit:
                        reason = "storage_limit"
                    elif log.stat().st_size > output_limit:
                        reason = "output_limit"
                    elif time.perf_counter() - start >= watchdog:
                        reason = "watchdog"
                    if reason != "completed" or child.poll() is not None:
                        break
                    time.sleep(POLL_SECONDS)
            finally:
                try:
                    if child.poll() is None:
                        child.kill()
                    child.wait(timeout=5)
                    if counters is not None:
                        cpu = counters.cpu_seconds()
                finally:
                    if counters is not None:
                        counters.close()
                        errors = sorted(counters.errors)
    return {"exit_code": child.returncode, "stop_reason": reason,
            "wall_seconds": round(time.perf_counter() - start, 6),
            "cpu_seconds": cpu, "memory_samples": samples,
            "max_observed_os_peak_working_set_bytes": maxima.get("os_peak_working_set_bytes"),
            "max_observed_os_peak_commit_bytes": maxima.get("os_peak_commit_bytes"),
            "max_sampled_private_bytes": maxima.get("sampled_private_bytes"),
            "counter_errors": errors, "artifact_bytes": artifact_size(root)}


def engine_evidence(log):
    # Read only a bounded tail. Raw source bytes/stack traces stay in local logs.
    with log.open("rb") as stream:
        stream.seek(max(0, log.stat().st_size - MAX_LOG_BYTES))
        text = stream.read(MAX_LOG_BYTES).decode("utf-8", errors="replace")
    final = re.findall(r"#(\d+)\s+DONE\s+cov:\s*(\d+)\s+ft:\s*(\d+)", text)
    return {"coverage_counters_loaded": bool(re.search(r"Loaded \d+ modules.*inline 8-bit counters", text)),
            "executions": int(final[-1][0]) if final else None,
            "final_coverage_counter": int(final[-1][1]) if final else None,
            "final_feature_counter": int(final[-1][2]) if final else None,
            "done_record_present": bool(final)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary-dir", type=Path, required=True)
    args = parser.parse_args()
    if os.name != "nt":
        raise ValueError("native Windows adapters required; helper contracts are portable")
    repository = Path(__file__).resolve().parent.parent
    binary_dir = check_external(args.binary_dir, repository)
    binaries = {target: (binary_dir / f"{target}.exe").resolve(strict=True) for target in TARGETS}
    if any(not binary.is_relative_to(binary_dir) for binary in binaries.values()):
        raise ValueError("binary escaped selected external build directory")
    parent = check_external(Path(os.environ["LOCALAPPDATA"]) /
                            "NetworkDiagnosticDev/fuzz/campaigns", repository)
    parent.mkdir(parents=True, exist_ok=True)
    root = Path(tempfile.mkdtemp(prefix="smoke-", dir=parent))
    report = {"campaign_version": 1, "kind": "bounded_synthetic_coverage_smoke",
              "status": "in_progress",
              "utc_anchor": datetime.now(timezone.utc).isoformat(),
              "oracle_sha256": digest(repository / "tools/fuzz_oracles.rs"),
              "limits": {"input_bytes": MIB, "engine_seconds": 60, "executions": 10000,
                         "per_input_seconds": 5, "engine_rss_mib": 512,
                         "watchdog_seconds": WATCHDOG_SECONDS, "storage_bytes": MAX_BYTES,
                         "log_bytes_per_target": MAX_LOG_BYTES, "scan_entries": MAX_ENTRIES},
              "results": []}
    # A setup/launch exception leaves an explicitly incomplete summary.
    (root / "summary.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    env = os.environ.copy()
    env["ASAN_OPTIONS"] = "abort_on_error=1"
    for index, target in enumerate(TARGETS):
        corpus, artifacts = root / target / "corpus", root / target / "artifacts"
        corpus.mkdir(parents=True)
        artifacts.mkdir()
        # Fresh committed synthetic inputs only; never adopt a prior corpus.
        for name in ("redacted", "sensitive", "gap", "invalid"):
            data = (repository / "tools/fuzz_templates/seeds" / f"{name}.json").read_bytes()
            if len(data) > 65536:
                raise ValueError("synthetic seed size exceeded")
            (corpus / name).write_bytes(data)
        (corpus / "empty").write_bytes(b"")
        (corpus / "truncated").write_bytes(b"{")
        log = root / target / "engine.log"
        command = [str(binaries[target]), str(corpus), "-max_len=1048576",
                   "-max_total_time=60", "-runs=10000", "-timeout=5", "-rss_limit_mb=512",
                   "-jobs=0", "-workers=0", "-fork=0", "-print_final_stats=1",
                   f"-seed={20261210 + index}", f"-artifact_prefix={artifacts.as_posix()}/"]
        result = supervise(command, root, log, env=env)
        result.update(engine_evidence(log))
        result.update({"target": target, "binary_sha256": digest(binaries[target]),
                       "artifact_count": len(list(artifacts.iterdir()))})
        result["passed"] = (result["exit_code"] == 0 and result["stop_reason"] == "completed"
                            and result["coverage_counters_loaded"] and result["done_record_present"]
                            and result["artifact_count"] == 0)
        report["results"].append(result)
        report["status"] = ("stopped" if not result["passed"] else
                            "completed" if len(report["results"]) == len(TARGETS) else "in_progress")
        (root / "summary.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
        print(json.dumps(result))
        if not result["passed"]:
            print(f"Stopped; inspect private campaign: {root}", file=sys.stderr)
            return 1
    print(f"Bounded smoke completed; private campaign: {root}")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, subprocess.SubprocessError):
        print("Fuzz smoke infrastructure failed; artifacts preserved locally.", file=sys.stderr)
        sys.exit(1)
