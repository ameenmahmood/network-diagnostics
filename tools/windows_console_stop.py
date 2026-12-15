"""Run the Windows CLI's Ctrl+C path in a private, loopback-only console."""

import argparse
from contextlib import closing
import ctypes
from ctypes import wintypes
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile
import time


PLANNED_SECONDS = 45
READY_SECONDS = 15
STOP_SECONDS = 5
TARGETS = {"t0", "t1"}


def send_ctrl_c(child):
    """Attach the detached worker to the console of its own monitor child."""
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel.AttachConsole.argtypes = [wintypes.DWORD]
    kernel.AttachConsole.restype = wintypes.BOOL
    kernel.GetConsoleProcessList.argtypes = [ctypes.POINTER(wintypes.DWORD), wintypes.DWORD]
    kernel.GetConsoleProcessList.restype = wintypes.DWORD
    kernel.SetConsoleCtrlHandler.argtypes = [ctypes.c_void_p, wintypes.BOOL]
    kernel.SetConsoleCtrlHandler.restype = wintypes.BOOL
    kernel.GenerateConsoleCtrlEvent.argtypes = [wintypes.DWORD, wintypes.DWORD]
    kernel.GenerateConsoleCtrlEvent.restype = wintypes.BOOL
    kernel.FreeConsole.argtypes = []
    kernel.FreeConsole.restype = wintypes.BOOL

    if child.poll() is not None:
        raise RuntimeError("monitor exited before Ctrl+C")
    if not kernel.AttachConsole(child.pid):
        raise RuntimeError(f"could not attach to the monitor console (Windows error {ctypes.get_last_error()})")
    try:
        # Win32 sends Ctrl+C (event 0) to the entire attached console (group 0).
        # The fixed buffer also rejects consoles with more than two members.
        members = (wintypes.DWORD * 2)()
        count = kernel.GetConsoleProcessList(members, len(members))
        if count != len(members) or set(members) != {os.getpid(), child.pid}:
            raise RuntimeError("monitor console membership was not isolated")
        if not kernel.SetConsoleCtrlHandler(None, True):
            raise RuntimeError(f"could not shield the worker (Windows error {ctypes.get_last_error()})")
        if not kernel.GenerateConsoleCtrlEvent(0, 0):
            raise RuntimeError(f"could not generate Ctrl+C (Windows error {ctypes.get_last_error()})")
    finally:
        kernel.FreeConsole()


def wait_for_replies(child, database):
    deadline = time.monotonic() + READY_SECONDS
    while child.poll() is None and time.monotonic() < deadline:
        if database.is_file():
            try:
                with closing(sqlite3.connect(database.as_uri() + "?mode=ro", uri=True,
                                             timeout=0.1)) as connection:
                    rows = connection.execute(
                        "SELECT DISTINCT target_id FROM observations "
                        "WHERE json_extract(json, '$.outcome') = 'reply'"
                    )
                    if {row[0] for row in rows} == TARGETS:
                        return
            except sqlite3.OperationalError as error:
                if (error.sqlite_errorcode not in (sqlite3.SQLITE_BUSY, sqlite3.SQLITE_LOCKED)
                        and str(error) != "no such table: observations"):
                    raise
        time.sleep(0.05)
    raise RuntimeError("both loopback targets did not save replies before the readiness deadline")


def stop_monitor(executable, env, database):
    startup = subprocess.STARTUPINFO(dwFlags=subprocess.STARTF_USESHOWWINDOW,
                                    wShowWindow=subprocess.SW_HIDE)
    args = [executable, "monitor", "--target", "127.0.0.1", "--target", "::1",
            "--duration", str(PLANNED_SECONDS)]
    with subprocess.Popen(args, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE, creationflags=subprocess.CREATE_NEW_CONSOLE,
                          startupinfo=startup) as child:
        try:
            wait_for_replies(child, database)
            started = time.monotonic()
            send_ctrl_c(child)
            stdout, _ = child.communicate(timeout=max(0, STOP_SECONDS - (time.monotonic() - started)))
            stop_seconds = time.monotonic() - started
            if child.returncode != 0 or stop_seconds > STOP_SECONDS:
                raise RuntimeError("monitor did not exit successfully within the stop deadline")
        finally:
            if child.poll() is None:
                child.kill()
    prefix = "Session saved: "
    sessions = [line.removeprefix(prefix) for line in stdout.decode().splitlines()
                if line.startswith(prefix)]
    if len(sessions) != 1:
        raise RuntimeError("monitor did not report one saved session")
    return sessions[0], stop_seconds


def verify_recording(executable, root, env, session):
    output = root / "recording.json"
    subprocess.run([executable, "export", session, "--output", output], env=env,
                   capture_output=True, check=True, timeout=10,
                   creationflags=subprocess.CREATE_NO_WINDOW)
    recording = json.loads(output.read_bytes())
    ends = [event["data"] for event in recording["events"] if event["kind"] == "session_end"]
    if len(ends) != 1 or ends[0]["stop_reason"] != "user_stop":
        raise RuntimeError("saved session does not contain a single user-stop record")
    end = ends[0]
    if not 0 < end["stop_horizon_ns"] < PLANNED_SECONDS * 1_000_000_000:
        raise RuntimeError("saved coverage window was not shortened by Ctrl+C")
    state = "interrupted" if end["missing_due_slots"] else "completed"
    if recording["state"] != state or recording["redacted"] is not True:
        raise RuntimeError("saved state or redaction disagrees with the recorded coverage")
    replies = {row["target_id"] for row in recording["observations"] if row["outcome"] == "reply"}
    if replies != TARGETS:
        raise RuntimeError("the saved recording lost a loopback target's replies")
    replay = subprocess.run([executable, "replay", "--input", output], env=env,
                            capture_output=True, check=True, timeout=10,
                            creationflags=subprocess.CREATE_NO_WINDOW)
    coverage = json.loads(replay.stdout)["coverage"]
    if (coverage["status"] != "recorded_window" or coverage["full_configured_duration"]
            or coverage["stop_reason"] != "user_stop"
            or coverage["horizon_ns"] != end["stop_horizon_ns"]
            or coverage["actual_end_ns"] != end["actual_end_ns"]
            or coverage["missing_due_slots"] != end["missing_due_slots"]):
        raise RuntimeError("replay did not reconcile the shortened recording window")
    return state, end["missing_due_slots"]


def worker(executable):
    parent = Path(tempfile.gettempdir()).resolve()
    repository = Path(__file__).resolve().parents[1]
    if parent.is_relative_to(repository) or any("onedrive" in part.lower() for part in parent.parts):
        raise RuntimeError("the test needs a temporary directory outside source and OneDrive")
    with tempfile.TemporaryDirectory(prefix="nd-console-stop-", dir=parent) as directory:
        root = Path(directory)
        env = dict(os.environ, LOCALAPPDATA=directory)
        database = root / "NetworkDiagnostic" / "data" / "sessions.sqlite"
        session, stop_seconds = stop_monitor(executable, env, database)
        state, missing = verify_recording(executable, root, env, session)
    print(f"Ctrl+C saved a user_stop session ({state}, {missing} missing slots) "
          f"in {stop_seconds:.3f} s. Replay verified its coverage window.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("executable", type=Path, help="path to the built Windows CLI")
    parser.add_argument("--private-worker", action="store_true", help=argparse.SUPPRESS)
    args = parser.parse_args()
    if sys.platform != "win32":
        parser.exit(1, "This smoke check requires Windows.\n")
    if not args.executable.is_file():
        parser.exit(1, "Build the Windows CLI before running the smoke check.\n")
    executable = args.executable.resolve()
    try:
        if args.private_worker:
            worker(executable)
            return 0
        # Keep the invoking terminal attached. Only this worker can attach to
        # the owned CLI's hidden console; it never takes a process ID from input.
        result = subprocess.run(
            [sys.executable, "-B", Path(__file__).resolve(), executable, "--private-worker"],
            stdin=subprocess.DEVNULL, capture_output=True, encoding="ascii", timeout=50,
            creationflags=subprocess.DETACHED_PROCESS,
        )
        if result.returncode != 0:
            sys.stderr.write(result.stderr or "The isolated console worker exited unexpectedly.\n")
            return 1
        sys.stdout.write(result.stdout)
        return 0
    except subprocess.TimeoutExpired:
        parser.exit(1, "Console stop check timed out.\n")
    except RuntimeError as error:
        parser.exit(1, f"Console stop check failed: {error}\n")
    except (OSError, ValueError, KeyError, sqlite3.Error, subprocess.CalledProcessError):
        parser.exit(1, "Console stop check could not read or verify the isolated CLI session.\n")


if __name__ == "__main__":
    sys.exit(main())
