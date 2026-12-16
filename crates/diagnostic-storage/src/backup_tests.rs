use super::*;
use crate::maintenance::tests::Fixture;
use crate::tests::{header, observation};
use diagnostic_model::{SpaceFailure, SpaceProbe, SpaceReading};
use std::sync::atomic::{AtomicU64, Ordering};

struct FakeSpace(AtomicU64);
impl SpaceProbe for FakeSpace {
    fn sample(&self, _: &Path) -> SpaceReading {
        match self.0.load(Ordering::SeqCst) {
            u64::MAX => SpaceReading::Unavailable {
                reason: SpaceFailure::Denied,
                native_error: Some(5),
            },
            available_bytes => SpaceReading::Available { available_bytes },
        }
    }
}
fn fake(bytes: u64) -> Arc<FakeSpace> {
    Arc::new(FakeSpace(AtomicU64::new(bytes)))
}
fn copy(fixture: &Fixture, stamp: u64, marker: u32) -> PathBuf {
    let path = fixture
        .root
        .join(format!("sessions.sqlite.pre-v2-{stamp:x}.sqlite"));
    let connection = Connection::open(&path).unwrap();
    connection.execute_batch(BASE_SCHEMA).unwrap();
    connection.pragma_update(None, "user_version", 1).unwrap();
    connection
        .pragma_update(None, "application_id", marker)
        .unwrap();
    drop(connection);
    path
}
fn policy() -> BackupPrunePolicy {
    BackupPrunePolicy {
        keep_latest: 1,
        older_than_days: 1,
        max_delete: 16,
        include_legacy: false,
    }
}
const NOW: u64 = 100 * 86_400_000_000_000;

#[test]
fn low_space_refuses_final_evidence_but_allows_an_interrupted_marker() {
    let fixture = Fixture::new();
    let probe = fake(1024 * 1024 * 1024);
    let mut store = Store::open_guarded(&fixture.path, 512, probe.clone()).unwrap();
    let h = header();
    let session = &h.session_id;
    store.create_session(&h, 1).unwrap();
    store.write_batch(session, &[observation()]).unwrap();
    let tail = ProbeObservation {
        sequence: 1,
        scheduled_due_ns: 1_000_000_000,
        dispatched_ns: Some(1_000_000_000),
        completed_ns: 1_000_000_010,
        ..observation()
    };
    let coverage = EndCoverage {
        stop_reason: "user_stop".into(),
        stop_horizon_ns: 2_000_000_000,
        actual_end_ns: 2_000_000_001,
        expected_slots_per_target: 2,
        missing_due_slots: 0,
        coverage_complete: true,
    };
    probe.0.store(0, Ordering::SeqCst);
    assert!(matches!(
        store.finish_collection(session, &[tail], Some(&coverage), false),
        Err(StorageError::LowSpace {
            available_bytes: 0,
            ..
        })
    ));
    assert_eq!(store.history().unwrap()[0].1, "running");
    store.finish_collection(session, &[], None, true).unwrap();
    drop(store);

    let reader = Store::open_readonly(&fixture.path).unwrap();
    assert_eq!(reader.history().unwrap()[0].1, "interrupted");
    assert_eq!(reader.observations(session, "t0").unwrap().len(), 1);
    assert!(reader.recorded_end_coverage(session).unwrap().is_none());
    let mut export = Vec::new();
    reader.export_json(session, &mut export, false).unwrap();
    diagnostic_model::recording::Recording::from_reader(export.as_slice()).unwrap();
}

#[test]
fn low_or_unknown_space_pauses_new_data_but_preserves_reads_and_recovery() {
    let f = Fixture::new();
    let probe = fake(1024 * 1024 * 1024);
    let mut store = Store::open_guarded(&f.path, 512, probe.clone()).unwrap();
    let h = header();
    store.create_session(&h, 1).unwrap();
    store.write_batch(&h.session_id, &[observation()]).unwrap();
    probe.0.store(0, Ordering::SeqCst);
    assert!(matches!(
        store.write_batch(&h.session_id, &[observation()]),
        Err(StorageError::LowSpace {
            available_bytes: 0,
            ..
        })
    ));
    assert!(store.create_session(&h, 2).is_err());
    assert!(
        store
            .event(&h.session_id, 1, "synthetic", &serde_json::json!({}))
            .is_err()
    );
    assert_eq!(store.observations(&h.session_id, "t0").unwrap().len(), 1);
    assert_eq!(store.recover_interrupted().unwrap(), 1);
    store
        .configure_policy(diagnostic_model::StoragePolicy::default())
        .unwrap();
    probe.0.store(u64::MAX, Ordering::SeqCst);
    assert!(matches!(
        store.enforce_quota(),
        Err(StorageError::SpaceUnavailable {
            reason: SpaceFailure::Denied,
            ..
        })
    ));
    assert!(matches!(
        store.space_status().observation,
        SpaceReading::Unavailable { .. }
    ));
    assert!(
        Store::open_readonly(&f.path)
            .unwrap()
            .header(&h.session_id)
            .is_ok()
    );
    probe.0.store(1024 * 1024 * 1024, Ordering::SeqCst);
    assert!(store.enforce_quota().is_ok());
}
#[test]
fn emergency_maintenance_has_a_smaller_explicit_reserve() {
    let f = Fixture::new();
    let probe = fake(maintenance::RESERVE);
    let mut store = Store::open_guarded(&f.path, 512, probe.clone()).unwrap();
    assert!(store.enforce_quota().is_err());
    assert!(store.maintenance_step(NOW).is_ok());
    probe.0.store(maintenance::RESERVE - 1, Ordering::SeqCst);
    assert!(matches!(
        store.maintenance_step(NOW),
        Err(StorageError::LowSpace { .. })
    ));
}
#[test]
fn low_space_refuses_migration_without_changing_schema_or_publishing_backup() {
    let f = Fixture::new();
    f.legacy();
    assert!(matches!(
        Store::open_guarded(&f.path, 512, fake(0)),
        Err(StorageError::LowSpace { .. })
    ));
    let reader = Store::open_readonly(&f.path).unwrap();
    assert_eq!(
        reader.storage_status(NOW).unwrap().database_schema_version,
        1
    );
    assert_eq!(reader.history().unwrap().len(), 1);
    assert_eq!(reader.backup_bytes().unwrap(), 0);
}
#[test]
fn falling_space_during_backup_removes_only_owned_partial_copy() {
    struct Falling(AtomicU64);
    impl SpaceProbe for Falling {
        fn sample(&self, _: &Path) -> SpaceReading {
            SpaceReading::Available {
                available_bytes: if self.0.fetch_add(1, Ordering::SeqCst) == 0 {
                    1024 * 1024 * 1024
                } else {
                    0
                },
            }
        }
    }
    let f = Fixture::new();
    f.legacy();
    assert!(matches!(
        Store::open_guarded(&f.path, 512, Arc::new(Falling(AtomicU64::new(0)))),
        Err(StorageError::LowSpace { .. })
    ));
    assert_eq!(
        Store::open_readonly(&f.path)
            .unwrap()
            .backup_inventory()
            .unwrap()
            .total_bytes,
        0
    );
}
#[test]
fn pruning_previews_then_deletes_only_old_healthy_excess_copies() {
    let f = Fixture::new();
    let store = Store::open(&f.path).unwrap();
    let oldest = copy(&f, 1, MARKER);
    let newest = copy(&f, 2, MARKER);
    let legacy = copy(&f, 3, 0);
    let invalid = copy(&f, 4, 777);
    let corrupt = f.root.join("sessions.sqlite.pre-v2-5.sqlite");
    std::fs::write(&corrupt, b"synthetic corrupt").unwrap();
    let unknown = f.root.join("sessions.sqlite.pre-synthetic.sqlite");
    std::fs::write(&unknown, b"unrecognized").unwrap();
    let temporary = f.root.join("sessions.sqlite.pre-v2-6.tmp");
    std::fs::write(&temporary, b"partial").unwrap();
    let preview = store.prune_backups(policy(), NOW, false).unwrap();
    assert_eq!(preview.entries.len(), 1);
    assert_eq!(preview.entries[0].id, "v2-1");
    assert!(oldest.exists());
    let applied = store.prune_backups(policy(), NOW, true).unwrap();
    assert_eq!(applied.entries[0].outcome, "deleted");
    assert!(applied.deleted_bytes > 0);
    assert!(!oldest.exists());
    for path in [
        &newest, &legacy, &invalid, &corrupt, &unknown, &temporary, &f.path,
    ] {
        assert!(path.exists());
    }
    let mut explicit = policy();
    explicit.include_legacy = true;
    let report = store.prune_backups(explicit, NOW, true).unwrap();
    assert_eq!(report.entries[0].id, "v2-2");
    assert!(legacy.exists());
}
#[test]
fn corrupt_newest_does_not_displace_the_only_healthy_copy() {
    let f = Fixture::new();
    let store = Store::open(&f.path).unwrap();
    let only = copy(&f, 1, MARKER);
    std::fs::write(f.root.join("sessions.sqlite.pre-v2-ff.sqlite"), b"corrupt").unwrap();
    let result = store.prune_backups(policy(), NOW, true).unwrap();
    assert!(result.entries.is_empty());
    assert_eq!(result.protected_healthy_copies, 1);
    assert!(only.exists());
}
#[test]
fn age_and_delete_bounds_preserve_newer_copies() {
    let f = Fixture::new();
    let store = Store::open(&f.path).unwrap();
    for stamp in [1, 2, 3, NOW - 1, NOW + 1] {
        copy(&f, stamp, MARKER);
    }
    let mut p = policy();
    p.max_delete = 1;
    let report = store.prune_backups(p, NOW, true).unwrap();
    assert_eq!(report.entries.len(), 1);
    assert_eq!(report.entries[0].id, "v2-1");
    let mut invalid = p;
    invalid.keep_latest = 0;
    assert!(store.prune_backups(invalid, NOW, true).is_err());
}
#[test]
fn inventory_counts_unknown_and_incomplete_but_never_validates_sidecars() {
    let f = Fixture::new();
    let store = Store::open(&f.path).unwrap();
    let path = copy(&f, 1, MARKER);
    let sidecar = PathBuf::from(format!("{}-wal", path.display()));
    std::fs::write(sidecar, b"partial").unwrap();
    std::fs::write(
        f.root.join("sessions.sqlite.pre-unrecognized.sqlite"),
        b"unknown",
    )
    .unwrap();
    std::fs::write(f.root.join("sessions.sqlite.pre-v2-2.tmp"), b"temp").unwrap();
    let inventory = store.backup_inventory().unwrap();
    assert_eq!(inventory.entries.len(), 4);
    assert!(inventory.entries.iter().all(|e| matches!(
        e.validation,
        BackupValidation::Incomplete | BackupValidation::Unrecognized
    )));
    assert_eq!(store.backup_bytes().unwrap(), inventory.total_bytes);
    assert!(
        store
            .prune_backups(policy(), NOW, true)
            .unwrap()
            .entries
            .is_empty()
    );
}
#[test]
fn immutable_validation_handles_reserved_uri_characters_without_writing() {
    let mut f = Fixture::new();
    let special = f.root.join("synthetic # % café");
    std::fs::create_dir(&special).unwrap();
    f.path = special.join("sessions.sqlite");
    let store = Store::open(&f.path).unwrap();
    // Fixture copy helper uses root; move this standalone snapshot into the data directory.
    let original = copy(&f, 1, MARKER);
    let target = special.join(original.file_name().unwrap());
    std::fs::rename(original, &target).unwrap();
    let before = std::fs::read(&target).unwrap();
    let count = std::fs::read_dir(&special).unwrap().count();
    assert_eq!(
        store.backup_inventory().unwrap().entries[0].validation,
        BackupValidation::Managed
    );
    assert_eq!(std::fs::read(&target).unwrap(), before);
    assert_eq!(std::fs::read_dir(special).unwrap().count(), count);
}
#[test]
fn directory_and_validation_limits_are_explicit_and_fail_closed() {
    let f = Fixture::new();
    let store = Store::open(&f.path).unwrap();
    for stamp in 1..=65 {
        copy(&f, stamp, MARKER);
    }
    let inventory = store.backup_inventory().unwrap();
    assert_eq!(
        inventory
            .entries
            .iter()
            .filter(|e| e.validation == BackupValidation::NotChecked)
            .count(),
        1
    );
    for stamp in 66..=257 {
        std::fs::write(
            f.root.join(format!("sessions.sqlite.pre-v2-{stamp:x}.tmp")),
            b"x",
        )
        .unwrap();
    }
    assert!(store.backup_inventory().is_err());
    assert!(store.enforce_quota().is_err());
    assert!(store.prune_backups(policy(), NOW, true).is_err());
    assert!(f.root.join("sessions.sqlite.pre-v2-1.sqlite").exists());
}
#[test]
fn changed_candidate_is_retained_and_bad_current_database_blocks_pruning() {
    let f = Fixture::new();
    let store = Store::open(&f.path).unwrap();
    let first = copy(&f, 1, MARKER);
    copy(&f, 2, MARKER);
    let artifacts = store.scan_backups().unwrap();
    let item = artifacts.iter().find(|a| a.path == first).unwrap();
    std::fs::write(&first, b"changed").unwrap();
    assert!(remove_unchanged(item).is_err());
    assert!(first.exists());
    // Controlled schema corruption affects only this synthetic temporary database.
    store.connection.execute_batch("PRAGMA writable_schema=ON; UPDATE sqlite_schema SET rootpage=999999 WHERE name='sessions'; PRAGMA writable_schema=OFF;").unwrap();
    drop(store);
    let reader = Store::open_readonly(&f.path).unwrap();
    assert!(reader.prune_backups(policy(), NOW, true).is_err());
    assert!(first.exists());
}

#[test]
fn migration_marks_only_the_standalone_snapshot_and_bounded_scan_refuses_overflow() {
    let f = Fixture::new();
    f.legacy();
    let store = Store::open(&f.path).unwrap();
    assert_eq!(
        store.backup_inventory().unwrap().entries[0].validation,
        BackupValidation::Managed
    );
    assert_eq!(
        store
            .connection
            .query_row("PRAGMA application_id", [], |r| r.get::<_, u32>(0))
            .unwrap(),
        0
    );
    for index in 0..1025 {
        std::fs::write(f.root.join(format!("unrelated-{index}")), b"x").unwrap();
    }
    assert!(store.backup_bytes().is_err());
    assert!(store.prune_backups(policy(), NOW, true).is_err());
}

#[cfg(unix)]
#[test]
fn symlink_artifacts_are_never_followed_or_deleted() {
    let f = Fixture::new();
    let store = Store::open(&f.path).unwrap();
    let target = copy(&f, 1, MARKER);
    let link = f.root.join("sessions.sqlite.pre-v2-2.sqlite");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    assert_eq!(store.backup_inventory().unwrap().entries.len(), 1);
    assert!(
        store
            .prune_backups(policy(), NOW, true)
            .unwrap()
            .entries
            .is_empty()
    );
    assert!(
        std::fs::symlink_metadata(link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
}

#[test]
fn callback_budget_is_shared_and_deferred_entries_preserve_copies() {
    let f = Fixture::new();
    let store = Store::open(&f.path).unwrap();
    let paths: Vec<_> = (1..=3).map(|stamp| copy(&f, stamp, MARKER)).collect();
    let before: Vec<_> = paths.iter().map(|p| std::fs::read(p).unwrap()).collect();
    let calibration = Budget::test_callbacks(u64::MAX);
    assert_eq!(
        validation::check_path(&paths[0], true, &calibration).status,
        CheckStatus::Passed
    );
    let per_copy = calibration.used_callbacks();
    assert!(per_copy > 0);
    let budget = Budget::test_callbacks(per_copy);
    let (_, inventory) =
        inspect_artifacts_with_budget(store.scan_backups().unwrap(), &budget).unwrap();
    let entries = &inventory.entries;
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0].validation, BackupValidation::Managed);
    assert_eq!(entries[0].inspection.status, CheckStatus::Passed);
    assert_eq!(entries[1].validation, BackupValidation::NotChecked);
    assert_eq!(entries[1].inspection.reason, CheckReason::BudgetExhausted);
    assert_eq!(
        entries[1].inspection.sqlite_code,
        Some(rusqlite::ffi::SQLITE_INTERRUPT)
    );
    assert_eq!(entries[2].validation, BackupValidation::NotChecked);
    assert_eq!(entries[2].inspection.reason, CheckReason::BudgetExhausted);
    assert_eq!(entries[2].inspection.sqlite_code, None);
    assert_eq!(budget.used_callbacks(), per_copy + 1);
    assert_eq!(
        inventory.total_bytes,
        paths
            .iter()
            .map(|p| p.metadata().unwrap().len())
            .sum::<u64>()
    );
    // A fresh independent inventory does not inherit the cancelled connection
    // hook/state, and inspection never edits or deletes any of the copies.
    assert!(
        store
            .backup_inventory()
            .unwrap()
            .entries
            .iter()
            .all(|e| e.validation == BackupValidation::Managed)
    );
    for (path, bytes) in paths.iter().zip(before) {
        assert_eq!(std::fs::read(path).unwrap(), bytes);
    }
}

#[test]
fn exhausted_sql_budget_keeps_incomplete_and_unknown_reasons_explicit() {
    let f = Fixture::new();
    let store = Store::open(&f.path).unwrap();
    let healthy = copy(&f, 1, MARKER);
    let incomplete = f.root.join("sessions.sqlite.pre-v2-2.tmp");
    let unknown = f.root.join("sessions.sqlite.pre-synthetic.sqlite");
    std::fs::write(&incomplete, b"SYNTHETIC_PARTIAL").unwrap();
    std::fs::write(&unknown, b"SYNTHETIC_UNKNOWN").unwrap();
    let budget = Budget::test_callbacks(0);
    let (_, inventory) =
        inspect_artifacts_with_budget(store.scan_backups().unwrap(), &budget).unwrap();
    assert_eq!(inventory.entries.len(), 3);
    assert_eq!(budget.used_callbacks(), 1);
    for (validation, reason) in [
        (BackupValidation::NotChecked, CheckReason::BudgetExhausted),
        (BackupValidation::Incomplete, CheckReason::IncompleteCopy),
        (
            BackupValidation::Unrecognized,
            CheckReason::UnrecognizedName,
        ),
    ] {
        assert!(
            inventory
                .entries
                .iter()
                .any(|e| e.validation == validation && e.inspection.reason == reason)
        );
    }
    assert_eq!(
        inventory
            .entries
            .iter()
            .filter(|e| e.inspection.sqlite_code.is_some())
            .count(),
        1
    );
    assert_eq!(
        inventory.total_bytes,
        [&healthy, &incomplete, &unknown]
            .iter()
            .map(|p| p.metadata().unwrap().len())
            .sum::<u64>()
    );
    assert!(healthy.exists());
    assert_eq!(std::fs::read(incomplete).unwrap(), b"SYNTHETIC_PARTIAL");
    assert_eq!(std::fs::read(unknown).unwrap(), b"SYNTHETIC_UNKNOWN");
}
