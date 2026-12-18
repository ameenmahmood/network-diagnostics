# Read-only storage checks

Implemented in internal 0.1.5 on 2026-12-05. `storage check` reports basic SQLite/schema readability for the configured runtime database. It does not migrate, recover sessions, repair data, start probes or acquire the monitoring writer lock. A missing runtime stays missing. It prints JSON and exits zero only for `passed`; every other result exits nonzero with a fixed explanation.

```powershell
& $nd storage check
& $nd storage check-session SESSION_ID
& $nd storage backups list
```

A successful report has operational `format_version: 1`, `status: passed`, `reason: checks_passed`, the observed schema version, and nullable numeric `sqlite_code`/`native_code`. These are separate from telemetry/export schema v1 and database schema v2. No original error text, paths, table names or row values are reflected into diagnostics. Absent codes/versions stay null.

| Status | Meaning and representative reasons |
| --- | --- |
| `passed` | Supported tables/columns, valid v2 storage policy, successful quick check and no observed foreign-key violation |
| `missing` | File absent; no creation attempted |
| `unsupported` | Non-SQLite format, unknown schema/shape, unsupported path, symbolic link/nonregular entry or unknown backup marker |
| `corrupt` | SQLite reported corruption or quick-check failure; this does not establish a hardware fault or its cause |
| `inconsistent` | Foreign-key violation or missing/invalid stored policy; distinct from physical corruption |
| `unavailable` | Permission, busy/locked, read-only recovery, open/I/O or other SQL failure; an unrequested interruption is also explicit |
| `inconclusive` | Budget, size/inspection limit, incomplete standalone copy or detected change prevented completion |

Classification uses numeric SQLite/OS results and fixed reasons. A non-database header is unsupported rather than asserted corrupt. A progress interruption caused by this check's budget is inconclusive; other observed error codes are retained and classified independently. `CANTOPEN` is not automatically labeled permission denial. [SQLite result codes](https://sqlite.org/rescode.html).

## Scope and bounds

Checks use a fresh read-only connection, connection-local `query_only`/`trusted_schema` settings and a read transaction. They verify the supported schema, required tables/columns and v2 policy row, then run `quick_check(1)` and a separate foreign-key check. A successful result does not validate every stored JSON record, all indexes/uniqueness, authenticity, complete application semantics or a proven restore. It is not a confirmed network/storage root cause. [SQLite check semantics](https://sqlite.org/pragma.html#pragma_quick_check).

The default budget stops when its five-second deadline is observed or the callback allowance runs out. Callbacks are requested approximately every 1,000 VM instructions: up to 10,000 may continue, and the next callback interrupts if the deadline has not already done so. The stopping callback is counted too; it is not another successful work allowance. Main-file plus existing WAL/SHM/journal allocation must be at most 512 MiB at the initial metadata check. Backup inspection shares one five-second/callback budget across at most 64 copies; directory/artifact limits remain 1,024/256. Larger valid databases/copies can be inconclusive even under a deliberately larger storage quota and require manual review. Budgets are cooperative, not hard I/O deadlines, disk reservations or measured peak-memory guarantees. Progress hooks are removed and read transactions ended on failed/cancelled checks. [SQLite progress callback](https://sqlite.org/c3ref/progress_handler.html).

Live checks use ordinary read-only WAL access and can run while the application writer lock is held. SQLite may use/create auxiliary WAL coordination files when permitted; logical data and journal mode are not changed. These explicit checks consume CPU/I/O and can temporarily retain a read snapshot. They are not automatic background work. Standalone backups instead use escaped immutable read-only URIs after rejecting sidecars. Immutable mode assumes a closed, stable copy; detected size/modification changes are inconclusive. Explicit UNC/network spellings, non-Unicode and relative paths are unsupported for validation; filesystem aliasing/blocked I/O and same-user replacement are not a security boundary. [SQLite immutable URI contract](https://sqlite.org/uri.html), [read-only WAL access](https://sqlite.org/wal.html#read_only_databases).

## Check one stored session

`storage check-session SESSION_ID` opens the local database read-only and checks one selected session using the strict replay loader. It reads a consistent snapshot, bounds its in-memory recording to 64 MiB and checks the original stored fields. It prints the observed state, target and record counts, and independently reconciled end coverage when the source has a terminal record. Sessions without one show `end_coverage: null`. Input identities and free text stay out of the report.

A successful report has `status: passed` and exits zero. Failures print a fixed `status` and `reason` and exit nonzero. The statuses are `missing` for an absent session, `invalid` for rejected records, `inconclusive` when the serialized snapshot exceeds the replay byte limit, and `unavailable` when the database cannot open, a read fails or retention cleanup is underway. A database open failure includes the structured `database_check` result. A failed replay invariant can include a fixed `detail` without input values. Failed reports omit coverage and counts.

This in-memory check establishes format and record consistency for the selected snapshot. The database-level check reports schema and SQLite readability. [Recording validation and limits](RECORDING_REPLAY.md#accepted-format-and-limits).

An unexpected stored session state appears as `unknown` in history. Inspection and export require a recognized recording state. A session undergoing retention cleanup reports that status in history and cannot be inspected or exported.

Inspection passes the original event JSON to the strict loader. A duplicated field in a typed event can fail the check even when the last copy of that field is valid. A verified sensitive export applies the same check before publication.

A synthetic two-connection test commits the final observation and terminal coverage after export reads the session header. The running snapshot contains only the earlier observation, and a later session check sees the completed state and reconciles both observations. The checkpoint can defer while the snapshot is active.

## View recorded clock anchors

`storage clock-anchors SESSION_ID` reads a session's anchors for manual correlation with local logs. The `clock_anchors` array lists the clock segment and the elapsed timestamp, UTC epoch timestamp and collection uncertainty in nanoseconds. An empty array means no anchor was recorded. Malformed or mismatched anchor rows fail the command with a fixed error. Entries use the 64 KiB event ceiling and the 65,536-row replay event limit. The report contains precise UTC timestamps and omits free text.

Each row describes a sample the collector recorded. Correlation across clock segments and UTC estimates between anchors require additional evidence. See [clock mapping](TELEMETRY_SPEC.md#clock-mapping).

## Backups and pruning

`storage backups list` inspects sibling copies independently of the main database, including when the main file is damaged or absent. Missing parent directories yield an empty inventory without creation; denied or failed directory reads remain errors. Each entry now contains a structured `inspection` result. The old ambiguous `invalid` label is replaced by `corrupt`, `inconsistent`, `unsupported` or `unavailable`; `not_checked` carries its specific limit/budget reason. Incomplete/unrecognized artifacts remain retained and counted.

Pruning still requires explicit policy/apply and the application writer lock. Its main-database preflight uses the same check, and only `passed` permits considering deletions. Every failed, unavailable or inconclusive main result preserves all copies. Only passed managed/explicitly included legacy copies are eligible; protected recent/last copies and all prior age/deletion/change checks remain. A readable backup is not proof of complete restoration. See [storage lifecycle](STORAGE.md).

## Evidence

[Standalone snapshot restoration rehearsals](RECOVERY_CORPUS.md#standalone-snapshot-restoration-rehearsals) provide separate evidence for two synthetic migration and compaction snapshots. These tests reopen independent copies and compare data, policy and exports after restoration.

Two added synthetic inventory tests inject a calibrated shared callback budget across three closed copies. One copy passes, the next reports `budget_exhausted` plus `SQLITE_INTERRUPT`, and the remaining copy is deferred with no SQLite code and no further callbacks. All bytes are preserved; a fresh normal inventory passes independently. A zero-callback allowance also keeps incomplete/unrecognized artifacts' own reasons and byte accounting explicit. The test-only budget uses one-instruction callbacks and a separate watchdog; production's five-second/10,000-callback settings and caps are unchanged. Callback work is calibrated per fixture because SQLite's instruction interval is approximate and callbacks can occur during prepare as well as execution. This is inventory evidence, not an OS denial or physical storage/fault test. [SQLite progress contract](https://sqlite.org/c3ref/progress_handler.html).

The [bounded synthetic resource series](RESOURCE_MEASUREMENTS.md) additionally measures read checks and two-copy inventories up to 131,072 observations/56,090,624-byte standalone databases. These all passed on the tested Windows development machine; wider sizes, active-WAL effects and maximum-copy/budget behavior remain open.

Ten added Windows unit tests cover missing/unsupported inputs, unchanged main bytes and v1 schema, SQLite corruption versus foreign-key/policy inconsistency, budget/size limits, progress-hook cleanup, numeric error classification/privacy, reader contention/recovery, missing/damaged-main inventories and unsupported signed markers/incomplete copies. Denial/error codes are injected synthetic cases, not an OS ACL/elevation matrix. Portable CI additionally checks symlink rejection. The actual CLI test verifies JSON/exit status, no missing-runtime creation, read checks while the writer lock is held, privacy and surviving backup inspection after main-file damage/removal. All fixtures are temporary and synthetic; no real user database or backup is changed.
