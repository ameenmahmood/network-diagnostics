use super::*;
use crate::tests::{header, observation};

pub(crate) struct Fixture {
    pub(crate) root: PathBuf,
    pub(crate) path: PathBuf,
}
impl Fixture {
    pub(crate) fn new() -> Self {
        let root = std::env::temp_dir().canonicalize().unwrap().join(format!(
            "nd-storage-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        let path = root.join("sessions.sqlite");
        Self { root, path }
    }
    pub(crate) fn legacy(&self) {
        let connection = Connection::open(&self.path).unwrap();
        connection.execute_batch(BASE_SCHEMA).unwrap();
        connection.pragma_update(None, "user_version", 1).unwrap();
        let mut h = header();
        h.session_id = "legacy".into();
        connection
            .execute(
                "INSERT INTO sessions VALUES('legacy',1,'completed',?1)",
                [serde_json::to_string(&h).unwrap()],
            )
            .unwrap();
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let temp = std::env::temp_dir().canonicalize().unwrap();
        if let Ok(path) = self.root.canonicalize() {
            // Only the freshly created, explicitly named synthetic-test subtree.
            assert!(path.starts_with(temp));
            assert!(
                path.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("nd-storage-")
            );
            std::fs::remove_dir_all(path).unwrap();
        }
    }
}
fn add_samples(store: &mut Store, id: &str, created: u64, count: u64) {
    let mut h = header();
    h.session_id = id.into();
    store.create_session(&h, created).unwrap();
    let values: Vec<_> = (0..count)
        .map(|sequence| {
            let mut value = observation();
            value.sequence = sequence;
            value.reason = Some("synthetic".repeat(20));
            value
        })
        .collect();
    for chunk in values.chunks(256) {
        store.write_batch(id, chunk).unwrap();
    }
    store.finish(id, "completed").unwrap();
}

#[test]
fn policy_persists_and_readonly_queries_cannot_change_it() {
    let fixture = Fixture::new();
    let store = Store::open(&fixture.path).unwrap();
    let policy = StoragePolicy {
        retention_days: 3,
        max_storage_mib: 16,
    };
    store.configure_policy(policy).unwrap();
    drop(store);
    let reader = Store::open_readonly(&fixture.path).unwrap();
    assert_eq!(reader.policy().unwrap(), policy);
    assert!(reader.configure_policy(StoragePolicy::default()).is_err());
    assert_eq!(reader.policy().unwrap(), policy);
    assert!(
        reader
            .configure_policy(StoragePolicy {
                retention_days: 0,
                max_storage_mib: 16
            })
            .is_err()
    );
}

#[test]
fn legacy_readonly_is_unchanged_and_migration_snapshot_contains_old_schema_and_data() {
    let fixture = Fixture::new();
    fixture.legacy();
    let original = std::fs::read(&fixture.path).unwrap();
    let reader = Store::open_readonly(&fixture.path).unwrap();
    assert_eq!(reader.policy().unwrap(), StoragePolicy::default());
    assert_eq!(reader.pragma_u64("user_version").unwrap(), 1);
    drop(reader);
    assert_eq!(std::fs::read(&fixture.path).unwrap(), original);
    assert_eq!(std::fs::read_dir(&fixture.root).unwrap().count(), 1);
    // Keep a legacy WAL connection open with an uncheckpointed committed row.
    // The snapshot must include that row, not just the old main file.
    let wal = Connection::open(&fixture.path).unwrap();
    wal.execute_batch("PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0;")
        .unwrap();
    let mut wal_header = header();
    wal_header.session_id = "wal-only".into();
    wal.execute(
        "INSERT INTO sessions VALUES('wal-only',2,'completed',?1)",
        [serde_json::to_string(&wal_header).unwrap()],
    )
    .unwrap();
    let store = Store::open(&fixture.path).unwrap();
    assert_eq!(store.pragma_u64("user_version").unwrap(), 2);
    assert_eq!(store.header("legacy").unwrap().schema_version, 1);
    assert!(store.backup_bytes().unwrap() > 0);
    let backup = std::fs::read_dir(&fixture.root)
        .unwrap()
        .map(|item| item.unwrap().path())
        .find(|path| path.to_string_lossy().contains(".pre-v2-"))
        .unwrap();
    let snapshot = Store::open_readonly(&backup).unwrap();
    assert_eq!(snapshot.pragma_u64("user_version").unwrap(), 1);
    assert_eq!(snapshot.header("legacy").unwrap().session_id, "legacy");
    assert_eq!(snapshot.header("wal-only").unwrap().session_id, "wal-only");
}

#[test]
fn migration_failure_preserves_v1_and_keeps_safety_snapshot() {
    let fixture = Fixture::new();
    fixture.legacy();
    let connection = Connection::open(&fixture.path).unwrap();
    connection
        .execute("CREATE TABLE storage_policy(conflict TEXT)", [])
        .unwrap();
    drop(connection);
    assert!(Store::open(&fixture.path).is_err());
    let reader = Store::open_readonly(&fixture.path).unwrap();
    assert_eq!(reader.pragma_u64("user_version").unwrap(), 1);
    assert!(reader.header("legacy").is_ok());
    assert!(reader.backup_bytes().unwrap() > 0);
}

#[test]
fn budget_accounts_for_backups_and_lowering_limit_does_not_delete_evidence() {
    let fixture = Fixture::new();
    let mut store = Store::open(&fixture.path).unwrap();
    add_samples(&mut store, "kept", 1, 1);
    let backup = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(fixture.root.join("sessions.sqlite.pre-synthetic.sqlite"))
        .unwrap();
    backup.set_len(15 * 1024 * 1024).unwrap();
    drop(backup);
    store
        .configure_policy(StoragePolicy {
            retention_days: 7,
            max_storage_mib: 16,
        })
        .unwrap();
    assert!(store.enforce_quota().is_err());
    assert!(store.header("kept").is_ok());
    store
        .configure_policy(StoragePolicy {
            retention_days: 7,
            max_storage_mib: 32,
        })
        .unwrap();
    assert!(store.enforce_quota().is_ok());
    assert!(store.storage_status(1).unwrap().retained_backup_bytes >= 15 * 1024 * 1024);
}

#[test]
fn backup_budget_failure_leaves_legacy_readable_without_partial_backup() {
    let fixture = Fixture::new();
    fixture.legacy();
    let filler = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(fixture.root.join("sessions.sqlite.pre-synthetic.sqlite"))
        .unwrap();
    filler.set_len(15 * 1024 * 1024).unwrap();
    drop(filler);
    assert!(Store::open_with_backup_budget(&fixture.path, 16).is_err());
    let reader = Store::open_readonly(&fixture.path).unwrap();
    assert_eq!(reader.pragma_u64("user_version").unwrap(), 1);
    assert!(reader.header("legacy").is_ok());
    assert!(!std::fs::read_dir(&fixture.root).unwrap().any(|item| {
        item.unwrap()
            .path()
            .extension()
            .is_some_and(|extension| extension == "tmp")
    }));
}

#[test]
fn retention_is_bounded_resumable_and_reclaims_new_database_pages() {
    let fixture = Fixture::new();
    let mut store = Store::open(&fixture.path).unwrap();
    let now = 10 * 86_400 * 1_000_000_000u64;
    add_samples(&mut store, "expired", 1, 600);
    add_samples(&mut store, "recent", now, 2);
    let before = store.pragma_u64("page_count").unwrap();
    assert_eq!(store.pragma_u64("auto_vacuum").unwrap(), 2);
    let first = store.maintenance_step(now).unwrap();
    assert_eq!(first.data_rows_deleted, 256);
    assert!(first.more_expired_data);
    assert!(store.header("expired").is_err());
    assert!(store.header("recent").is_ok());
    assert_eq!(store.observations("recent", "t0").unwrap().len(), 2);
    drop(store);
    let mut store = Store::open(&fixture.path).unwrap();
    assert_eq!(store.observations("recent", "t0").unwrap().len(), 2);
    assert_eq!(store.storage_status(now).unwrap().purging_sessions, 1);
    for _ in 0..128 {
        let report = store.maintenance_step(now).unwrap();
        assert!(report.data_rows_deleted <= 256);
        if !report.more_expired_data && report.pages_reclaimed == 0 {
            break;
        }
    }
    assert!(!store.exists("expired").unwrap());
    assert_eq!(store.observations("recent", "t0").unwrap().len(), 2);
    assert!(store.pragma_u64("page_count").unwrap() < before);
    assert_eq!(store.storage_status(now).unwrap().purging_sessions, 0);
}

#[test]
fn running_session_prevents_policy_change_and_retention() {
    let mut store = Store::memory().unwrap();
    let h = header();
    store.create_session(&h, 1).unwrap();
    assert!(store.configure_policy(StoragePolicy::default()).is_err());
    assert!(store.maintenance_step(20 * 86_400 * 1_000_000_000).is_err());
    assert!(store.header(&h.session_id).is_ok());
}

#[test]
fn pinned_reader_defers_checkpoint_and_keeps_a_consistent_snapshot() {
    let fixture = Fixture::new();
    let mut store = Store::open(&fixture.path).unwrap();
    add_samples(&mut store, "expired", 1, 400);
    let reader = Store::open_readonly(&fixture.path).unwrap();
    let now = 20 * 86_400 * 1_000_000_000;
    reader
        .read_snapshot::<_, StorageError>(|reader| {
            reader.header("expired")?;
            let report = store.maintenance_step(now)?;
            assert!(report.checkpoint_deferred);
            assert!(reader.header("expired").is_ok());
            assert!(store.header("expired").is_err());
            Ok(())
        })
        .unwrap();
    drop(reader);
    let report = store.maintenance_step(now).unwrap();
    assert!(!report.checkpoint_deferred);
}

#[test]
fn legacy_compaction_cancellation_preserves_rows_and_removes_progress_hook() {
    let fixture = Fixture::new();
    fixture.legacy();
    let mut store = Store::open(&fixture.path).unwrap();
    add_samples(&mut store, "synthetic", 1, 600);
    assert_eq!(store.pragma_u64("auto_vacuum").unwrap(), 0);
    assert!(store.compact_with_timeout(Duration::ZERO).is_err());
    assert_eq!(store.observations("synthetic", "t0").unwrap().len(), 600);
    assert_eq!(
        store
            .connection
            .query_row("PRAGMA quick_check", [], |row| row.get::<_, String>(0))
            .unwrap(),
        "ok"
    );
    let mut item = observation();
    item.sequence = 600;
    store.write_batch("synthetic", &[item]).unwrap();
    store.compact_legacy().unwrap();
    assert_eq!(store.pragma_u64("auto_vacuum").unwrap(), 2);
    assert_eq!(store.observations("synthetic", "t0").unwrap().len(), 601);
}
