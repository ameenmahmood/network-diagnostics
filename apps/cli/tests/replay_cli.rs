//! Offline export → bounded loader → deterministic replay, synthetic data only.
use diagnostic_model::{
    ClockAnchor, ECHO_LAUNCH_BUDGET_REASON, MonitorConfig, Outcome, ProbeObservation, Provenance,
    RouteInfo, SendState, SessionHeader, WORKER_CAPACITY_REASON, recording::Recording,
};
use diagnostic_storage::Store;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
#[path = "../../../tools/test_temp.rs"]
mod test_temp;

struct Fixture {
    root: PathBuf,
}

fn cli(root: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_network-diagnostic"));
    command
        .env("LOCALAPPDATA", root)
        .env("XDG_STATE_HOME", root);
    command
}

impl Fixture {
    fn new() -> Self {
        let root =
            test_temp::directory(&std::env::temp_dir().canonicalize().unwrap(), "nd-replay-")
                .unwrap();
        Self { root }
    }
    fn run(&self, file: &std::path::Path) -> std::process::Output {
        cli(&self.root.join("untouched-runtime"))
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

const DB: &str = "sessions.sqlite";
const WAL: &str = "sessions.sqlite-wal";
const REHEARSAL_OWNER: &str = "synthetic-runtime-rehearsal";

fn cli_ok(output: Output) -> Vec<u8> {
    assert!(
        output.status.success(),
        "CLI failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

fn check_runtime(root: &Path, expected: &str) {
    let output = cli(root).args(["storage", "check"]).output().unwrap();
    assert_eq!(output.status.success(), expected == "passed");
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap()["status"],
        expected
    );
}

fn policy_days(root: &Path) -> Value {
    let status = cli_ok(cli(root).args(["storage", "status"]).output().unwrap());
    serde_json::from_slice::<Value>(&status).unwrap()["policy"]["retention_days"].clone()
}

#[test]
fn summary_distinguishes_short_windows_missing_slots_and_unknown_coverage() {
    let fixture = Fixture::new();
    let seed = fixture.store();
    let mut header = seed.header("synthetic-source").unwrap();
    header.config.targets.push("192.0.2.45".parse().unwrap());
    let active = fixture.root.join("summary-runtime");
    let mut store = Store::open(&active.join("NetworkDiagnostic/data").join(DB)).unwrap();
    let mut sample = seed
        .observations("synthetic-source", "t0")
        .unwrap()
        .remove(0);
    sample.dispatched_ns = Some(1_250_000);
    sample.completed_ns = 1_250_100;
    let short = json!({
        "stop_reason": "user_stop", "stop_horizon_ns": 2_250_000_000u64,
        "actual_end_ns": 2_300_000_000u64, "expected_slots_per_target": 3,
        "missing_due_slots": 0, "coverage_complete": true
    });
    let gaps = json!({
        "stop_reason": "duration", "stop_horizon_ns": 5_000_000_000u64,
        "actual_end_ns": 5_100_000_000u64, "expected_slots_per_target": 5,
        "missing_due_slots": 2, "coverage_complete": false
    });
    let mut bad_reason = short.clone();
    bad_reason["stop_reason"] = json!("synthetic-private-canary");
    let mut bad_count = short.clone();
    bad_count["expected_slots_per_target"] = json!(2);
    let mut bad_shape = short.clone();
    bad_shape["missing_due_slots"] = json!("synthetic-private-canary");
    for (id, state, ends, expected) in [
        (
            "short",
            "completed",
            vec![&short],
            "partial (recorded=2.25s, planned=5s, stop=user_stop). Expected due slots per target=3. Missing due slots (all targets)=0.",
        ),
        (
            "gaps",
            "interrupted",
            vec![&gaps],
            "full (recorded=5s, planned=5s, stop=duration). Expected due slots per target=5. Missing due slots (all targets)=2.",
        ),
        (
            "legacy",
            "completed",
            vec![],
            "unknown (no final coverage record)",
        ),
        (
            "duplicate",
            "completed",
            vec![&short, &short],
            "unknown (invalid final coverage record)",
        ),
        (
            "bad-reason",
            "completed",
            vec![&bad_reason],
            "unknown (invalid final coverage record)",
        ),
        (
            "bad-count",
            "completed",
            vec![&bad_count],
            "unknown (invalid final coverage record)",
        ),
        (
            "bad-shape",
            "completed",
            vec![&bad_shape],
            "unknown (invalid final coverage record)",
        ),
        (
            "premature",
            "running",
            vec![&short],
            "unknown (invalid final coverage record)",
        ),
    ] {
        header.session_id = id.into();
        store.create_session(&header, 1).unwrap();
        store
            .write_batch(id, std::slice::from_ref(&sample))
            .unwrap();
        for end in ends {
            store
                .event(
                    id,
                    end["actual_end_ns"].as_u64().unwrap(),
                    "session_end",
                    end,
                )
                .unwrap();
        }
        if state != "running" {
            store.finish(id, state).unwrap();
        }
        let bytes = cli_ok(cli(&active).args(["summary", id]).output().unwrap());
        let report = std::str::from_utf8(&bytes).unwrap();
        assert!(
            report.contains(expected),
            "unexpected coverage for {id}: {report}"
        );
        assert!(!report.contains("synthetic-private-canary"));
        match id {
            "short" => assert!(report.contains("Final elapsed time: 2.3s.")),
            "gaps" => assert!(report.contains("Final elapsed time: 5.1s.")),
            _ => assert!(!report.contains("Final elapsed time")),
        }
        assert!(
            report.contains(
                "t0 scheduler dispatch lateness p95=1.25 ms (timed echo API invocations=1)"
            )
        );
        assert!(report.contains(
            "echo invocations at least 100 ms late: 0 (0 without a recorded impairment flag)"
        ));
        assert!(report.contains(
            "t1 scheduler dispatch lateness p95=unavailable (timed echo API invocations=0)"
        ));
        assert!(report.contains(
            "t0 recorded echo API outcomes submitted=1, submission_failed=0, not_attempted=0"
        ));
        assert!(!report.contains("t1 recorded echo API outcomes"));
        assert!(report.contains("replies=1"));
        assert!(report.contains("longest timeout streak (slots): raw=0, quality-filtered=0"));
        assert!(report.contains("ICMP timeouts alone do not establish application packet loss"));
    }
}

#[test]
#[ignore = "owned child for the synthetic runtime rollback rehearsal"]
fn runtime_rehearsal_wal_child() {
    let root = PathBuf::from(std::env::var_os("ND_REHEARSAL_ROOT").unwrap())
        .canonicalize()
        .unwrap();
    assert_eq!(
        root.parent().unwrap(),
        std::env::temp_dir().canonicalize().unwrap()
    );
    assert!(
        root.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("nd-replay-")
    );
    assert_eq!(fs::read(root.join(REHEARSAL_OWNER)).unwrap(), b"test-only");
    let runtime = root.join("active/NetworkDiagnostic");
    let db = runtime.join("data").join(DB).canonicalize().unwrap();
    assert!(db.starts_with(&root));
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(runtime.join("monitor.lock"))
        .unwrap();
    lock.try_lock().unwrap();
    let store = Store::open(&db).unwrap();
    let mut header = store.header("synthetic-source").unwrap();
    header.session_id = "after-snapshot".into();
    store.create_session(&header, 2).unwrap();
    // Exit with the connection open so SQLite leaves the committed WAL in place.
    std::process::exit(0);
}

#[test]
fn offline_runtime_cutover_and_rollback_preserve_the_original_database_and_wal() {
    let fixture = Fixture::new();
    let source = fixture.store();
    let mut expected = Vec::new();
    source
        .export_json("synthetic-source", &mut expected, false)
        .unwrap();
    drop(source);
    let saved = fixture.root.join("synthetic.sqlite");
    let saved_bytes = fs::read(&saved).unwrap();
    let active = fixture.root.join("active");
    let active_root = active.join("NetworkDiagnostic");
    let live = active_root.join("data");
    let lock_path = active_root.join("monitor.lock");
    let original = fixture.root.join("original-data");
    let staged = fixture.root.join("staging");
    let staged_data = staged.join("NetworkDiagnostic/data");
    let retired = fixture.root.join("retired-restored-data");
    for dir in [&live, &staged_data] {
        fs::create_dir_all(dir).unwrap();
    }
    fs::copy(&saved, live.join(DB)).unwrap();
    cli_ok(
        cli(&active)
            .args(["storage", "configure", "--retention-days", "3"])
            .output()
            .unwrap(),
    );
    let main_before_wal = fs::read(live.join(DB)).unwrap();
    fs::write(fixture.root.join(REHEARSAL_OWNER), b"test-only").unwrap();
    cli_ok(
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "runtime_rehearsal_wal_child", "--ignored"])
            .env("ND_REHEARSAL_ROOT", &fixture.root)
            .output()
            .unwrap(),
    );
    let original_wal = fs::read(live.join(WAL)).unwrap();
    assert!(original_wal.len() > 32 && fs::read(live.join(DB)).unwrap() == main_before_wal);
    let prior_history = cli_ok(cli(&active).arg("history").output().unwrap());
    assert!(
        std::str::from_utf8(&prior_history)
            .unwrap()
            .contains("after-snapshot\trunning")
    );
    assert_eq!(policy_days(&active), 3);

    // A failed preflight affects only the staging directory.
    fs::write(staged_data.join(DB), b"synthetic invalid database").unwrap();
    check_runtime(&staged, "unsupported");
    assert!(fs::read(live.join(DB)).unwrap() == main_before_wal);
    assert!(fs::read(live.join(WAL)).unwrap() == original_wal);
    fs::copy(&saved, staged_data.join(DB)).unwrap();
    check_runtime(&staged, "passed");
    // A read-only check of a WAL-mode database can leave an empty WAL file.
    // The archived original has committed frames and stays paired with its main file.
    match fs::metadata(staged_data.join(WAL)) {
        Ok(info) => assert_eq!(info.len(), 0),
        Err(error) => assert_eq!(error.kind(), std::io::ErrorKind::NotFound),
    }
    assert!(fs::read(staged_data.join(DB)).unwrap() == saved_bytes);

    // Keep the writer lock at its original path while swapping only data directories.
    // All test readers have exited before the first rename.
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(lock_path)
        .unwrap();
    lock.try_lock().unwrap();
    let refused = cli(&active)
        .args(["storage", "configure", "--retention-days", "9"])
        .output()
        .unwrap();
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("already active"));

    fs::rename(&live, &original).unwrap();
    check_runtime(&active, "missing");
    assert!(!live.exists());
    fs::rename(&staged_data, &live).unwrap();
    check_runtime(&active, "passed");
    let restored_history = cli_ok(cli(&active).arg("history").output().unwrap());
    assert_eq!(
        std::str::from_utf8(&restored_history).unwrap(),
        "synthetic-source\tcompleted\tUTC epoch ns=1\n"
    );
    assert_eq!(policy_days(&active), 7);
    let output = fixture.root.join("restored.json");
    cli_ok(
        cli(&active)
            .args(["export", "synthetic-source", "--output"])
            .arg(&output)
            .output()
            .unwrap(),
    );
    assert!(fs::read(&output).unwrap() == expected);
    let replay = cli_ok(fixture.run(&output));
    let report: Value = serde_json::from_slice(&replay).unwrap();
    assert_eq!(report["groups"][0]["raw"]["mean_ms"], 30.0);

    // Roll back without overwriting the restored copy or splitting the original WAL pair.
    assert!(fs::read(original.join(DB)).unwrap() == main_before_wal);
    assert!(fs::read(original.join(WAL)).unwrap() == original_wal);
    fs::rename(&live, &retired).unwrap();
    fs::rename(&original, &live).unwrap();
    check_runtime(&active, "passed");
    let rolled_back = cli_ok(cli(&active).arg("history").output().unwrap());
    assert!(rolled_back == prior_history);
    assert_eq!(policy_days(&active), 3);
    assert!(retired.join(DB).is_file());
    assert!(fs::read(&saved).unwrap() == saved_bytes);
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
fn replay_rejects_a_directory_input_with_a_fixed_error() {
    let fixture = Fixture::new();
    let result = fixture.run(&fixture.root);
    assert!(!result.status.success());
    assert!(result.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&result.stderr)
            .contains("replay input must be a regular JSON file")
    );
    assert!(!fixture.root.join("untouched-runtime").exists());
}

#[cfg(target_os = "linux")]
#[test]
fn replay_refuses_an_unopened_fifo_without_waiting_for_a_writer() {
    use std::{
        process::Stdio,
        time::{Duration, Instant},
    };
    let fixture = Fixture::new();
    let fifo = fixture.root.join("synthetic-pipe");
    assert!(
        Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap()
            .success()
    );
    let runtime = fixture.root.join("untouched-runtime");
    let mut child = cli(&runtime)
        .args(["replay", "--input"])
        .arg(&fifo)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        if child.try_wait().unwrap().is_some() {
            break;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("replay did not exit promptly for nonregular input");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let result = child.wait_with_output().unwrap();
    assert!(!result.status.success());
    assert!(result.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&result.stderr)
            .contains("replay input must be a regular JSON file")
    );
    assert!(!runtime.exists());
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
        let source: Value = serde_json::from_slice(&bytes).unwrap();
        if sensitive {
            assert_eq!(source["header"]["session_id"], "synthetic-source");
            assert_eq!(source["header"]["platform"], "private-platform-test");
            assert_eq!(
                source["header"]["collector_version"],
                "private-machine-test"
            );
        } else {
            let text = std::str::from_utf8(&bytes).unwrap();
            assert!(!text.contains("192.0.2."));
            assert!(!text.contains("private-"));
            assert!(!text.contains("synthetic-source"));
            assert_eq!(source["header"]["session_id"], "redacted-session");
            assert_eq!(source["header"]["platform"], "unknown");
            assert_eq!(source["header"]["collector_version"], "unknown");
        }
        let recording = Recording::from_reader(bytes.as_slice()).unwrap();
        let report = diagnostic_core::replay::analyze(&recording);
        assert_eq!(report.groups[0].raw.mean_ms, Some(30.0));
        assert_eq!(report.groups[0].raw.jitter_ms, Some(10.0));
        assert_eq!(report.groups[0].raw.jitter_pairs, 2);
        assert_eq!(report.groups[0].raw.timeout_rate, Some(0.2));
        assert_eq!(report.groups[0].raw.longest_timeout_streak, Some(1));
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
        let compact = cli_ok(
            cli(&fixture.root.join("untouched-runtime"))
                .args(["replay", "--compact", "--input"])
                .arg(&input)
                .output()
                .unwrap(),
        );
        assert!(compact.ends_with(b"\n"));
        assert_eq!(compact.iter().filter(|&&byte| byte == b'\n').count(), 1);
        assert!(compact.len() < text.len());
        assert_eq!(serde_json::from_slice::<Value>(&compact).unwrap(), parsed);
        assert_eq!(parsed["provenance"], "replay");
        assert_eq!(parsed["reported_source_provenance"], "synthetic");
        assert_eq!(parsed["coverage"]["full_configured_duration"], true);
        assert_eq!(parsed["coverage"]["stop_reason"], "duration");
        assert_eq!(parsed["coverage"]["actual_end_ns"], 5_000_000_000u64);
        assert_eq!(
            parsed["target_coverage"][0]["skipped_observation_reasons"],
            Value::Null
        );
        assert_eq!(
            parsed["groups"][0]["raw"]["longest_timeout_streak_window"],
            json!({"first_scheduled_due_ns": 2_000_000_000u64, "last_scheduled_due_ns": 2_000_000_000u64})
        );
        summaries.push(parsed["groups"].clone());
    }
    assert_eq!(summaries[0], summaries[1]);
    assert!(!fixture.root.join("untouched-runtime").exists());
}

#[test]
fn skipped_observations_report_fixed_reasons_and_preserve_redaction() {
    const CANARY: &str = "private-unknown-skip-text";
    let fixture = Fixture::new();
    let seed = fixture.store();
    let session = "synthetic-source";
    let active = fixture.root.join("skip-runtime");
    let mut store = Store::open(&active.join("NetworkDiagnostic/data").join(DB)).unwrap();
    store
        .create_session(&seed.header(session).unwrap(), 1)
        .unwrap();
    let mut samples = seed.observations(session, "t0").unwrap();
    for (sample, reason) in samples.iter_mut().zip([
        ECHO_LAUNCH_BUDGET_REASON,
        WORKER_CAPACITY_REASON,
        "worker_concurrency_or_storage_unavailable",
        CANARY,
    ]) {
        sample.outcome = Outcome::Skipped;
        sample.send_state = SendState::NotAttempted;
        sample.dispatched_ns = None;
        sample.api_rtt_ms = None;
        sample.reason = Some(reason.into());
    }
    samples[4].reason = Some(WORKER_CAPACITY_REASON.into());
    store.write_batch(session, &samples).unwrap();
    store.finish(session, "completed").unwrap();
    let summary = String::from_utf8(cli_ok(
        cli(&active).args(["summary", session]).output().unwrap(),
    ))
    .unwrap();
    assert!(summary.contains(
        "recorded skipped observations echo_launch_budget=1, worker_capacity=1, unknown_reason=2"
    ));
    assert!(!summary.contains(CANARY));

    for (sensitive, expected) in [
        (
            true,
            json!({"echo_launch_budget":1,"worker_capacity":1,"unknown_reason":2}),
        ),
        (
            false,
            json!({"echo_launch_budget":0,"worker_capacity":0,"unknown_reason":4}),
        ),
    ] {
        let input = fixture.root.join(format!("skip-{sensitive}.json"));
        store
            .export_file(
                session,
                &input,
                diagnostic_storage::FileFormat::VerifiedJson,
                sensitive,
            )
            .unwrap();
        if !sensitive {
            let exported: Value = serde_json::from_slice(&fs::read(&input).unwrap()).unwrap();
            assert!(
                exported["observations"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|sample| sample["reason"].is_null())
            );
        }
        let output = String::from_utf8(cli_ok(fixture.run(&input))).unwrap();
        assert!(!output.contains(CANARY));
        let report: Value = serde_json::from_str(&output).unwrap();
        let coverage = &report["target_coverage"][0];
        assert_eq!(coverage["api_not_attempted_observations"], 4);
        assert_eq!(coverage["explicit_gap_slots"], 0);
        assert_eq!(coverage["skipped_observation_reasons"], expected);
    }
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
    value["observations"][1]["completed_ns"] = json!(3_500_000_000u64);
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
    let report = serde_json::to_value(report).unwrap();
    assert_eq!(
        report["groups"][0]["observation_window"],
        json!({
            "first_scheduled_due_ns": 0,
            "last_scheduled_due_ns": 2_000_000_000u64,
            "latest_completion_ns": 3_500_000_000u64,
        })
    );
    assert_eq!(
        report["groups"][1]["observation_window"],
        json!({
            "first_scheduled_due_ns": 3_000_000_000u64,
            "last_scheduled_due_ns": 4_000_000_000u64,
            "latest_completion_ns": 4_000_000_100u64,
        })
    );
}

#[test]
fn timeout_run_boundaries_require_adjacent_replies_on_the_same_path() {
    let fixture = Fixture::new();
    let seed = fixture.store();
    let session = "synthetic-source";
    let active = fixture.root.join("timeout-run-runtime");
    let mut store = Store::open(&active.join("NetworkDiagnostic/data").join(DB)).unwrap();
    let mut header = seed.header(session).unwrap();
    header.config.duration_seconds = 14;
    store.create_session(&header, 1).unwrap();
    let template = seed.observations(session, "t0").unwrap().remove(0);
    let samples: Vec<_> = [
        (0, Outcome::Reply, 0, 0, false),
        (1, Outcome::Timeout, 0, 0, false),
        (2, Outcome::Timeout, 0, 0, true),
        (3, Outcome::Reply, 0, 0, false),
        (4, Outcome::Timeout, 0, 0, false),
        (5, Outcome::Timeout, 1, 0, false),
        (6, Outcome::Reply, 1, 0, false),
        (8, Outcome::Timeout, 1, 0, false),
        (9, Outcome::LocalError, 1, 0, false),
        (10, Outcome::Timeout, 1, 1, false),
        (11, Outcome::Reply, 1, 1, true),
        (12, Outcome::Timeout, 1, 1, false),
        (13, Outcome::Reply, 1, 2, false),
    ]
    .into_iter()
    .map(
        |(sequence, outcome, route_epoch, segment_id, scheduling_impaired)| {
            let due = sequence * 1_000_000_000;
            let dispatched = outcome != Outcome::LocalError;
            ProbeObservation {
                sequence,
                route_epoch,
                segment_id,
                scheduled_due_ns: due,
                dispatched_ns: dispatched.then_some(due),
                completed_ns: due + 100,
                outcome,
                api_rtt_ms: (outcome == Outcome::Reply).then_some(10.0),
                send_state: if dispatched {
                    SendState::ApiSubmitted
                } else {
                    SendState::NotAttempted
                },
                scheduling_impaired,
                ..template.clone()
            }
        },
    )
    .collect();
    store.write_batch(session, &samples).unwrap();
    store.finish(session, "completed").unwrap();
    let summary = String::from_utf8(cli_ok(
        cli(&active).args(["summary", session]).output().unwrap(),
    ))
    .unwrap();
    assert!(summary.contains(
        "t0 recorded timeout runs raw=6 (adjacent reply before 3, after 3), quality-filtered=6 (adjacent reply before 2, after 1)"
    ));

    let input = fixture.root.join("timeout-runs.json");
    store
        .export_file(
            session,
            &input,
            diagnostic_storage::FileFormat::VerifiedJson,
            false,
        )
        .unwrap();
    let report: Value = serde_json::from_slice(&cli_ok(fixture.run(&input))).unwrap();
    assert_eq!(
        report["target_coverage"][0]["timeout_run_boundaries"],
        json!({
            "raw": {"runs":6,"preceded_by_adjacent_reply":3,"followed_by_adjacent_reply":3},
            "quality_filtered": {"runs":6,"preceded_by_adjacent_reply":2,"followed_by_adjacent_reply":1},
        })
    );
}

#[test]
fn replay_reports_sampling_and_coverage_for_targets_without_replies_or_rows() {
    let fixture = Fixture::new();
    let store = fixture.store();
    let mut bytes = Vec::new();
    store
        .export_json("synthetic-source", &mut bytes, false)
        .unwrap();
    let mut source: Value = serde_json::from_slice(&bytes).unwrap();
    source["header"]["target_count"] = json!(3);
    source["header"]["timeout_ms"] = json!(500);
    source["state"] = json!("interrupted");
    let items = source["observations"].as_array_mut().unwrap();
    items.truncate(2);
    let mut unavailable = items[0].clone();
    unavailable["target_id"] = json!("t2");
    unavailable["outcome"] = json!("target_unavailable");
    unavailable["api_rtt_ms"] = Value::Null;
    unavailable["dispatched_ns"] = Value::Null;
    unavailable["send_state"] = json!("not_attempted");
    items.insert(0, unavailable);
    source["events"] = json!([
        {"monotonic_ns": 2_000_000_000u64, "kind": "skipped_range", "data": {
            "target_id": "t2", "first_sequence": 1, "count": 1, "reason": "route_lookup_pending"
        }},
        {"monotonic_ns": 2_000_000_000u64, "kind": "skipped_range", "data": {
            "target_id": "t1", "first_sequence": 0, "count": 2, "reason": "collector_wake_gap"
        }},
        {"monotonic_ns": 2_150_000_000u64, "kind": "session_end", "data": {
            "stop_reason": "user_stop", "stop_horizon_ns": 2_000_000_000u64,
            "actual_end_ns": 2_150_000_000u64, "expected_slots_per_target": 2,
            "missing_due_slots": 3, "coverage_complete": false
        }}
    ]);
    let expected_targets = json!([
        {"target_id": "t0", "expected_due_slots": 2, "recorded_observations": 2,
         "api_submitted_observations": 2, "api_submission_failed_observations": 0,
         "api_not_attempted_observations": 0, "skipped_observation_reasons": null, "explicit_gap_slots": 0,
         "gap_evidence": null,
         "timed_echo_invocations": 2, "dispatch_lateness_p95_ms": 0.0,
         "late_dispatches": {"invocations": 0, "without_recorded_impairment_flag": 0},
         "timeout_run_boundaries": {
            "raw": {"runs":0,"preceded_by_adjacent_reply":0,"followed_by_adjacent_reply":0},
            "quality_filtered": {"runs":0,"preceded_by_adjacent_reply":0,"followed_by_adjacent_reply":0}
         }},
        {"target_id": "t1", "expected_due_slots": 2, "recorded_observations": 0,
         "api_submitted_observations": 0, "api_submission_failed_observations": 0,
         "api_not_attempted_observations": 0, "skipped_observation_reasons": null, "explicit_gap_slots": 2,
         "gap_evidence": {"collector_wake_gap_slots": 2, "route_lookup_pending_slots": 0,
            "session_end_collection_gap_slots": 0,
            "longest_range": {"reason": "collector_wake_gap", "slots": 2,
                "first_scheduled_due_ns": 0, "last_scheduled_due_ns": 1_000_000_000u64}},
         "timed_echo_invocations": 0, "dispatch_lateness_p95_ms": null, "late_dispatches": null,
         "timeout_run_boundaries": {"raw":null,"quality_filtered":null}},
        {"target_id": "t2", "expected_due_slots": 2, "recorded_observations": 1,
         "api_submitted_observations": 0, "api_submission_failed_observations": 0,
         "api_not_attempted_observations": 1, "skipped_observation_reasons": null, "explicit_gap_slots": 1,
         "gap_evidence": {"collector_wake_gap_slots": 0, "route_lookup_pending_slots": 1,
            "session_end_collection_gap_slots": 0,
            "longest_range": {"reason": "route_lookup_pending", "slots": 1,
                "first_scheduled_due_ns": 1_000_000_000u64, "last_scheduled_due_ns": 1_000_000_000u64}},
         "timed_echo_invocations": 0, "dispatch_lateness_p95_ms": null, "late_dispatches": null,
         "timeout_run_boundaries": {"raw":null,"quality_filtered":null}}
    ]);
    let input = fixture.root.join("target-coverage.json");
    for stop_reason in [Some("user_stop"), Some("collector_error"), None] {
        let mut expected = expected_targets.clone();
        if let Some(reason) = stop_reason {
            source["events"][2]["data"]["stop_reason"] = json!(reason);
        } else {
            source["events"].as_array_mut().unwrap().pop().unwrap();
            for target in expected.as_array_mut().unwrap() {
                target["expected_due_slots"] = Value::Null;
            }
        }
        fs::write(&input, serde_json::to_vec(&source).unwrap()).unwrap();
        let output = cli_ok(fixture.run(&input));
        let report: Value = serde_json::from_slice(&output).unwrap();
        assert_eq!(report["analysis_version"], "icmp-summary-v2");
        assert_eq!(
            report["sampling"],
            json!({"planned_duration_seconds": 5, "interval_ms": 1000, "timeout_ms": 500})
        );
        assert_eq!(report["target_coverage"], expected);
        if let Some(reason) = stop_reason {
            assert_eq!(report["coverage"]["status"], "recorded_window");
            assert_eq!(report["coverage"]["full_configured_duration"], false);
            assert_eq!(report["coverage"]["missing_due_slots"], 3);
            assert_eq!(report["coverage"]["stop_reason"], reason);
            assert_eq!(report["coverage"]["horizon_ns"], 2_000_000_000u64);
            assert_eq!(report["coverage"]["actual_end_ns"], 2_150_000_000u64);
        } else {
            assert_eq!(report["coverage"], json!({"status": "unknown"}));
        }
        let text = std::str::from_utf8(&output).unwrap();
        assert!(!text.contains("synthetic-source"));
    }
    source["events"][0]["data"]["reason"] = json!("private-gap-text");
    fs::write(&input, serde_json::to_vec(&source).unwrap()).unwrap();
    let rejected = fixture.run(&input);
    assert!(!rejected.status.success());
    assert!(rejected.stdout.is_empty());
    assert!(!String::from_utf8_lossy(&rejected.stderr).contains("private-gap-text"));

    source["events"][0]["data"]["reason"] = json!("route_lookup_pending");
    source["events"][1]["data"]["count"] = json!(1);
    source["events"].as_array_mut().unwrap().push(json!({
        "monotonic_ns": 2_000_000_000u64, "kind": "skipped_range", "data": {
            "target_id": "t1", "first_sequence": 1, "count": 1,
            "reason": "session_end_collection_gap"
        }
    }));
    fs::write(&input, serde_json::to_vec(&source).unwrap()).unwrap();
    let output = cli_ok(fixture.run(&input));
    let report: Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(
        report["target_coverage"][1]["gap_evidence"],
        json!({"collector_wake_gap_slots": 1, "route_lookup_pending_slots": 0,
            "session_end_collection_gap_slots": 1,
            "longest_range": {"reason": "collector_wake_gap", "slots": 1,
                "first_scheduled_due_ns": 0, "last_scheduled_due_ns": 0}})
    );
    // The first event belongs to t2, which has an observation at slot zero.
    source["events"][0]["data"]["first_sequence"] = json!(0);
    fs::write(&input, serde_json::to_vec(&source).unwrap()).unwrap();
    let rejected = fixture.run(&input);
    assert!(!rejected.status.success());
    assert!(rejected.stdout.is_empty());
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("gap overlaps an observation"));
    assert!(!fixture.root.join("untouched-runtime").exists());
}

#[test]
fn local_clock_anchors_are_ordered_typed_and_read_only() {
    const CANARY: &str = "private-anchor-reason";
    let fixture = Fixture::new();
    drop(fixture.store());
    let runtime = fixture.root.join("clock-runtime");
    let data = runtime.join("NetworkDiagnostic/data");
    fs::create_dir_all(&data).unwrap();
    let database = data.join(DB);
    fs::copy(fixture.root.join("synthetic.sqlite"), &database).unwrap();
    let session = "synthetic-source";
    let inspect = || {
        cli(&runtime)
            .args(["storage", "clock-anchors", session])
            .output()
            .unwrap()
    };

    let empty: Value = serde_json::from_slice(&cli_ok(inspect())).unwrap();
    assert_eq!(empty["clock_anchors"], json!([]));
    let store = Store::open(&database).unwrap();
    for (segment_id, monotonic_ns, utc_unix_ns) in [(1, 2_000_000_000, 52), (0, 0, 21)] {
        store
            .anchor(
                session,
                &ClockAnchor {
                    segment_id,
                    monotonic_ns,
                    utc_unix_ns,
                    uncertainty_ns: 12,
                    reason: CANARY.into(),
                },
            )
            .unwrap();
    }
    drop(store);
    let before = fs::read(&database).unwrap();
    let result = cli_ok(inspect());
    let report: Value = serde_json::from_slice(&result).unwrap();
    assert_eq!(
        report,
        json!({
            "format_version": 1,
            "clock_anchors": [
                {"segment_id":0, "monotonic_ns":0, "utc_unix_ns":21, "uncertainty_ns":12},
                {"segment_id":1, "monotonic_ns":2_000_000_000u64, "utc_unix_ns":52, "uncertainty_ns":12}
            ]
        })
    );
    assert_eq!(fs::read(&database).unwrap(), before);

    let store = Store::open(&database).unwrap();
    store
        .event(
            session,
            4,
            "clock_anchor",
            &json!({"segment_id":1,"monotonic_ns":7,"utc_unix_ns":53,"uncertainty_ns":12,"reason":CANARY}),
        )
        .unwrap();
    drop(store);
    let result = inspect();
    assert!(!result.status.success());
    assert!(result.stdout.is_empty());
    let error = String::from_utf8(result.stderr).unwrap();
    assert!(error.contains("invalid stored clock anchor"));
    assert!(!error.contains(CANARY));
}

#[test]
fn verified_export_publishes_only_after_bounded_replay_accepts_the_snapshot() {
    let fixture = Fixture::new();
    drop(fixture.store());
    let runtime = fixture.root.join("active");
    let data = runtime.join("NetworkDiagnostic/data");
    fs::create_dir_all(&data).unwrap();
    let database = data.join(DB);
    fs::copy(fixture.root.join("synthetic.sqlite"), &database).unwrap();
    let session = "synthetic-source";
    let export = |output: &Path, more: &[&str]| {
        cli(&runtime)
            .args(["export", session, "--output"])
            .arg(output)
            .args(more)
            .output()
            .unwrap()
    };
    let baseline = fs::read(&database).unwrap();
    let inspect = |id: &str| {
        cli(&runtime)
            .args(["storage", "check-session", id])
            .output()
            .unwrap()
    };
    let missing = inspect("private-nonexistent-session");
    assert!(!missing.status.success());
    let report: Value = serde_json::from_slice(&missing.stdout).unwrap();
    assert_eq!(report["status"], "missing");
    assert_eq!(report["reason"], "session_not_found");
    assert!(!String::from_utf8_lossy(&missing.stdout).contains("private-"));
    assert!(!String::from_utf8_lossy(&missing.stderr).contains("private-"));

    let inspected = cli_ok(inspect(session));
    let report: Value = serde_json::from_slice(&inspected).unwrap();
    assert_eq!(report["format_version"], 1);
    assert_eq!(report["status"], "passed");
    assert_eq!(report["state"], "completed");
    assert_eq!(report["target_count"], 1);
    assert_eq!(report["observation_count"], 5);
    assert_eq!(report["end_coverage"]["coverage_complete"], true);
    assert!(!String::from_utf8_lossy(&inspected).contains("private-"));
    assert!(!String::from_utf8_lossy(&inspected).contains("192.0.2."));
    assert_eq!(fs::read(&database).unwrap(), baseline);
    let checked = fixture.root.join("verified.json");
    let ordinary = fixture.root.join("ordinary.json");
    let message = String::from_utf8(cli_ok(export(&checked, &["--verify-replay"]))).unwrap();
    assert!(message.contains("Replay validation passed."));
    cli_ok(export(&ordinary, &[]));
    let checked_bytes = fs::read(&checked).unwrap();
    assert_eq!(checked_bytes, fs::read(ordinary).unwrap());
    cli_ok(fixture.run(&checked));
    assert_eq!(fs::read(&database).unwrap(), baseline);

    let store = Store::open(&database).unwrap();
    store.event(session, 5_000_000_000, "skipped_range",
        &json!({"target_id":"t0","first_sequence":4,"count":1,"reason":"session_end_collection_gap"}))
        .unwrap();
    drop(store);
    let failed_inspection = inspect(session);
    assert!(!failed_inspection.status.success());
    let report: Value = serde_json::from_slice(&failed_inspection.stdout).unwrap();
    assert_eq!(report["status"], "invalid");
    assert_eq!(report["reason"], "replay_rejected");
    assert_eq!(report["detail"], "gap overlaps an observation");
    assert!(report.get("end_coverage").is_none());
    let refused = fixture.root.join("refused.json");
    let result = export(&refused, &["--verify-replay"]);
    assert!(!result.status.success());
    assert!(result.stdout.is_empty());
    let error = String::from_utf8(result.stderr).unwrap();
    assert!(error.contains("gap overlaps an observation"));
    assert!(!refused.exists());
    assert_eq!(fs::read(&checked).unwrap(), checked_bytes);
    assert!(fs::read_dir(&fixture.root).unwrap().all(|entry| {
        !entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".network-diagnostic-export-")
    }));

    let csv = fixture.root.join("refused.csv");
    let result = export(&csv, &["--verify-replay", "--format", "csv"]);
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("requires JSON"));
    assert!(!csv.exists());
}

#[test]
fn redacted_coverage_exports_keep_typed_evidence_and_refuse_corrupt_windows() {
    const CANARY: &str = "synthetic-private-coverage-text";
    let fixture = Fixture::new();
    let mut store = fixture.store();
    let mut header = store.header("synthetic-source").unwrap();
    header.session_id = "synthetic-legacy-coverage".into();
    let session = &header.session_id;
    store.create_session(&header, 2).unwrap();
    let observations = store.observations("synthetic-source", "t0").unwrap();
    store.write_batch(session, &observations[..4]).unwrap();
    store
        .event(
            session,
            0,
            "storage_policy",
            &json!({"retention_days":7,"max_storage_mib":512,"note":CANARY}),
        )
        .unwrap();
    let end_ns = 5_000_000_000;
    store.event(session, end_ns, "skipped_range",
        &json!({"target_id":"t0","first_sequence":4,"count":1,"reason":"session_end_collection_gap",
            "note":CANARY})).unwrap();
    store
        .event(
            session,
            end_ns,
            "session_end",
            &json!({"stop_reason":"duration","stop_horizon_ns":end_ns,"actual_end_ns":end_ns,
            "expected_slots_per_target":5,"missing_due_slots":1,"coverage_complete":false,
            "note":CANARY}),
        )
        .unwrap();
    store.finish(session, "interrupted").unwrap();
    let path = fixture.root.join("typed-coverage.json");
    store
        .export_file(session, &path, diagnostic_storage::FileFormat::Json, false)
        .unwrap();
    let bytes = fs::read(&path).unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains(CANARY));
    let exported: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        exported["events"][0]["data"],
        json!({"retention_days":7,"max_storage_mib":512})
    );
    let report: Value = serde_json::from_slice(&cli_ok(fixture.run(&path))).unwrap();
    assert_eq!(report["coverage"]["status"], "recorded_window");
    assert_eq!(report["coverage"]["missing_due_slots"], 1);
    assert_eq!(report["target_coverage"][0]["explicit_gap_slots"], 1);

    store
        .event(
            session,
            end_ns,
            "skipped_range",
            &json!({"target_id":"t0","first_sequence":4,"count":1,"reason":CANARY}),
        )
        .unwrap();
    let refused = fixture.root.join("refused.json");
    let error = store
        .export_file(
            session,
            &refused,
            diagnostic_storage::FileFormat::Json,
            false,
        )
        .unwrap_err()
        .to_string();
    assert_eq!(error, "invalid stored skipped range for redacted export");
    assert!(!refused.exists());
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert!(fs::read_dir(&fixture.root).unwrap().all(|entry| {
        !entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".network-diagnostic-export-")
    }));
}

#[test]
fn default_export_projects_known_events_without_copying_untrusted_text() {
    const CANARY: &str = "synthetic-private-event-text";
    let fixture = Fixture::new();
    let store = fixture.store();
    let session = "synthetic-source";
    let cases = [
        (
            "clock_anchor",
            json!({"segment_id":0,"monotonic_ns":1,"utc_unix_ns":42,
            "uncertainty_ns":2,"reason":CANARY,"extra":{"note":CANARY}}),
        ),
        (
            "capability",
            json!({"route_notifications":"unavailable","fallback":CANARY,
            "reason":CANARY}),
        ),
        ("route_change_notification", json!({"refresh":CANARY})),
        (
            "route_change_notification",
            json!({"refresh":"before next per-destination probe",
            "extra":CANARY}),
        ),
        (
            "anomaly",
            json!({"target_id":"t0","sequence":0,"kind":CANARY,
            "confidence":"inconclusive"}),
        ),
        (
            "anomaly",
            json!({"target_id":"t0","sequence":0,
            "kind":"LatencySpike { threshold_ms: 250.0, provisional: true }",
            "confidence":"inconclusive","extra":CANARY}),
        ),
    ];
    for (kind, value) in &cases {
        store.event(session, 1, kind, value).unwrap();
    }
    let input = fixture.root.join("projected-events.json");
    store
        .export_file(session, &input, diagnostic_storage::FileFormat::Json, false)
        .unwrap();
    let export = fs::read_to_string(&input).unwrap();
    assert!(!export.contains(CANARY));
    let projected: Value = serde_json::from_str(&export).unwrap();
    let events: Vec<_> = projected["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["monotonic_ns"] == 1)
        .collect();
    assert_eq!(events.len(), cases.len());
    assert_eq!(
        events[0]["data"],
        json!({"segment_id":0,"monotonic_ns":1,
        "utc_unix_ns":42,"uncertainty_ns":2,"reason":"redacted"})
    );
    assert_eq!(
        events[1]["data"],
        json!({"route_notifications":"unavailable",
        "fallback":"redacted"})
    );
    assert_eq!(events[2]["kind"], "redacted_event");
    assert_eq!(
        events[3]["data"],
        json!({"refresh":"before next per-destination probe"})
    );
    assert_eq!(events[4]["kind"], "redacted_event");
    assert_eq!(events[5]["data"]["kind"], cases[5].1["kind"]);
    assert!(events[5]["data"].get("extra").is_none());
    let report = cli_ok(fixture.run(&input));
    assert!(!String::from_utf8(report).unwrap().contains(CANARY));

    let mut sensitive = Vec::new();
    store.export_json(session, &mut sensitive, true).unwrap();
    let sensitive: Value = serde_json::from_slice(&sensitive).unwrap();
    let original: Vec<_> = sensitive["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["monotonic_ns"] == 1)
        .map(|event| (event["kind"].as_str().unwrap(), event["data"].clone()))
        .collect();
    assert_eq!(original, cases);
}

#[test]
fn redacted_route_export_preserves_unknown_availability_and_rejects_unsafe_references() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    let mut header = store.header("synthetic-source").unwrap();
    header.session_id = "synthetic-legacy-routes".into();
    let session = &header.session_id;
    store.create_session(&header, 2).unwrap();
    let mut observations = store.observations("synthetic-source", "t0").unwrap();
    for (epoch, observation) in observations.iter_mut().enumerate() {
        observation.route_epoch = epoch as u64;
    }
    store.write_batch(session, &observations).unwrap();
    for (epoch, data) in [
        (0, json!({"target_id":"t0","epoch":0})),
        (1, json!({"target_id":"t0","epoch":1,"route":null})),
        (
            2,
            json!({"target_id":"t0","epoch":2,"route":"private-route-payload"}),
        ),
        (3, json!({"target_id":"private-route-reference","epoch":3})),
        (4, json!({"target_id":"t3","epoch":4})),
    ] {
        store
            .event(session, epoch * 1_000_000_000, "route", &data)
            .unwrap();
    }
    store.finish(session, "interrupted").unwrap();
    let input = fixture.root.join("redacted-legacy-routes.json");
    store
        .export_file(session, &input, diagnostic_storage::FileFormat::Json, false)
        .unwrap();
    let export = fs::read_to_string(&input).unwrap();
    assert!(!export.contains("private-route-"));
    let exported: Value = serde_json::from_str(&export).unwrap();
    let events = exported["events"].as_array().unwrap();
    assert_eq!(events.len(), 5);
    assert_eq!(events[0]["data"], json!({"target_id":"t0","epoch":0}));
    assert_eq!(
        events[1]["data"],
        json!({"target_id":"t0","epoch":1,"route_available":false})
    );
    assert_eq!(events[2]["data"], json!({"target_id":"t0","epoch":2}));
    assert!(
        events[3..]
            .iter()
            .all(|event| event["kind"] == "redacted_event")
    );

    let report: Value = serde_json::from_slice(&cli_ok(fixture.run(&input))).unwrap();
    let epochs = report["route_evidence"]["observed_epochs"]
        .as_array()
        .unwrap();
    assert_eq!(epochs[0]["availability"], "unknown");
    assert_eq!(epochs[0]["first_report_ns"], 0);
    assert_eq!(epochs[1]["availability"], "unavailable");
    assert_eq!(epochs[2]["availability"], "unknown");
    assert_eq!(epochs[2]["first_report_ns"], 2_000_000_000u64);
    assert!(epochs[3]["first_report_ns"].is_null());
    assert!(epochs[4]["first_report_ns"].is_null());
}

#[test]
fn replay_reports_route_availability_without_route_identities() {
    let fixture = Fixture::new();
    let store = fixture.store();
    let input = fixture.root.join("route-evidence.json");
    for sensitive in [false, true] {
        let mut bytes = Vec::new();
        store
            .export_json("synthetic-source", &mut bytes, sensitive)
            .unwrap();
        let mut source: Value = serde_json::from_slice(&bytes).unwrap();
        let available = source["events"]
            .as_array()
            .unwrap()
            .iter()
            .find(|event| event["kind"] == "route")
            .unwrap()
            .clone();
        let mut unavailable = available.clone();
        unavailable["monotonic_ns"] = json!(1_000_000_000u64);
        if sensitive {
            unavailable["data"]["route"] = Value::Null;
        } else {
            unavailable["data"]["route_available"] = json!(false);
        }
        let mut legacy = unavailable.clone();
        legacy["monotonic_ns"] = json!(2_000_000_000u64);
        legacy["data"]["epoch"] = json!(1);
        if sensitive {
            legacy["data"].as_object_mut().unwrap().remove("route");
        }
        let mut unobserved = unavailable.clone();
        unobserved["monotonic_ns"] = json!(4_000_000_000u64);
        unobserved["data"]["epoch"] = json!(3);
        source["events"] = json!([available, unavailable, legacy, unobserved]);
        source["observations"][2]["route_epoch"] = json!(1);
        source["observations"][3]["route_epoch"] = json!(1);
        source["observations"][4]["route_epoch"] = json!(2);
        fs::write(&input, serde_json::to_vec(&source).unwrap()).unwrap();
        let output = cli_ok(fixture.run(&input));
        let report: Value = serde_json::from_slice(&output).unwrap();
        assert_eq!(
            report["route_evidence"],
            json!({
                "observed_epochs": [
                    {"target_id": "t0", "route_epoch": 0, "availability": "conflicting",
                     "first_report_ns": 0},
                    {"target_id": "t0", "route_epoch": 1,
                     "availability": if sensitive { "unknown" } else { "unavailable" },
                     "first_report_ns": 2_000_000_000u64},
                    {"target_id": "t0", "route_epoch": 2, "availability": "unknown",
                     "first_report_ns": null}
                ],
                "reports_without_observations": 1
            })
        );
        let text = std::str::from_utf8(&output).unwrap();
        for identity in ["192.0.2.42", "192.0.2.43", "192.0.2.44", "interface_luid"] {
            assert!(!text.contains(identity));
        }
    }
    assert!(!fixture.root.join("untouched-runtime").exists());
}

#[test]
fn replay_reports_anchor_evidence_without_copying_utc_or_reason_text() {
    let fixture = Fixture::new();
    let store = fixture.store();
    let mut bytes = Vec::new();
    store
        .export_json("synthetic-source", &mut bytes, false)
        .unwrap();
    let mut source: Value = serde_json::from_slice(&bytes).unwrap();
    for observation in &mut source["observations"].as_array_mut().unwrap()[2..] {
        observation["segment_id"] = json!(1);
    }
    let anchor = |segment, elapsed, uncertainty| {
        json!({"kind": "clock_anchor", "monotonic_ns": elapsed, "data": {
            "segment_id": segment, "monotonic_ns": elapsed,
            "utc_unix_ns": 1_234_567_890_123_456_789u64,
            "uncertainty_ns": uncertainty, "reason": "synthetic-private-clock-explanation"
        }})
    };
    source["events"] = json!([
        anchor(0, 0, 45),
        anchor(0, 1_000_000_000, 20),
        anchor(3, 4_000_000_000u64, 120)
    ]);
    let input = fixture.root.join("clock-evidence.json");
    fs::write(&input, serde_json::to_vec(&source).unwrap()).unwrap();
    let output = cli_ok(fixture.run(&input));
    let report: Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(
        report["clock_evidence"],
        json!({
            "observed_segments": [
                {"segment_id": 0, "anchor_count": 2, "first_anchor_ns": 0,
                 "last_anchor_ns": 1_000_000_000u64, "max_anchor_uncertainty_ns": 45},
                {"segment_id": 1, "anchor_count": 0, "first_anchor_ns": null,
                 "last_anchor_ns": null, "max_anchor_uncertainty_ns": null}
            ],
            "anchors_without_observations": 1
        })
    );
    let text = std::str::from_utf8(&output).unwrap();
    assert!(!text.contains("1234567890123456789"));
    assert!(!text.contains("synthetic-private-clock-explanation"));
    assert!(!fixture.root.join("untouched-runtime").exists());
}

#[test]
fn replay_compares_only_eligible_timeout_slots_in_the_same_clock_segment() {
    let fixture = Fixture::new();
    let store = fixture.store();
    let mut bytes = Vec::new();
    store
        .export_json("synthetic-source", &mut bytes, false)
        .unwrap();
    let mut source: Value = serde_json::from_slice(&bytes).unwrap();
    let template = store
        .observations("synthetic-source", "t0")
        .unwrap()
        .remove(0);
    let mut observations = Vec::new();
    for target in 0..2 {
        for sequence in 0..10 {
            if matches!((target, sequence), (0, 9) | (1, 6)) {
                continue;
            }
            let mut item = template.clone();
            item.target_id = format!("t{target}");
            item.sequence = sequence;
            item.scheduled_due_ns = sequence * 1_000_000_000;
            let offset_ms = match (target, sequence) {
                (0, 1) => 2,
                (1, 1) => 12,
                (0, 2) => 10,
                (1, 2) => 6,
                (1, 3) => 9,
                (1, 4..=5) => 30,
                (1, 8) => 3,
                _ => 0,
            };
            let dispatch = item.scheduled_due_ns + offset_ms * 1_000_000;
            item.dispatched_ns = Some(dispatch);
            item.completed_ns = dispatch + 100;
            item.segment_id = u64::from(sequence >= 5 + target);
            item.route_epoch = u64::from(target == 0 && sequence >= 7);
            item.scheduling_impaired = target == 1 && sequence == 4;
            item.reason = None;
            item.outcome = match (target, sequence) {
                (0, 7) => Outcome::Unreachable,
                (0, 1) | (1, 2) | (_, 3..=6) => Outcome::Timeout,
                _ => Outcome::Reply,
            };
            item.api_rtt_ms = (item.outcome == Outcome::Reply).then_some(10.0);
            observations.push(item);
        }
    }
    source["header"]["target_count"] = json!(3);
    source["header"]["duration_seconds"] = json!(11);
    source["events"] = json!([]);
    observations.reverse();
    source["observations"] = serde_json::to_value(&observations).unwrap();
    let input = fixture.root.join("synthetic-timeout-comparison.json");
    fs::write(&input, serde_json::to_vec(&source).unwrap()).unwrap();
    let output = cli_ok(fixture.run(&input));
    let report: Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(
        report["timeout_comparisons"],
        json!([
            {"first_target_id": "t0", "second_target_id": "t1", "joint_eligible_slots": 5,
             "excluded_slots": {"first_only_recorded": 1, "second_only_recorded": 1,
                                "neither_recorded": null, "clock_mismatch": 1,
                                "scheduling_impaired": 1, "other_outcome": 1},
             "dispatch_separation": {"p95_ms": 10.0, "both_timeouts_p95_ms": 9.0,
                                     "joint_slots_with_late_invocation":0,
                                     "both_timeout_windows_without_overlap":1},
             "outcomes": {"both_replied": 2, "first_only_timed_out": 1,
                          "second_only_timed_out": 1, "both_timed_out": 1,
                          "longest_joint_timeout_streak": {"slots": 1,
                              "first_scheduled_due_ns": 3_000_000_000u64,
                              "last_scheduled_due_ns": 3_000_000_000u64}}},
            {"first_target_id": "t0", "second_target_id": "t2", "joint_eligible_slots": 0,
             "excluded_slots": {"first_only_recorded": 9, "second_only_recorded": 0,
                                "neither_recorded": null, "clock_mismatch": 0,
                                "scheduling_impaired": 0, "other_outcome": 0},
             "dispatch_separation": {"p95_ms": null, "both_timeouts_p95_ms": null,
                                     "joint_slots_with_late_invocation":null,
                                     "both_timeout_windows_without_overlap":null},
             "outcomes": null},
            {"first_target_id": "t1", "second_target_id": "t2", "joint_eligible_slots": 0,
             "excluded_slots": {"first_only_recorded": 9, "second_only_recorded": 0,
                                "neither_recorded": null, "clock_mismatch": 0,
                                "scheduling_impaired": 0, "other_outcome": 0},
             "dispatch_separation": {"p95_ms": null, "both_timeouts_p95_ms": null,
                                     "joint_slots_with_late_invocation":null,
                                     "both_timeout_windows_without_overlap":null},
             "outcomes": null}
        ])
    );
    assert_eq!(report["coverage"]["status"], "unknown");

    source["state"] = json!("interrupted");
    let gap = |id, first, count| {
        json!({"kind": "skipped_range", "monotonic_ns": 11_000_000_000u64, "data": {
            "target_id": id, "first_sequence": first, "count": count, "reason": "collector_wake_gap"
        }})
    };
    source["events"] = json!([
        gap("t0", 9, 2),
        gap("t1", 6, 1),
        gap("t1", 10, 1),
        gap("t2", 0, 11),
        {"kind": "session_end", "monotonic_ns": 11_000_000_000u64, "data": {
            "stop_reason": "duration", "stop_horizon_ns": 11_000_000_000u64,
            "actual_end_ns": 11_000_000_000u64, "expected_slots_per_target": 11,
            "missing_due_slots": 15, "coverage_complete": false
        }}
    ]);
    fs::write(&input, serde_json::to_vec(&source).unwrap()).unwrap();
    let output = cli_ok(fixture.run(&input));
    let finished: Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(finished["coverage"]["status"], "recorded_window");
    let mut expected = report["timeout_comparisons"].clone();
    for (index, neither) in [1, 2, 2].into_iter().enumerate() {
        expected[index]["excluded_slots"]["neither_recorded"] = json!(neither);
    }
    assert_eq!(finished["timeout_comparisons"], expected);
    assert!(!fixture.root.join("untouched-runtime").exists());
}

#[test]
fn paired_timeouts_report_late_invocations_and_nonoverlapping_windows() {
    let fixture = Fixture::new();
    let store = fixture.store();
    let mut bytes = Vec::new();
    store
        .export_json("synthetic-source", &mut bytes, false)
        .unwrap();
    let mut source: Value = serde_json::from_slice(&bytes).unwrap();
    let template = source["observations"][0].clone();
    source["header"]["target_count"] = json!(2);
    source["events"] = json!([]);
    let mut samples = Vec::new();
    for (sequence, windows) in [
        [(0, 150), (10, 20)],
        [(0, 10), (10, 20)],
        [(100, 200), (100, 200)],
        [(200, 220), (250, 275)],
    ]
    .into_iter()
    .enumerate()
    {
        let due = sequence as u64 * 1_000_000_000;
        for (target, (dispatch_ms, completion_ms)) in windows.into_iter().enumerate() {
            let mut item = template.clone();
            item["sequence"] = json!(sequence);
            item["target_id"] = json!(format!("t{target}"));
            item["scheduled_due_ns"] = json!(due);
            item["dispatched_ns"] = json!(due + dispatch_ms * 1_000_000);
            item["completed_ns"] = json!(due + completion_ms * 1_000_000);
            item["outcome"] = json!("timeout");
            item["api_rtt_ms"] = Value::Null;
            samples.push(item);
        }
    }
    source["observations"] = json!(samples);
    let input = fixture.root.join("paired-timing.json");
    fs::write(&input, serde_json::to_vec(&source).unwrap()).unwrap();
    let report: Value = serde_json::from_slice(&cli_ok(fixture.run(&input))).unwrap();
    let pair = &report["timeout_comparisons"][0];
    assert_eq!(pair["joint_eligible_slots"], 4);
    assert_eq!(pair["outcomes"]["both_timed_out"], 4);
    assert_eq!(
        pair["dispatch_separation"],
        json!({
            "p95_ms": 50.0,
            "both_timeouts_p95_ms": 50.0,
            "joint_slots_with_late_invocation": 2,
            "both_timeout_windows_without_overlap": 2,
        })
    );
}

#[test]
fn replay_recomputes_spikes_in_completion_order_and_resets_between_groups() {
    let fixture = Fixture::new();
    let store = fixture.store();
    let mut bytes = Vec::new();
    store
        .export_json("synthetic-source", &mut bytes, false)
        .unwrap();
    let mut source: Value = serde_json::from_slice(&bytes).unwrap();
    let template = source["observations"][0].clone();
    source["header"]["duration_seconds"] = json!(130);
    source["events"] = json!([]);
    source["observations"] = Value::Array(
        (0..126u64)
            .rev()
            .map(|sequence| {
                let mut item = template.clone();
                let due = sequence * 1_000_000_000;
                item["sequence"] = json!(sequence);
                item["scheduled_due_ns"] = json!(due);
                item["dispatched_ns"] = json!(due);
                item["completed_ns"] = json!(due + 100);
                item["api_rtt_ms"] = match sequence {
                    120 | 121 => json!(100.0),
                    122 => json!(200.0),
                    123 => json!(900.0),
                    124 => json!(251.0),
                    125 => Value::Null,
                    _ => json!(10.0),
                };
                if sequence == 119 {
                    item["completed_ns"] = json!(120_500_000_000u64);
                }
                if sequence == 123 {
                    item["scheduling_impaired"] = json!(true);
                }
                if sequence >= 124 {
                    item["route_epoch"] = json!(1);
                }
                if sequence == 125 {
                    item["segment_id"] = json!(1);
                    item["outcome"] = json!("timeout");
                }
                item
            })
            .collect(),
    );
    let input = fixture.root.join("synthetic-spikes.json");
    fs::write(&input, serde_json::to_vec(&source).unwrap()).unwrap();
    let output = cli_ok(fixture.run(&input));
    let report: Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(report["spike_detection_version"], "icmp-median-mad-v1");
    assert_eq!(
        report["groups"][0]["latency_spikes"],
        json!({
            "evaluated_replies": 123,
            "baseline_evaluated_replies": 3,
            "provisional_crossings": 0,
            "baseline_crossings": 2,
            "crossing_clusters": 1,
            "largest_crossing_cluster": {
                "crossing_count": 2,
                "first_crossing_completed_ns": 121_000_000_100u64,
                "last_crossing_completed_ns": 122_000_000_100u64
            },
            "peak_crossing": {
                "sequence": 122, "completed_ns": 122_000_000_100u64,
                "api_rtt_ms": 200.0, "threshold_ms": 50.0, "provisional": false
            }
        })
    );
    assert_eq!(
        report["groups"][1]["latency_spikes"],
        json!({
            "evaluated_replies": 1,
            "baseline_evaluated_replies": 0,
            "provisional_crossings": 1,
            "baseline_crossings": 0,
            "crossing_clusters": 1,
            "largest_crossing_cluster": {
                "crossing_count": 1,
                "first_crossing_completed_ns": 124_000_000_100u64,
                "last_crossing_completed_ns": 124_000_000_100u64
            },
            "peak_crossing": {
                "sequence": 124, "completed_ns": 124_000_000_100u64,
                "api_rtt_ms": 251.0, "threshold_ms": 250.0, "provisional": true
            }
        })
    );
    assert_eq!(report["groups"][2]["latency_spikes"], Value::Null);
    source["observations"].as_array_mut().unwrap().reverse();
    fs::write(&input, serde_json::to_vec(&source).unwrap()).unwrap();
    assert_eq!(cli_ok(fixture.run(&input)), output);
    assert!(!fixture.root.join("untouched-runtime").exists());

    let active = fixture.root.join("spike-summary");
    let mut local = Store::open(&active.join("NetworkDiagnostic/data").join(DB)).unwrap();
    let mut header = store.header("synthetic-source").unwrap();
    header.config.duration_seconds = 130;
    local.create_session(&header, 1).unwrap();
    let observations: Vec<ProbeObservation> =
        serde_json::from_value(source["observations"].clone()).unwrap();
    local
        .write_batch(&header.session_id, &observations)
        .unwrap();
    local.finish(&header.session_id, "completed").unwrap();
    let summary = cli_ok(
        cli(&active)
            .args(["summary", &header.session_id])
            .output()
            .unwrap(),
    );
    let summary = std::str::from_utf8(&summary).unwrap();
    assert!(summary.contains(
        "eligible replies=123 provisional=0 baseline=2 clusters=1 baseline evaluated replies=3"
    ));
    assert!(summary.contains(
        "largest crossing cluster: 2 crossings, completions 121.0000001s to 122.0000001s"
    ));
    assert!(
        summary.contains("slot=122 RTT=200 ms threshold=50 ms completed=122.0000001s (baseline)")
    );
    assert!(summary.contains("eligible replies=1 provisional=1 baseline=0"));
    assert!(
        summary
            .contains("slot=124 RTT=251 ms threshold=250 ms completed=124.0000001s (provisional)")
    );
    assert!(summary.contains("latency spike evidence unavailable (no eligible replies)"));
}

#[test]
fn replay_dispatch_lateness_uses_nearest_rank_and_includes_rejected_invocations() {
    let fixture = Fixture::new();
    let store = fixture.store();
    let mut bytes = Vec::new();
    store
        .export_json("synthetic-source", &mut bytes, false)
        .unwrap();
    let mut source: Value = serde_json::from_slice(&bytes).unwrap();
    source["header"]["duration_seconds"] = json!(20);
    source["events"] = json!([]);
    let template = source["observations"][0].clone();
    let items = (0..20u64)
        .rev()
        .map(|sequence| {
            let mut item = template.clone();
            let due_ns = sequence * 1_000_000_000;
            let lateness_ms = match sequence {
                16 => 99,
                17 => 100,
                18 => 101,
                19 => 300,
                _ => sequence,
            };
            let dispatch_ns = due_ns + lateness_ms * 1_000_000;
            item["sequence"] = json!(sequence);
            item["scheduled_due_ns"] = json!(due_ns);
            item["dispatched_ns"] = json!(dispatch_ns);
            item["completed_ns"] = json!(dispatch_ns + 100);
            item["scheduling_impaired"] = json!(matches!(sequence, 16 | 18));
            if sequence == 19 {
                item["outcome"] = json!("local_error");
                item["api_rtt_ms"] = Value::Null;
                item["send_state"] = json!("submission_failed");
            }
            item
        })
        .collect();
    source["observations"] = Value::Array(items);
    let input = fixture.root.join("dispatch-lateness.json");
    fs::write(&input, serde_json::to_vec(&source).unwrap()).unwrap();
    let output = cli_ok(fixture.run(&input));
    let report: Value = serde_json::from_slice(&output).unwrap();
    let target = &report["target_coverage"][0];
    assert_eq!(target["api_submitted_observations"], 19);
    assert_eq!(target["api_submission_failed_observations"], 1);
    assert_eq!(target["api_not_attempted_observations"], 0);
    assert_eq!(target["timed_echo_invocations"], 20);
    assert_eq!(target["dispatch_lateness_p95_ms"], 101.0);
    assert_eq!(
        target["late_dispatches"],
        json!({"invocations": 3, "without_recorded_impairment_flag": 2})
    );
    assert_eq!(report["coverage"], json!({"status": "unknown"}));
    assert!(!fixture.root.join("untouched-runtime").exists());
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
