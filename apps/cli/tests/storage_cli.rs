//! Offline command contract using an isolated synthetic runtime, with no probes.
use std::{
    path::Path,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

fn run(root: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_network-diagnostic"))
        .env("LOCALAPPDATA", root)
        .env("XDG_STATE_HOME", root)
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn storage_commands_persist_validate_and_respect_writer_lock() {
    let temp = std::env::temp_dir().canonicalize().unwrap();
    let root = temp.join(format!(
        "nd-cli-storage-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&root).unwrap();
    let initial = run(&root, &["storage", "status"]);
    assert!(initial.status.success());
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&initial.stdout).unwrap()["database_exists"],
        false
    );
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
    for args in [
        vec!["storage", "configure", "--retention-days", "0"],
        vec!["storage", "configure", "--max-storage-mib", "15"],
        vec!["storage", "configure"],
    ] {
        assert!(!run(&root, &args).status.success());
    }
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
    let configured = run(
        &root,
        &[
            "storage",
            "configure",
            "--retention-days",
            "3",
            "--max-storage-mib",
            "16",
        ],
    );
    assert!(
        configured.status.success(),
        "{}",
        String::from_utf8_lossy(&configured.stderr)
    );
    let status = run(&root, &["storage", "status"]);
    let parsed: serde_json::Value = serde_json::from_slice(&status.stdout).unwrap();
    assert_eq!(parsed["policy"]["retention_days"], 3);
    assert_eq!(parsed["policy"]["max_storage_mib"], 16);
    assert_eq!(parsed["incremental_reclamation"], true);
    let lock = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(root.join("NetworkDiagnostic/monitor.lock"))
        .unwrap();
    lock.try_lock().unwrap();
    let refused = run(&root, &["storage", "maintain", "--steps", "1"]);
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("already active"));
    assert!(run(&root, &["storage", "status"]).status.success());
    drop(lock);
    assert!(
        run(&root, &["storage", "maintain", "--steps", "1"])
            .status
            .success()
    );
    let resolved = root.canonicalize().unwrap();
    assert!(resolved.starts_with(temp));
    assert!(
        resolved
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("nd-cli-storage-")
    );
    std::fs::remove_dir_all(resolved).unwrap();
}
