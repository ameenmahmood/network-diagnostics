//! Kills only dedicated synthetic test children, never the CLI or a live writer.
//! Update hooks stop actual Store operations inside known SQLite transactions.
use super::*;
use crate::{
    maintenance::tests::Fixture,
    tests::{header, observation},
};
use rusqlite::hooks::Action;
use std::{
    process::{Child, Command, Stdio},
    time::Instant,
};

const NOW: u64 = 100 * 86_400_000_000_000;
const SESSION: &str = "synthetic-session";

struct OwnedChild(Child);
impl Drop for OwnedChild {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn terminate_at(fixture: &Fixture, case: &str, stage: &str) {
    std::fs::write(
        fixture.root.join("synthetic-recovery-owner"),
        b"test-only-v1",
    )
    .unwrap();
    let mut child = OwnedChild(
        Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "recovery_tests::fixture_child_entry",
                "--ignored",
                "--nocapture",
            ])
            .env("ND_SYNTHETIC_RECOVERY_ROOT", &fixture.root)
            .env("ND_SYNTHETIC_RECOVERY_CASE", case)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if std::fs::read(fixture.root.join("ready")).ok().as_deref() == Some(stage.as_bytes()) {
            break;
        }
        assert!(
            child.0.try_wait().unwrap().is_none(),
            "synthetic child exited before boundary {case}"
        );
        assert!(
            Instant::now() < deadline,
            "synthetic child handshake timed out: {case}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    // This Child handle was returned by our own current-test-binary spawn.
    child.0.kill().unwrap();
    assert!(!child.0.wait().unwrap().success());
}
fn pause(root: &Path, stage: &str) -> ! {
    std::fs::write(root.join("ready"), stage).unwrap();
    loop {
        std::thread::park_timeout(Duration::from_secs(1));
    }
}
fn rows(first: u64, count: u64) -> Vec<ProbeObservation> {
    (first..first + count)
        .map(|sequence| {
            let mut item = observation();
            item.sequence = sequence;
            item.scheduled_due_ns = sequence * 1_000_000_000;
            item.dispatched_ns = Some(item.scheduled_due_ns);
            item.completed_ns = item.scheduled_due_ns + 10;
            item
        })
        .collect()
}
fn hook(
    store: &mut Store,
    root: &Path,
    table: &'static str,
    action: Action,
    at: usize,
    stage: &'static str,
) {
    let root = root.to_owned();
    let mut seen = 0;
    store
        .connection
        .update_hook(Some(move |actual, _: &str, name: &str, _| {
            if actual == action && name == table {
                seen += 1;
                if seen == at {
                    pause(&root, stage);
                }
            }
        }))
        .unwrap();
}

#[test]
#[ignore = "internal synthetic child fixture, launched only by recovery parent tests"]
fn fixture_child_entry() {
    let root = PathBuf::from(
        std::env::var_os("ND_SYNTHETIC_RECOVERY_ROOT").expect("internal fixture root required"),
    )
    .canonicalize()
    .unwrap();
    assert!(root.starts_with(std::env::temp_dir().canonicalize().unwrap()));
    assert!(
        root.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("nd-storage-")
    );
    assert_eq!(
        std::fs::read(root.join("synthetic-recovery-owner")).unwrap(),
        b"test-only-v1"
    );
    let case = std::env::var("ND_SYNTHETIC_RECOVERY_CASE").unwrap();
    // Bounded orphan lifetime even if a parent crashes; no product watchdog.
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(30));
        std::process::exit(90);
    });
    let path = root.join("sessions.sqlite");
    if case == "migration" {
        let mut store = Store {
            connection: Connection::open(&path).unwrap(),
            path: Some(path),
            space_probe: None,
        };
        hook(
            &mut store,
            &root,
            "storage_policy",
            Action::SQLITE_INSERT,
            1,
            "migration_uncommitted",
        );
        store.initialize_with_budget(512 * 1024 * 1024).unwrap();
        panic!("migration hook did not stop inside its transaction");
    }
    let mut store = Store::open(&path).unwrap();
    let mut h = header();
    h.config.duration_seconds = 1000;
    store.create_session(&h, 1).unwrap();
    store.write_batch(SESSION, &rows(0, 4)).unwrap();
    match case.as_str() {
        "committed" => pause(&root, "committed_wal"),
        "batch" => {
            hook(
                &mut store,
                &root,
                "observations",
                Action::SQLITE_INSERT,
                128,
                "batch_uncommitted",
            );
            store.write_batch(SESSION, &rows(4, 256)).unwrap();
        }
        "finalize-before" | "finalize-after" => {
            if case == "finalize-before" {
                hook(
                    &mut store,
                    &root,
                    "sessions",
                    Action::SQLITE_UPDATE,
                    1,
                    "final_state_uncommitted",
                );
            }
            let coverage = EndCoverage {
                stop_reason: "user_stop".into(),
                stop_horizon_ns: 6_000_000_000,
                actual_end_ns: 6_000_000_001,
                expected_slots_per_target: 6,
                missing_due_slots: 0,
                coverage_complete: true,
            };
            store
                .finish_collection(SESSION, &rows(4, 2), Some(&coverage), false)
                .unwrap();
            if case == "finalize-after" {
                pause(&root, "final_state_committed");
            }
        }
        "retention" => {
            for chunk in rows(4, 596).chunks(256) {
                store.write_batch(SESSION, chunk).unwrap();
            }
            store.finish(SESSION, "completed").unwrap();
            let mut recent = h;
            recent.session_id = "recent".into();
            store.create_session(&recent, NOW).unwrap();
            store.write_batch("recent", &rows(0, 1)).unwrap();
            store.finish("recent", "completed").unwrap();
            let first = store.maintenance_step(NOW).unwrap();
            assert_eq!(first.data_rows_deleted, 256);
            hook(
                &mut store,
                &root,
                "observations",
                Action::SQLITE_DELETE,
                128,
                "retention_uncommitted",
            );
            store.maintenance_step(NOW).unwrap();
        }
        _ => panic!("unknown synthetic recovery case"),
    }
    panic!("fixture operation missed its transaction boundary");
}

fn integrity(store: &Store) {
    assert_eq!(
        store
            .connection
            .query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "ok"
    );
    assert_eq!(
        store
            .connection
            .query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| {
                read_integer(r, 0)
            })
            .unwrap(),
        0
    );
}

fn write_restore_fixture(store: &mut Store) {
    store.create_session(&header(), 2).unwrap();
    let mut samples = rows(0, 5);
    for (index, sample) in samples.iter_mut().enumerate() {
        sample.api_rtt_ms = Some(10.0 * (index + 1) as f64);
        sample.reason = Some("synthetic-restore-private".into());
    }
    store.write_batch(SESSION, &samples).unwrap();
    store
        .event(
            SESSION,
            5_000_000_000,
            "session_end",
            &serde_json::json!({
                "stop_reason": "duration",
                "stop_horizon_ns": 5_000_000_000u64,
                "actual_end_ns": 5_000_000_000u64,
                "expected_slots_per_target": 5,
                "missing_due_slots": 0,
                "coverage_complete": true,
            }),
        )
        .unwrap();
    store.finish(SESSION, "completed").unwrap();
}

fn redacted_restore_export(store: &Store) -> Vec<u8> {
    let mut bytes = Vec::new();
    store.export_json(SESSION, &mut bytes, false).unwrap();
    bytes
}

fn verify_restored_copy(
    source: &Fixture,
    kind: &str,
    version: u32,
    expected: &[u8],
    policy: diagnostic_model::StoragePolicy,
) {
    let inventory = backup_inventory_at(&source.path).unwrap();
    let prefix = format!("{kind}-");
    let matches: Vec<_> = inventory
        .entries
        .iter()
        .filter(|entry| {
            entry
                .id
                .as_deref()
                .is_some_and(|id| id.starts_with(&prefix))
        })
        .collect();
    assert_eq!(matches.len(), 1);
    let entry = matches[0];
    assert_eq!(entry.validation, BackupValidation::Managed);
    assert_eq!(entry.inspection.schema_version, Some(version));
    let id = entry.id.as_ref().unwrap();
    let snapshot_path = source.root.join(format!("sessions.sqlite.pre-{id}.sqlite"));
    let snapshot_bytes = std::fs::read(&snapshot_path).unwrap();
    let source_bytes = std::fs::read(&source.path).unwrap();

    let restore = Fixture::new();
    // Copy only the published snapshot into an independently allocated runtime.
    let mut destination = std::fs::File::create_new(&restore.path).unwrap();
    destination.write_all(&snapshot_bytes).unwrap();
    drop(destination);
    assert_eq!(std::fs::read_dir(&restore.root).unwrap().count(), 1);
    assert_eq!(check_database(&restore.path).status, CheckStatus::Passed);
    let reader = Store::open_readonly(&restore.path).unwrap();
    integrity(&reader);
    let status = reader.storage_status(NOW).unwrap();
    assert_eq!(status.database_schema_version, version);
    assert!(!status.incremental_reclamation);
    assert_eq!(reader.policy().unwrap(), policy);
    assert_eq!(
        reader.history().unwrap(),
        vec![
            (SESSION.into(), "completed".into(), 2),
            ("legacy".into(), "completed".into(), 1)
        ]
    );
    let actual = redacted_restore_export(&reader);
    assert!(actual == expected, "restored redacted export changed");
    assert_eq!(
        reader.header(SESSION).unwrap().config.targets,
        header().config.targets
    );
    let stored = reader.observations(SESSION, "t0").unwrap();
    assert_eq!(stored.len(), 5);
    assert!(
        stored
            .iter()
            .all(|row| row.reason.as_deref() == Some("synthetic-restore-private"))
    );
    let recording = diagnostic_model::recording::Recording::from_reader(actual.as_slice()).unwrap();
    assert_eq!(recording.event_count(), 1);
    assert!(recording.end().unwrap().coverage_complete);
    assert_eq!(
        recording
            .observations()
            .iter()
            .map(|row| row.api_rtt_ms)
            .collect::<Vec<_>>(),
        vec![Some(10.0), Some(20.0), Some(30.0), Some(40.0), Some(50.0)]
    );
    let text = std::str::from_utf8(&actual).unwrap();
    assert!(!text.contains("synthetic-restore-private") && !text.contains("192.0.2.1"));
    drop(reader);
    assert!(std::fs::read(&restore.path).unwrap() == snapshot_bytes);

    // The restored v1 copy migrates through the normal writer open. Both
    // restored versions then accept independent writes and reopen cleanly.
    let writer = Store::open(&restore.path).unwrap();
    assert_eq!(
        writer.storage_status(NOW).unwrap().database_schema_version,
        2
    );
    assert_eq!(writer.policy().unwrap(), policy);
    assert!(
        redacted_restore_export(&writer) == expected,
        "migration changed the restored export"
    );
    let mut extra = header();
    extra.session_id = "restore-only".into();
    writer.create_session(&extra, 4).unwrap();
    writer.finish(&extra.session_id, "completed").unwrap();
    drop(writer);
    let reader = Store::open_readonly(&restore.path).unwrap();
    assert!(reader.exists(&extra.session_id).unwrap());
    integrity(&reader);
    assert!(std::fs::read(snapshot_path).unwrap() == snapshot_bytes);
    assert!(std::fs::read(&source.path).unwrap() == source_bytes);
}

#[test]
fn migration_backup_restores_committed_wal_data_into_an_independent_store() {
    let source = Fixture::new();
    source.legacy();
    let connection = Connection::open(&source.path).unwrap();
    connection
        .execute_batch("PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0;")
        .unwrap();
    // Pin the pre-write reader so finish() cannot checkpoint the new data.
    let pinned = Store::open_readonly(&source.path).unwrap();
    let read_transaction = pinned.connection.unchecked_transaction().unwrap();
    assert!(!pinned.exists(SESSION).unwrap());
    let main_before = std::fs::read(&source.path).unwrap();
    let mut legacy = Store {
        connection,
        path: Some(source.path.clone()),
        space_probe: None,
    };
    write_restore_fixture(&mut legacy);
    let expected = redacted_restore_export(&legacy);
    assert!(std::fs::read(&source.path).unwrap() == main_before);
    assert!(!pinned.exists(SESSION).unwrap());
    assert!(
        std::fs::metadata(source.root.join("sessions.sqlite-wal"))
            .unwrap()
            .len()
            > 32
    );
    let migrated = Store::open(&source.path).unwrap();
    assert_eq!(
        migrated
            .storage_status(NOW)
            .unwrap()
            .database_schema_version,
        2
    );
    drop(migrated);
    drop(read_transaction);
    drop(pinned);
    drop(legacy);
    verify_restored_copy(
        &source,
        "v2",
        1,
        &expected,
        diagnostic_model::StoragePolicy::default(),
    );
}

#[test]
fn compaction_backup_restores_custom_policy_and_pre_rebuild_data() {
    let source = Fixture::new();
    source.legacy();
    let mut writer = Store::open(&source.path).unwrap();
    let policy = diagnostic_model::StoragePolicy {
        retention_days: 3,
        max_storage_mib: 16,
    };
    writer.configure_policy(policy).unwrap();
    write_restore_fixture(&mut writer);
    assert!(!writer.storage_status(NOW).unwrap().incremental_reclamation);
    let expected = redacted_restore_export(&writer);
    writer.compact_legacy().unwrap();
    assert!(writer.storage_status(NOW).unwrap().incremental_reclamation);
    let mut later = header();
    later.session_id = "after-compaction".into();
    writer.create_session(&later, 3).unwrap();
    writer.finish(&later.session_id, "completed").unwrap();
    drop(writer);
    verify_restored_copy(&source, "compact", 2, &expected, policy);
}

#[test]
fn process_termination_preserves_committed_wal_and_rolls_back_partial_store_batch() {
    for (case, stage) in [
        ("committed", "committed_wal"),
        ("batch", "batch_uncommitted"),
    ] {
        let fixture = Fixture::new();
        terminate_at(&fixture, case, stage);
        assert!(
            std::fs::metadata(fixture.root.join("sessions.sqlite-wal"))
                .unwrap()
                .len()
                > 32
        );
        let reader = Store::open_readonly(&fixture.path).unwrap();
        assert_eq!(reader.observations(SESSION, "t0").unwrap().len(), 4);
        assert_eq!(reader.history().unwrap()[0].1, "running");
        drop(reader);
        let store = Store::open(&fixture.path).unwrap();
        integrity(&store);
        assert_eq!(store.recover_interrupted().unwrap(), 1);
        assert_eq!(store.recover_interrupted().unwrap(), 0);
        assert_eq!(store.history().unwrap()[0].1, "interrupted");
        drop(store);
        assert_eq!(
            Store::open_readonly(&fixture.path)
                .unwrap()
                .observations(SESSION, "t0")
                .unwrap()
                .len(),
            4
        );
    }
}
#[test]
fn terminated_finalization_recovers_the_whole_terminal_transaction_or_none_of_it() {
    for (case, stage, row_count, state, recovered) in [
        (
            "finalize-before",
            "final_state_uncommitted",
            4,
            "running",
            1,
        ),
        ("finalize-after", "final_state_committed", 6, "completed", 0),
    ] {
        let fixture = Fixture::new();
        terminate_at(&fixture, case, stage);
        let reader = Store::open_readonly(&fixture.path).unwrap();
        integrity(&reader);
        assert_eq!(reader.history().unwrap()[0].1, state);
        assert_eq!(reader.observations(SESSION, "t0").unwrap().len(), row_count);
        assert_eq!(
            reader
                .recorded_end_coverage(SESSION)
                .unwrap()
                .map(|coverage| coverage.expected_slots_per_target),
            (recovered == 0).then_some(6),
        );
        drop(reader);

        let store = Store::open(&fixture.path).unwrap();
        assert_eq!(store.recover_interrupted().unwrap(), recovered);
        assert_eq!(store.recover_interrupted().unwrap(), 0);
        let state_after_recovery = if recovered == 1 { "interrupted" } else { state };
        assert_eq!(store.history().unwrap()[0].1, state_after_recovery);
        let export = redacted_restore_export(&store);
        diagnostic_model::recording::Recording::from_reader(export.as_slice()).unwrap();
    }
}

#[test]
fn interrupted_retention_rolls_back_current_step_and_resumes_prior_purging() {
    let fixture = Fixture::new();
    terminate_at(&fixture, "retention", "retention_uncommitted");
    let mut store = Store::open(&fixture.path).unwrap();
    integrity(&store);
    assert_eq!(
        store
            .connection
            .query_row(
                "SELECT count(*) FROM observations WHERE session_id=?1",
                [SESSION],
                |r| read_integer(r, 0)
            )
            .unwrap(),
        344
    );
    assert!(store.header(SESSION).is_err());
    assert_eq!(store.storage_status(NOW).unwrap().purging_sessions, 1);
    let mut deleted = 0;
    for _ in 0..4 {
        let report = store.maintenance_step(NOW).unwrap();
        assert!(report.data_rows_deleted <= 256);
        deleted += report.data_rows_deleted;
        if !report.more_expired_data {
            break;
        }
    }
    assert_eq!(deleted, 344);
    assert!(!store.exists(SESSION).unwrap());
    assert_eq!(store.observations("recent", "t0").unwrap().len(), 1);
    integrity(&store);
}
#[test]
fn killed_migration_keeps_old_schema_data_and_consistent_safety_copy() {
    let fixture = Fixture::new();
    fixture.legacy();
    terminate_at(&fixture, "migration", "migration_uncommitted");
    let reader = Store::open_readonly(&fixture.path).unwrap();
    integrity(&reader);
    assert_eq!(
        reader.storage_status(NOW).unwrap().database_schema_version,
        1
    );
    assert_eq!(reader.header("legacy").unwrap().session_id, "legacy");
    assert_eq!(
        reader
            .connection
            .query_row(
                "SELECT count(*) FROM sqlite_schema WHERE name='storage_policy'",
                [],
                |r| read_integer(r, 0)
            )
            .unwrap(),
        0
    );
    assert_eq!(reader.backup_inventory().unwrap().entries.len(), 1);
    let snapshot = std::fs::read_dir(&fixture.root)
        .unwrap()
        .map(|v| v.unwrap().path())
        .find(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .contains(".pre-v2-")
                && p.extension().is_some_and(|v| v == "sqlite")
        })
        .unwrap();
    let backup = Store::open_readonly(&snapshot).unwrap();
    integrity(&backup);
    assert!(backup.header("legacy").is_ok());
    drop(backup);
    drop(reader);
    let store = Store::open(&fixture.path).unwrap();
    integrity(&store);
    assert_eq!(
        store.storage_status(NOW).unwrap().database_schema_version,
        2
    );
    assert!(store.header("legacy").is_ok());
}

#[test]
fn malformed_database_corpus_refuses_pruning_and_preserves_original_artifacts() {
    for case in 0..5 {
        let fixture = Fixture::new();
        let mut store = Store::open(&fixture.path).unwrap();
        store.create_session(&header(), 1).unwrap();
        store.write_batch(SESSION, &rows(0, 1)).unwrap();
        store.finish(SESSION, "completed").unwrap();
        drop(store);
        // Copy only a closed, checkpointed synthetic database.
        let original = std::fs::read(&fixture.path).unwrap();
        let copies = [
            fixture.root.join("sessions.sqlite.pre-v2-1.sqlite"),
            fixture.root.join("sessions.sqlite.pre-v2-2.sqlite"),
        ];
        for copy in &copies {
            std::fs::write(copy, &original).unwrap();
        }
        let policy = BackupPrunePolicy {
            keep_latest: 1,
            older_than_days: 1,
            max_delete: 16,
            include_legacy: true,
        };
        let reader = Store::open_readonly(&fixture.path).unwrap();
        assert_eq!(
            reader
                .prune_backups(policy, NOW, false)
                .unwrap()
                .entries
                .len(),
            1
        );
        drop(reader);
        let mut damaged = original.clone();
        match case {
            0 => damaged = b"synthetic non-SQLite data".to_vec(),
            1 => damaged.clear(),
            2 => damaged.truncate(64),
            3 => damaged[0] ^= 0xff,
            4 => damaged[60..64].copy_from_slice(&(DATABASE_SCHEMA_VERSION + 1).to_be_bytes()),
            _ => unreachable!(),
        }
        std::fs::write(&fixture.path, &damaged).unwrap();
        let result = Store::open_readonly(&fixture.path)
            .and_then(|reader| reader.prune_backups(policy, NOW, true));
        assert!(
            result.is_err(),
            "malformed database case {case} must retain recovery copies"
        );
        assert_eq!(std::fs::read(&fixture.path).unwrap(), damaged);
        for copy in copies {
            assert_eq!(std::fs::read(copy).unwrap(), original);
        }
    }
}
