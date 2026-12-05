//! Offline export → bounded loader → deterministic replay, synthetic data only.
use diagnostic_model::{
    MonitorConfig, Outcome, ProbeObservation, Provenance, RouteInfo, SendState, SessionHeader,
    recording::Recording,
};
use diagnostic_storage::Store;
use serde_json::{Value, json};
use std::{path::PathBuf, process::Command};
#[path = "../../../tools/test_temp.rs"]
mod test_temp;

struct Fixture {
    root: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let root =
            test_temp::directory(&std::env::temp_dir().canonicalize().unwrap(), "nd-replay-")
                .unwrap();
        Self { root }
    }
    fn run(&self, file: &std::path::Path) -> std::process::Output {
        Command::new(env!("CARGO_BIN_EXE_network-diagnostic"))
            .env("LOCALAPPDATA", self.root.join("untouched-runtime"))
            .env("XDG_STATE_HOME", self.root.join("untouched-runtime"))
            .args(["replay", "--input"])
            .arg(file)
            .output()
            .unwrap()
    }
    fn store(&self) -> Store {
        let mut store = Store::open(&self.root.join("synthetic.sqlite")).unwrap();
        let header = SessionHeader {
            schema_version: 1,
            session_id: "synthetic-source".into(),
            provenance: Provenance::Synthetic,
            collector_version: "private-machine-test".into(),
            platform: "private-platform-test".into(),
            config: MonitorConfig {
                targets: vec!["192.0.2.42".parse().unwrap()],
                interval_ms: 1000,
                timeout_ms: 1000,
                duration_seconds: 5,
            },
        };
        store.create_session(&header, 1).unwrap();
        let items: Vec<_> = [Some(10.0), Some(20.0), None, Some(40.0), Some(50.0)]
            .into_iter()
            .enumerate()
            .map(|(index, rtt)| ProbeObservation {
                target_id: "t0".into(),
                sequence: index as u64,
                segment_id: 0,
                route_epoch: 0,
                scheduled_due_ns: index as u64 * 1_000_000_000,
                dispatched_ns: Some(index as u64 * 1_000_000_000),
                completed_ns: index as u64 * 1_000_000_000 + 100,
                outcome: if rtt.is_some() {
                    Outcome::Reply
                } else {
                    Outcome::Timeout
                },
                api_rtt_ms: rtt,
                send_state: SendState::ApiSubmitted,
                scheduling_impaired: false,
                native_error: None,
                reason: Some("private-reason-test 192.0.2.99".into()),
            })
            .collect();
        store.write_batch(&header.session_id, &items).unwrap();
        store
            .route(
                &header.session_id,
                0,
                "t0",
                0,
                Some(&RouteInfo {
                    source: "192.0.2.43".parse().unwrap(),
                    next_hop: "192.0.2.44".parse().unwrap(),
                    interface_index: 1,
                    interface_luid: 2,
                    route_metric: 3,
                    source_scope_id: 0,
                }),
            )
            .unwrap();
        store.event(&header.session_id,0,"capability",&json!({"route_notifications":"unavailable","fallback":"per-destination lookup","reason":"private-capability-test"})).unwrap();
        store.event(&header.session_id,5_000_000_000,"session_end",&json!({"stop_reason":"duration","stop_horizon_ns":5_000_000_000u64,"actual_end_ns":5_000_000_000u64,"expected_slots_per_target":5,"missing_due_slots":0,"coverage_complete":true})).unwrap();
        store.finish(&header.session_id, "completed").unwrap();
        store
    }
}

#[test]
fn fixture_allocation_handles_identical_clocks_parallel_calls_and_existing_paths() {
    use std::sync::atomic::AtomicU64;
    let fixture = Fixture::new();
    let serial = AtomicU64::new(0);
    let existing = fixture
        .root
        .join(format!("nd-collision-{}-1-0", std::process::id()));
    std::fs::create_dir(&existing).unwrap();
    std::fs::write(existing.join("sentinel"), b"preserve").unwrap();
    let first = test_temp::directory_at(&fixture.root, "nd-collision-", 1, &serial).unwrap();
    let paths = std::thread::scope(|scope| {
        let jobs = (0..8)
            .map(|_| {
                scope.spawn(|| {
                    test_temp::directory_at(&fixture.root, "nd-collision-", 1, &serial).unwrap()
                })
            })
            .collect::<Vec<_>>();
        jobs.into_iter()
            .map(|job| job.join().unwrap())
            .collect::<Vec<_>>()
    });
    let mut unique = paths.into_iter().collect::<std::collections::BTreeSet<_>>();
    assert!(unique.insert(first));
    assert_eq!(unique.len(), 9);
    assert!(!unique.contains(&existing));
    assert_eq!(
        std::fs::read(existing.join("sentinel")).unwrap(),
        b"preserve"
    );
    let occupied = fixture.root.join("occupied");
    std::fs::create_dir(&occupied).unwrap();
    for index in 0..32 {
        std::fs::create_dir(occupied.join(format!("nd-full-{}-1-{index}", std::process::id())))
            .unwrap();
    }
    assert_eq!(
        test_temp::directory_at(&occupied, "nd-full-", 1, &AtomicU64::new(0))
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::AlreadyExists
    );
    assert_eq!(std::fs::read_dir(&occupied).unwrap().count(), 32);
    assert_eq!(
        test_temp::directory_at(&fixture.root, "../escape", 1, &serial)
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::InvalidInput
    );
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let path = self.root.canonicalize().unwrap();
        assert!(path.starts_with(std::env::temp_dir().canonicalize().unwrap()));
        assert!(
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("nd-replay-")
        );
        std::fs::remove_dir_all(path).unwrap();
    }
}

#[test]
fn actual_exports_round_trip_and_replay_never_echoes_sensitive_metadata() {
    let fixture = Fixture::new();
    let store = fixture.store();
    let mut summaries = Vec::new();
    for sensitive in [false, true] {
        let mut bytes = vec![];
        store
            .export_json("synthetic-source", &mut bytes, sensitive)
            .unwrap();
        if !sensitive {
            let text = String::from_utf8(bytes.clone()).unwrap();
            for seeded in ["192.0.2.", "private-reason-test", "private-capability-test"] {
                assert!(!text.contains(seeded));
            }
        }
        let recording = Recording::from_reader(bytes.as_slice()).unwrap();
        let report = diagnostic_core::replay::analyze(&recording);
        assert_eq!(report.groups[0].raw.mean_ms, Some(30.0));
        assert_eq!(report.groups[0].raw.jitter_ms, Some(10.0));
        assert_eq!(report.groups[0].raw.jitter_pairs, 2);
        assert_eq!(report.groups[0].raw.timeout_rate, Some(0.2));
        let input = fixture.root.join(format!("recording-{sensitive}.json"));
        std::fs::write(&input, &bytes).unwrap();
        let first = fixture.run(&input);
        let second = fixture.run(&input);
        assert!(
            first.status.success(),
            "{}",
            String::from_utf8_lossy(&first.stderr)
        );
        assert_eq!(first.stdout, second.stdout, "replay must be deterministic");
        assert_eq!(std::fs::read(&input).unwrap(), bytes);
        let text = String::from_utf8(first.stdout).unwrap();
        for seeded in ["192.0.2.", "private-", "synthetic-source"] {
            assert!(!text.contains(seeded));
        }
        let parsed: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(parsed["provenance"], "replay");
        assert_eq!(parsed["reported_source_provenance"], "synthetic");
        assert_eq!(parsed["coverage"]["full_configured_duration"], true);
        summaries.push(parsed["groups"].clone());
    }
    assert_eq!(summaries[0], summaries[1]);
    assert!(!fixture.root.join("untouched-runtime").exists());
}

#[test]
fn replay_separates_paths_and_preserves_legacy_gaps_and_quality_filtering() {
    let fixture = Fixture::new();
    let store = fixture.store();
    let mut bytes = vec![];
    store
        .export_json("synthetic-source", &mut bytes, false)
        .unwrap();
    let mut value: Value = serde_json::from_slice(&bytes).unwrap();
    value["events"] = json!([]);
    value["observations"][1]["scheduling_impaired"] = json!(true);
    value["observations"][3]["segment_id"] = json!(1);
    value["observations"][3]["route_epoch"] = json!(1);
    value["observations"][4]["segment_id"] = json!(1);
    value["observations"][4]["route_epoch"] = json!(1);
    value["observations"].as_array_mut().unwrap().reverse();
    let normalized = serde_json::to_vec(&value).unwrap();
    let recording = Recording::from_reader(normalized.as_slice()).unwrap();
    let report = diagnostic_core::replay::analyze(&recording);
    assert!(matches!(
        report.coverage,
        diagnostic_core::replay::Coverage::Unknown
    ));
    assert_eq!(report.groups.len(), 2);
    assert_eq!(report.groups[0].raw.replies, 2);
    assert_eq!(report.groups[0].quality_filtered.replies, 1);
    assert_eq!(report.groups[0].quality_filtered.jitter_pairs, 0);
    assert_eq!(report.groups[1].raw.jitter_ms, Some(10.0));
    assert_eq!(report.groups[1].raw.jitter_pairs, 1);
}

#[test]
fn unknown_event_payload_is_redacted_and_hostile_input_creates_no_runtime() {
    let fixture = Fixture::new();
    let store = fixture.store();
    store
        .event(
            "synthetic-source",
            1,
            "private-unknown-event",
            &json!({"command":"private-command-test","device":"private-device-test"}),
        )
        .unwrap();
    let mut redacted = vec![];
    store
        .export_json("synthetic-source", &mut redacted, false)
        .unwrap();
    let text = String::from_utf8(redacted.clone()).unwrap();
    assert!(!text.contains("private-command-test"));
    assert!(!text.contains("private-device-test"));
    assert!(!text.contains("private-unknown-event"));
    Recording::from_reader(redacted.as_slice()).unwrap();
    let hostile = fixture.root.join("hostile.json");
    let input = text.replacen(
        "\"state\":\"completed\"",
        "\"state\":\"private-attack\\u001b[2J\"",
        1,
    );
    std::fs::write(&hostile, input.as_bytes()).unwrap();
    let result = fixture.run(&hostile);
    assert!(!result.status.success());
    assert!(result.stdout.is_empty());
    assert!(!String::from_utf8_lossy(&result.stderr).contains("private-attack"));
    assert!(!result.stderr.contains(&27));
    assert!(!fixture.root.join("untouched-runtime").exists());
    assert_eq!(std::fs::read(&hostile).unwrap(), input.as_bytes());
}
