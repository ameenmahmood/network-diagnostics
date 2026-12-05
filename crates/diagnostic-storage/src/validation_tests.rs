use super::*;
use crate::{
    maintenance::tests::Fixture,
    tests::{header, observation},
};

fn prepare(f: &Fixture) {
    let mut store = Store::open(&f.path).unwrap();
    store.create_session(&header(), 1).unwrap();
    store
        .write_batch("synthetic-session", &[observation()])
        .unwrap();
}
fn legacy_copy(f: &Fixture, id: u64) -> PathBuf {
    let path = f.root.join(format!("sessions.sqlite.pre-v2-{id:x}.sqlite"));
    std::fs::write(&path, std::fs::read(&f.path).unwrap()).unwrap();
    path
}
#[test]
fn checks_report_missing_and_unsupported_paths_without_creating_data() {
    let f = Fixture::new();
    let absent = f.root.join("absent/sessions.sqlite");
    let report = check_database(&absent);
    assert_eq!(report.status, CheckStatus::Missing);
    assert_eq!(report.reason, CheckReason::MissingFile);
    assert!(
        crate::backup_inventory_at(&absent)
            .unwrap()
            .entries
            .is_empty()
    );
    assert!(!f.root.join("absent").exists());
    assert_eq!(check_database(&f.root).reason, CheckReason::NotRegularFile);
    assert_eq!(
        check_database(Path::new("relative.sqlite")).reason,
        CheckReason::UnsupportedPath
    );
    assert_eq!(
        check_database(Path::new("//synthetic.invalid/share/sessions.sqlite")).reason,
        CheckReason::UnsupportedPath
    );
}
#[test]
fn valid_checks_are_readonly_and_do_not_recover_or_migrate() {
    let f = Fixture::new();
    prepare(&f);
    let before = std::fs::read(&f.path).unwrap();
    let report = check_database(&f.path);
    assert_eq!(report.status, CheckStatus::Passed);
    assert_eq!(report.schema_version, Some(2));
    let reader = Store::open_readonly(&f.path).unwrap();
    assert_eq!(reader.history().unwrap()[0].1, "running");
    drop(reader);
    assert_eq!(std::fs::read(&f.path).unwrap(), before);
    let legacy = Fixture::new();
    legacy.legacy();
    let bytes = std::fs::read(&legacy.path).unwrap();
    let report = check_database(&legacy.path);
    assert_eq!(report.status, CheckStatus::Passed);
    assert_eq!(report.schema_version, Some(1));
    assert_eq!(std::fs::read(&legacy.path).unwrap(), bytes);
    assert_eq!(std::fs::read_dir(&legacy.root).unwrap().count(), 1);
}
#[test]
fn unsupported_format_schema_and_shape_are_distinct_from_sqlite_corruption() {
    let f = Fixture::new();
    std::fs::write(&f.path, b"SYNTHETIC_PRIVATE_CANARY not a database").unwrap();
    assert_eq!(check_database(&f.path).reason, CheckReason::NotDatabase);
    std::fs::remove_file(&f.path).unwrap();
    let connection = Connection::open(&f.path).unwrap();
    connection.pragma_update(None, "user_version", 99).unwrap();
    drop(connection);
    let report = check_database(&f.path);
    assert_eq!(report.status, CheckStatus::Unsupported);
    assert_eq!(report.reason, CheckReason::SchemaVersion);
    assert_eq!(report.schema_version, Some(99));
    std::fs::remove_file(&f.path).unwrap();
    let connection = Connection::open(&f.path).unwrap();
    connection.pragma_update(None, "user_version", 2).unwrap();
    drop(connection);
    assert_eq!(check_database(&f.path).reason, CheckReason::SchemaShape);
    std::fs::remove_file(&f.path).unwrap();
    prepare(&f);
    let connection = Connection::open(&f.path).unwrap();
    connection.execute_batch("PRAGMA writable_schema=ON; UPDATE sqlite_schema SET rootpage=999999 WHERE name='observations'; PRAGMA writable_schema=OFF;").unwrap();
    drop(connection);
    assert_eq!(check_database(&f.path).status, CheckStatus::Corrupt);
}
#[test]
fn foreign_key_failure_is_inconsistent_and_blocks_backup_pruning() {
    let f = Fixture::new();
    prepare(&f);
    legacy_copy(&f, 1);
    legacy_copy(&f, 2);
    let connection = Connection::open(&f.path).unwrap();
    connection.execute_batch("PRAGMA foreign_keys=OFF; INSERT INTO events(session_id,monotonic_ns,kind,json) VALUES('synthetic-missing',0,'synthetic','{}');").unwrap();
    drop(connection);
    let report = check_database(&f.path);
    assert_eq!(report.status, CheckStatus::Inconsistent);
    assert_eq!(report.reason, CheckReason::ForeignKeyViolation);
    let store = Store::open_readonly(&f.path).unwrap();
    let policy = BackupPrunePolicy {
        keep_latest: 1,
        older_than_days: 1,
        max_delete: 16,
        include_legacy: true,
    };
    assert!(
        matches!(store.prune_backups(policy,u64::MAX,true),Err(StorageError::Validation(report)) if report.reason==CheckReason::ForeignKeyViolation)
    );
    assert_eq!(store.backup_inventory().unwrap().entries.len(), 2);
    drop(store);
    let connection = Connection::open(&f.path).unwrap();
    connection
        .execute(
            "CREATE TABLE pragma_foreign_key_check(synthetic INTEGER)",
            [],
        )
        .unwrap();
    drop(connection);
    assert_ne!(
        check_database(&f.path).status,
        CheckStatus::Passed,
        "a pragma-like table must not hide foreign-key violations"
    );
}

#[test]
fn missing_or_invalid_policy_is_inconsistent_and_preserves_database_bytes() {
    let f = Fixture::new();
    prepare(&f);
    let connection = Connection::open(&f.path).unwrap();
    connection
        .execute("DELETE FROM storage_policy", [])
        .unwrap();
    drop(connection);
    let before = std::fs::read(&f.path).unwrap();
    let report = check_database(&f.path);
    assert_eq!(report.status, CheckStatus::Inconsistent);
    assert_eq!(report.reason, CheckReason::StoragePolicyInvalid);
    assert_eq!(std::fs::read(&f.path).unwrap(), before);
    let connection = Connection::open(&f.path).unwrap();
    connection
        .execute_batch(
            "PRAGMA ignore_check_constraints=ON; INSERT INTO storage_policy VALUES(1,0,1);",
        )
        .unwrap();
    drop(connection);
    assert_eq!(
        check_database(&f.path).reason,
        CheckReason::StoragePolicyInvalid
    );
}
#[test]
fn cancellation_and_size_budgets_are_inconclusive_and_remove_progress_hook() {
    let f = Fixture::new();
    prepare(&f);
    let mut budget = Budget::new();
    budget.deadline = Instant::now();
    assert_eq!(
        check_path(&f.path, false, &budget).reason,
        CheckReason::BudgetExhausted
    );
    let mut budget = Budget::new();
    budget.max_bytes = 1;
    assert_eq!(
        check_path(&f.path, false, &budget).reason,
        CheckReason::SizeLimit
    );
    let mut budget = Budget::new();
    budget.interval = 1;
    budget.max_callbacks = 0;
    let mut connection =
        Connection::open_with_flags(&f.path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let report = check_connection(&mut connection, false, &budget);
    assert_eq!(report.status, CheckStatus::Inconclusive);
    assert_eq!(report.reason, CheckReason::BudgetExhausted);
    assert_eq!(
        connection
            .query_row("SELECT 1", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert!(connection.is_autocommit());
    assert_eq!(report.sqlite_code, Some(rusqlite::ffi::SQLITE_INTERRUPT));
    assert_eq!(check_database(&f.path).status, CheckStatus::Passed);
}

#[cfg(unix)]
#[test]
fn symbolic_links_are_explicitly_unsupported_without_following_the_target() {
    let f = Fixture::new();
    prepare(&f);
    let path = f.root.join("synthetic-link.sqlite");
    std::os::unix::fs::symlink(&f.path, &path).unwrap();
    assert_eq!(check_database(&path).reason, CheckReason::SymbolicLink);
}
#[test]
fn error_codes_are_classified_without_echoing_untrusted_text() {
    use rusqlite::ffi;
    for (code, status, reason) in [
        (
            ffi::SQLITE_PERM,
            CheckStatus::Unavailable,
            CheckReason::PermissionDenied,
        ),
        (
            ffi::SQLITE_BUSY,
            CheckStatus::Unavailable,
            CheckReason::Busy,
        ),
        (
            ffi::SQLITE_IOERR,
            CheckStatus::Unavailable,
            CheckReason::IoFailure,
        ),
        (
            ffi::SQLITE_READONLY,
            CheckStatus::Unavailable,
            CheckReason::ReadOnly,
        ),
        (
            ffi::SQLITE_CANTOPEN,
            CheckStatus::Unavailable,
            CheckReason::OpenFailed,
        ),
        (
            ffi::SQLITE_INTERRUPT,
            CheckStatus::Unavailable,
            CheckReason::Interrupted,
        ),
        (
            ffi::SQLITE_CORRUPT,
            CheckStatus::Corrupt,
            CheckReason::SqliteCorrupt,
        ),
        (
            ffi::SQLITE_NOTADB,
            CheckStatus::Unsupported,
            CheckReason::NotDatabase,
        ),
    ] {
        let error = rusqlite::Error::SqliteFailure(
            ffi::Error::new(code),
            Some("SYNTHETIC_PRIVATE_CANARY".into()),
        );
        let report = sql_failure(&error, &Budget::new());
        assert_eq!(report.status, status);
        assert_eq!(report.reason, reason);
        assert_eq!(report.sqlite_code, Some(code));
        assert!(!serde_json::to_string(&report).unwrap().contains("CANARY"));
    }
    let report = io_failure(&io::Error::new(
        io::ErrorKind::PermissionDenied,
        "SYNTHETIC_PRIVATE_CANARY",
    ));
    assert_eq!(report.reason, CheckReason::PermissionDenied);
    assert!(!format!("{}", StorageError::Validation(report)).contains("CANARY"));
}
#[test]
fn exclusive_reader_contention_reports_busy_then_recovers() {
    let f = Fixture::new();
    f.legacy();
    let connection = Connection::open(&f.path).unwrap();
    connection.execute_batch("BEGIN EXCLUSIVE").unwrap();
    let report = check_database(&f.path);
    assert_eq!(report.status, CheckStatus::Unavailable);
    assert_eq!(report.reason, CheckReason::Busy);
    connection.execute_batch("ROLLBACK").unwrap();
    assert_eq!(check_database(&f.path).status, CheckStatus::Passed);
}
#[test]
fn backups_remain_inspectable_when_main_is_missing_or_unreadable() {
    let f = Fixture::new();
    prepare(&f);
    let copy = legacy_copy(&f, 1);
    let before = std::fs::read(&copy).unwrap();
    std::fs::write(&f.path, b"synthetic broken").unwrap();
    let inventory = crate::backup_inventory_at(&f.path).unwrap();
    assert_eq!(inventory.entries[0].validation, BackupValidation::Legacy);
    assert_eq!(inventory.entries[0].inspection.status, CheckStatus::Passed);
    std::fs::remove_file(&f.path).unwrap();
    assert_eq!(
        crate::backup_inventory_at(&f.path).unwrap().entries.len(),
        1
    );
    assert_eq!(std::fs::read(copy).unwrap(), before);
}
#[test]
fn backup_reports_explain_unsupported_markers_and_incomplete_copies() {
    let f = Fixture::new();
    prepare(&f);
    let copy = legacy_copy(&f, 1);
    for marker in [777, -1] {
        let connection = Connection::open(&copy).unwrap();
        connection
            .pragma_update(None, "application_id", marker)
            .unwrap();
        drop(connection);
        let inventory = crate::backup_inventory_at(&f.path).unwrap();
        assert_eq!(
            inventory.entries[0].validation,
            BackupValidation::Unsupported
        );
        assert_eq!(
            inventory.entries[0].inspection.reason,
            CheckReason::BackupMarker
        );
    }
    let mut sidecar = copy.as_os_str().to_os_string();
    sidecar.push("-wal");
    std::fs::write(PathBuf::from(sidecar), b"synthetic incomplete").unwrap();
    let inventory = crate::backup_inventory_at(&f.path).unwrap();
    assert_eq!(
        inventory.entries[0].validation,
        BackupValidation::Incomplete
    );
    assert_eq!(
        inventory.entries[0].inspection.reason,
        CheckReason::IncompleteCopy
    );
}
