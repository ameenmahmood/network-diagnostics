//! Explicit native integration against isolated temporary runtime directories.
//! No third-party targets, system configuration changes, or external processes.
#![cfg(windows)]

use std::{
    path::Path,
    process::{Command, Stdio},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

fn run(root: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_network-diagnostic"))
        .env("LOCALAPPDATA", root)
        .args(args)
        .output()
        .unwrap()
}

#[test]
#[ignore = "explicit isolated native CLI lifecycle test; loopback traffic only"]
fn native_loopback_cli_shutdown_export_and_crash_recovery() {
    let temp = std::env::temp_dir().canonicalize().unwrap();
    let root = temp.join(format!(
        "nd-cli-smoke-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&root).unwrap();
    let first = run(
        &root,
        &["monitor", "--target", "127.0.0.1", "--duration", "1"],
    );
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let stdout = String::from_utf8(first.stdout).unwrap();
    let session = stdout
        .lines()
        .find_map(|line| line.strip_prefix("Session saved: "))
        .unwrap();
    let output = root.join("redacted.json");
    let export = run(
        &root,
        &["export", session, "--output", output.to_str().unwrap()],
    );
    assert!(
        export.status.success(),
        "{}",
        String::from_utf8_lossy(&export.stderr)
    );
    let saved = std::fs::read_to_string(&output).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(parsed["state"], "completed");
    assert_eq!(parsed["redacted"], true);
    assert!(!saved.contains("127.0.0.1"));
    let replay = run(&root, &["replay", "--input", output.to_str().unwrap()]);
    assert!(
        replay.status.success(),
        "{}",
        String::from_utf8_lossy(&replay.stderr)
    );
    let replayed: serde_json::Value = serde_json::from_slice(&replay.stdout).unwrap();
    assert_eq!(replayed["provenance"], "replay");
    assert_eq!(
        replayed["observation_count"],
        parsed["observations"].as_array().unwrap().len()
    );
    assert!(
        parsed["observations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["outcome"] == "reply")
    );
    assert!(
        !run(
            &root,
            &["export", session, "--output", output.to_str().unwrap()]
        )
        .status
        .success()
    );
    assert_eq!(std::fs::read_to_string(&output).unwrap(), saved);

    // Terminate only the child created here, using its owned process handle.
    // It has a separate runtime/lock and cannot affect the user's live session.
    let mut child = Command::new(env!("CARGO_BIN_EXE_network-diagnostic"))
        .env("LOCALAPPDATA", &root)
        .args(["monitor", "--target", "127.0.0.1", "--duration", "60"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut started = false;
    for _ in 0..50 {
        let history = run(&root, &["history"]);
        if String::from_utf8_lossy(&history.stdout).contains("\trunning\t") {
            started = true;
            break;
        }
        if child.try_wait().unwrap().is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let configure = run(&root, &["storage", "configure", "--retention-days", "3"]);
    let maintain = run(&root, &["storage", "maintain"]);
    let status = run(&root, &["storage", "status"]);
    let kill_result = child.kill();
    let _ = child.wait();
    assert!(started, "isolated crash-test child did not start");
    kill_result.unwrap();
    assert!(!configure.status.success());
    assert!(!maintain.status.success());
    assert!(String::from_utf8_lossy(&configure.stderr).contains("already active"));
    assert!(String::from_utf8_lossy(&maintain.stderr).contains("already active"));
    assert!(
        status.status.success(),
        "read-only status must remain available"
    );
    let next = run(
        &root,
        &["monitor", "--target", "127.0.0.1", "--duration", "1"],
    );
    assert!(
        next.status.success(),
        "{}",
        String::from_utf8_lossy(&next.stderr)
    );
    assert!(
        String::from_utf8_lossy(&next.stderr).contains("Marked 1 abandoned sessions interrupted")
    );
    let history = run(&root, &["history"]);
    assert!(String::from_utf8_lossy(&history.stdout).contains("\tinterrupted\t"));

    // The recursive cleanup target is the freshly created, explicitly named
    // test directory, verified to remain under the canonical OS temp directory.
    let resolved = root.canonicalize().unwrap();
    assert!(resolved.starts_with(&temp));
    assert!(
        resolved
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("nd-cli-smoke-")
    );
    std::fs::remove_dir_all(resolved).unwrap();
}
