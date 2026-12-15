"""Measure resource use during bounded Windows loopback recordings."""

import argparse
import json
import math
import os
from pathlib import Path
import sys
import tempfile

from resource_probe import MAX_OUTPUT_BYTES, check_external, digest, measure, read_result


DURATION_SECONDS = 30
SAMPLE_INTERVAL_SECONDS = 0.25
WARMUP_SECONDS = 5
PAIR_ORDERS = (("control", "sampled"), ("sampled", "control"))
HANDLE_WINDOW_BOUNDARIES = (0, 5, 10, 30, 60, 90, 120, 150, 180)


def checked_child(cli, args, label, root, env, **measurement):
    result = measure([cli, *args], label, root, env, **measurement)
    if result["exit_code"] or result["timed_out"] or result["output_limited"]:
        raise ValueError(f"{label} exceeded its budget or exited unsuccessfully")
    return result


def nearest_rank_p95(values):
    return sorted(values)[math.ceil(len(values) * 0.95) - 1] if values else None


def summarize_handle_windows(samples, boundaries):
    windows = []
    for start, end in zip(boundaries, boundaries[1:]):
        counts = [count for elapsed, count in samples if start <= elapsed < end]
        windows.append({
            "start_seconds": start,
            "end_seconds": end,
            "samples": len(counts),
            "handle_count_range": [min(counts), max(counts)] if counts else None,
            "last_handle_count": counts[-1] if counts else None,
        })
    return windows


def run_case(cli, parent, name, sample_interval, logical_processors, *,
             duration_seconds=DURATION_SECONDS, handle_boundaries=()):
    root = parent / name
    root.mkdir()
    env = dict(os.environ, LOCALAPPDATA=str(root))
    steady_memory = []
    handle_samples = []
    handle_start = handle_boundaries[0] if handle_boundaries else WARMUP_SECONDS

    def observe(elapsed, counters, memory):
        if WARMUP_SECONDS <= elapsed < duration_seconds and memory is not None:
            steady_memory.append(memory["sampled_private_bytes"])
        if handle_start <= elapsed < duration_seconds:
            handle_count = counters.handle_count()
            if handle_count is not None:
                handle_samples.append((elapsed, handle_count))

    monitor = checked_child(cli, ["monitor", "--target", "127.0.0.1", "--target", "::1",
                                  "--interval-ms", "1000", "--timeout-ms", "2000",
                                  "--duration", str(duration_seconds)], "monitor", root, env,
                            sample_interval=sample_interval,
                            observe=observe if sample_interval is not None else None,
                            timeout_seconds=duration_seconds + 30)
    prefix = "Session saved: "
    stdout = (root / "monitor.stdout.json").read_text(encoding="utf-8")
    sessions = [line.removeprefix(prefix) for line in stdout.splitlines() if line.startswith(prefix)]
    if len(sessions) != 1:
        raise ValueError("the monitor did not report exactly one saved session")

    export = root / "recording.json"
    checked_child(cli, ["export", sessions[0], "--output", export], "export", root, env,
                  sample_interval=None)
    if export.stat().st_size > MAX_OUTPUT_BYTES:
        raise ValueError("export exceeded the read budget")
    recording = json.loads(export.read_bytes())
    verified = checked_child(cli, ["replay", "--input", export], "replay", root, env,
                             sample_interval=None)
    replay = read_result(root, verified)
    coverage = replay["coverage"]
    if (replay["redacted"] is not True or replay["target_count"] != 2
            or coverage["status"] != "recorded_window" or not coverage["full_configured_duration"]
            or coverage["expected_slots_per_target"] != duration_seconds):
        raise ValueError("replay did not reconcile the configured loopback window")
    observations = recording["observations"]
    lateness_ms = [(row["dispatched_ns"] - row["scheduled_due_ns"]) / 1_000_000
                   for row in observations if row["dispatched_ns"] is not None]
    cpu = monitor["cpu_seconds"]
    early = summarize_handle_windows(handle_samples, (WARMUP_SECONDS, 2 * WARMUP_SECONDS))[0]
    late = summarize_handle_windows(handle_samples, (duration_seconds - WARMUP_SECONDS, duration_seconds))[0]
    result = {
        "process": monitor,
        "cpu_percent_of_logical_capacity": (
            100 * cpu / (monitor["wall_seconds"] * logical_processors)
            if cpu is not None and logical_processors else None
        ),
        "private_bytes_p95_after_warmup": nearest_rank_p95(steady_memory),
        "handle_count_early_range": early["handle_count_range"],
        "handle_count_late_range": late["handle_count_range"],
        "coverage": coverage,
        "observations": len(observations),
        "api_invocations": len(lateness_ms),
        "replies": sum(row["outcome"] == "reply" for row in observations),
        "scheduling_impaired": sum(row["scheduling_impaired"] for row in observations),
        "dispatch_lateness_ms_p95": nearest_rank_p95(lateness_ms),
    }
    if handle_boundaries:
        result["handle_windows"] = summarize_handle_windows(handle_samples, handle_boundaries)
    return result


def run_pair(cli, root, order, logical_processors):
    return {
        mode: run_case(cli, root, mode, SAMPLE_INTERVAL_SECONDS if mode == "sampled" else None,
                       logical_processors)
        for mode in order
    }


def compare_pair(cases):
    control = cases["control"]
    sampled = cases["sampled"]
    missing_slots = sampled["coverage"]["missing_due_slots"] - control["coverage"]["missing_due_slots"]
    control_cpu = control["cpu_percent_of_logical_capacity"]
    sampled_cpu = sampled["cpu_percent_of_logical_capacity"]
    complete_dispatch = 2 * DURATION_SECONDS
    matched_invocations = control["api_invocations"] == sampled["api_invocations"] == complete_dispatch
    return {
        "missing_due_slots": missing_slots,
        "cpu_percentage_points": sampled_cpu - control_cpu
        if sampled_cpu is not None and control_cpu is not None else None,
        "dispatch_lateness_p95_ms": (
            sampled["dispatch_lateness_ms_p95"] - control["dispatch_lateness_ms_p95"]
            if matched_invocations else None
        ),
    }


def run_counterbalanced(cli, root, logical_processors):
    pairs = []
    for index, order in enumerate(PAIR_ORDERS, start=1):
        pair_root = root / f"pair-{index}"
        pair_root.mkdir()
        cases = run_pair(cli, pair_root, order, logical_processors)
        pairs.append({"order": order, "cases": cases, "sampled_minus_control": compare_pair(cases)})
    return pairs


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", required=True, type=Path, help="path to the built release CLI")
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--counterbalanced", action="store_true",
                       help="run two pairs in reversed order (four 30-second recordings)")
    modes.add_argument("--handle-trend", action="store_true",
                       help="report handle counts by window during one three-minute recording")
    args = parser.parse_args()
    if sys.platform != "win32":
        parser.error("the loopback resource experiment requires Windows")
    cli = args.cli.resolve()
    if not cli.is_file():
        parser.error("build the release Windows CLI before running the experiment")
    repository = Path(__file__).resolve().parents[1]
    parent = check_external(Path(tempfile.gettempdir()), repository)
    logical_processors = os.cpu_count()
    duration = HANDLE_WINDOW_BOUNDARIES[-1] if args.handle_trend else DURATION_SECONDS
    report = {
        "windows_build": sys.getwindowsversion().build,
        "cli_sha256": digest(cli),
        "logical_processors": logical_processors,
        "duration_seconds_per_case": duration,
        "sample_interval_seconds": SAMPLE_INTERVAL_SECONDS,
    }
    with tempfile.TemporaryDirectory(prefix="nd-loopback-resources-", dir=parent) as directory:
        root = Path(directory)
        if args.handle_trend:
            report["sampled"] = run_case(cli, root, "sampled", SAMPLE_INTERVAL_SECONDS, logical_processors,
                                         duration_seconds=duration, handle_boundaries=HANDLE_WINDOW_BOUNDARIES)
        elif args.counterbalanced:
            report["pairs"] = run_counterbalanced(cli, root, logical_processors)
        else:
            report.update(run_pair(cli, root, PAIR_ORDERS[0], logical_processors))
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError, TypeError):
        print("The loopback resource experiment failed. Raw child output was suppressed.", file=sys.stderr)
        sys.exit(1)
