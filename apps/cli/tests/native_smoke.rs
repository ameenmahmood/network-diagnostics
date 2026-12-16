//! Explicit native integration against isolated temporary runtime directories.
//! No third-party targets, system configuration changes, or external processes.
#![cfg(windows)]

use diagnostic_core::route::{GatewayUnavailable, gateway};
use diagnostic_model::{InterfaceInfo, RouteInfo};
use std::{
    net::IpAddr,
    path::Path,
    process::{Command, Stdio},
    time::Duration,
};
#[path = "../../../tools/test_temp.rs"]
mod test_temp;

fn run(root: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_network-diagnostic"))
        .env("LOCALAPPDATA", root)
        .args(args)
        .output()
        .unwrap()
}

#[test]
#[ignore = "explicit native loopback route discovery; read-only, no probes"]
fn native_loopback_discovery_matches_family_specific_interface() {
    // Documented Windows IP interface type for software loopback.
    const IF_TYPE_SOFTWARE_LOOPBACK: u32 = 24;
    let temp = std::env::temp_dir().canonicalize().unwrap();
    let root = test_temp::directory(&temp, "nd-route-smoke-").unwrap();
    for destination in ["127.0.0.1", "::1"] {
        let target: IpAddr = destination.parse().unwrap();
        let output = run(&root, &["discover", "--for-target", destination]);
        // Discovery can include real adapter addresses and names. Keep both
        // streams off the failure output and assert only the loopback contract.
        assert!(
            output.status.success(),
            "discovery failed for {destination}"
        );
        let mut documents =
            serde_json::Deserializer::from_slice(&output.stdout).into_iter::<serde_json::Value>();
        let mut next_document = || {
            documents
                .next()
                .and_then(Result::ok)
                .unwrap_or_else(|| panic!("discovery returned invalid JSON for {destination}"))
        };
        let interfaces: Vec<InterfaceInfo> = serde_json::from_value(next_document())
            .unwrap_or_else(|_| panic!("invalid discovery interface list"));
        let route: RouteInfo = serde_json::from_value(next_document())
            .unwrap_or_else(|_| panic!("invalid discovery route object"));
        assert!(
            documents.next().is_none(),
            "unexpected extra discovery output"
        );
        assert!(
            route.source == target,
            "unexpected loopback source family or address"
        );
        assert!(route.source_scope_id == 0, "unexpected loopback scope");
        assert!(
            matches!(gateway(target, &route), Err(GatewayUnavailable::OnLink)),
            "loopback should have no gateway"
        );
        assert!(route.interface_index != 0 && route.interface_luid != 0);
        assert!(
            interfaces.iter().any(|interface| {
                let family_index = if target.is_ipv4() {
                    interface.index
                } else {
                    interface.ipv6_index
                };
                interface.interface_type == IF_TYPE_SOFTWARE_LOOPBACK
                    && interface.luid == route.interface_luid
                    && family_index == route.interface_index
                    && interface
                        .addresses
                        .iter()
                        .any(|address| address == destination)
            }),
            "route interface does not match the discovered loopback adapter for {destination}"
        );
    }
    // A read-only discovery command should leave the allocated runtime empty.
    std::fs::remove_dir(root).expect("discovery created a runtime artifact");
}

#[test]
#[ignore = "explicit isolated native CLI lifecycle test; loopback traffic only"]
fn native_loopback_cli_shutdown_export_and_crash_recovery() {
    let temp = std::env::temp_dir().canonicalize().unwrap();
    let root = test_temp::directory(&temp, "nd-cli-smoke-").unwrap();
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
    let database = root.join("NetworkDiagnostic/data/sessions.sqlite");
    let stored = std::fs::read(&database).unwrap();
    let check = run(&root, &["storage", "check-session", session]);
    assert!(
        check.status.success(),
        "{}",
        String::from_utf8_lossy(&check.stderr)
    );
    let inspected: serde_json::Value = serde_json::from_slice(&check.stdout).unwrap();
    assert_eq!(inspected["state"], "completed");
    assert_eq!(inspected["target_count"], 1);
    assert_eq!(inspected["end_coverage"]["stop_reason"], "duration");

    let output = root.join("redacted.json");
    let export_args = [
        "export",
        session,
        "--output",
        output.to_str().unwrap(),
        "--verify-replay",
    ];
    let export = run(&root, &export_args);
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
    assert_eq!(
        replayed["observation_count"],
        inspected["observation_count"]
    );
    assert_eq!(replayed["recorded_event_count"], inspected["event_count"]);
    let recorded = &inspected["end_coverage"];
    let coverage = &replayed["coverage"];
    assert_eq!(coverage["status"], "recorded_window");
    assert_eq!(coverage["full_configured_duration"], true);
    assert_eq!(coverage["horizon_ns"], recorded["stop_horizon_ns"]);
    assert_eq!(
        coverage["expected_slots_per_target"],
        recorded["expected_slots_per_target"]
    );
    assert_eq!(coverage["missing_due_slots"], recorded["missing_due_slots"]);
    assert_eq!(
        coverage["complete_within_window"],
        recorded["coverage_complete"]
    );
    assert!(
        parsed["observations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["outcome"] == "reply")
    );
    assert!(!run(&root, &export_args).status.success());
    assert_eq!(std::fs::read_to_string(&output).unwrap(), saved);
    assert!(
        std::fs::read(&database).unwrap() == stored,
        "read-only commands changed the source database bytes"
    );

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
