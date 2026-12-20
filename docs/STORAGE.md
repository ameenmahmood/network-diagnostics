# Proposed local storage and retention

Status: accepted design, partially implemented. Internal 0.1.5 adds [structured read-only checks and backup diagnostics](STORAGE_CHECKS.md); 0.1.4 adds Windows caller-available volume-space checks and explicit bounded backup inventory/pruning. Database schema remains v2; telemetry/export schema remains v1. Read-only [recording replay](RECORDING_REPLAY.md) does not persist imported sessions. Recorder/pinning, persistent library import and broad corruption/power-loss recovery validation remain open; DuckDB remains deferred. See DEVELOPMENT.md and PHASE_1_VALIDATION.md. The implemented subset below takes precedence over the longer-term proposals that follow.

## Implemented Phase 1 policy

The recorder commits the final observation batch, available session-end coverage and terminal state in one transaction. If finalization fails, earlier committed batches remain readable and the writer attempts to mark the session interrupted with unknown terminal coverage.

After a successful commit, the recorder reports its final checkpoint outcome separately. A checkpoint error produces a warning with a numeric SQLite code when available. The committed session retains its recorded state. A synthetic connection-level denial verifies this path and a separate reader reconciles the committed session. Reader contention can also defer a checkpoint while committed data remains accessible through WAL. [SQLite WAL and checkpoint behavior](https://sqlite.org/wal.html#ckpt).

Internal version 0.1.1 keeps telemetry/export schema v1 separate from database schema v2. Defaults are seven days and 512 MiB; validated ranges are 1–365 days and 16–8192 MiB. `storage configure` saves settings without deleting sessions. The next monitoring startup performs one maintenance step before creating a session; `storage maintain --steps 16` explicitly performs up to 16 idle steps (allowed 1–128). A process-wide exclusive OS file lock serializes monitoring, configuration, migration and maintenance; queries do not recover or migrate databases. [Rust file locking](https://doc.rust-lang.org/std/fs/struct.File.html#method.try_lock).

Each step removes at most 256 observation/event rows from one expired completed/interrupted session, then its header when empty. A committed `purging` state allows restart recovery and prevents exporting partially deleted sessions as intact. Once purging starts it finishes even if retention is subsequently increased. Sessions expire by creation UTC; clock changes can affect expiration. Running sessions are protected. Summaries and exports use read snapshots; pinned readers explicitly defer checkpoint truncation rather than producing a false cleanup success.

New databases enable incremental auto-vacuum before WAL/table initialization. A maintenance step requests at most 64 reclaimed pages and a nonblocking truncate checkpoint. Older databases need an explicit idle `storage maintain --compact` rebuild to enable incremental metadata. Rebuild first creates a consistent backup, checks quota for backup plus conservative temporary working space, and uses a ten-second SQLite VM progress budget; backup copies step 128 pages with a five-second elapsed budget. These cooperative budgets cannot interrupt an OS-blocked I/O call. Failure preserves committed rows and retains any completed safety backup. [SQLite auto-vacuum/incremental reclaim and checkpoints](https://sqlite.org/pragma.html), [VACUUM working space](https://sqlite.org/lang_vacuum.html), [rusqlite progress handler](https://docs.rs/rusqlite/0.43.0/rusqlite/struct.Connection.html#method.progress_handler).

Before a v1→v2 migration, SQLite's backup API creates a consistent sibling `sessions.sqlite.pre-v2-*.sqlite`, atomically published without overwrite; a raw copy of the open main file is insufficient. Schema changes commit in one transaction. Insufficient backup budget aborts without schema migration; read-only history/export remains available. An intentional `storage configure --max-storage-mib N` supplies a larger migration budget and then saves that policy. [SQLite backup API](https://sqlite.org/backup.html).

Quota accounting includes DB/WAL/SHM and ordinary `sessions.sqlite.pre-*` completed backups, temporary copies and associated SQLite sidecars, with a 2 MiB collection reserve and a database page ceiling. Unknown matching artifacts count too. Lowering quota never evicts live evidence. An over-budget store refuses further collection. This is conservative application accounting, not a hard filesystem cap: WAL/readers and a batch can temporarily consume more space. Backups can retain expired observations and prevent quota recovery; removal requires an explicit pruning command. Exports remain user-managed. Row deletion/reclamation does not promise secure erasure.

Synthetic temporary-database tests cover settings, read-only legacy access, successful/failed backed-up migration, budget refusal, bounded restartable retention, preservation of recent/running sessions, actual page reclamation, pinned-reader checkpoint deferral and cancelled/successful legacy rebuild. They do not establish performance or power-loss guarantees on arbitrary disks.

## Implemented free-volume guard

Windows product writers inject a portable `SpaceProbe` before migration. The Windows collector uses `GetDiskFreeSpaceExW` on the data directory (nearest existing ancestor only when absent), retaining the caller-available 64-bit value so user quotas are respected. Denied, unsupported and failed reads are typed unavailable states, never zero. Status reports whether a guard is configured. The unguarded library `Store::open` remains available for portable embedding/tests; production CLI writers always use `open_guarded`. Linux native free-space collection is unsupported: offline reads/replay and backup operations work, while guarded collection, migration backups and maintenance refuse unavailable readings. [Microsoft API contract](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getdiskfreespaceexw).

New sessions, observation batches and events require at least 256 MiB plus the 2 MiB working reserve. Safety backups first require the projected full copy plus operation working space and 256 MiB; each 128-page copy step and publication recheck the floor plus reserve. Legacy rebuild rechecks its conservative working forecast after the safety copy. Bounded idle expiry needs only 2 MiB, allowing cleanup below the collection floor. Small recovery, terminal-state and policy writes remain possible and still depend on SQLite rollback/error handling. No automatic retry loop or background repair is added.

These readings are operational snapshots, not persisted diagnostic telemetry, a disk reservation or a hard disk-full prevention guarantee. Other processes, allocation granularity, WAL growth and blocked I/O can invalidate forecasts. Collection still stops visibly on persistence failure; read-only history/export remain available when the database is readable. No host disk was filled for validation; injected space providers test zero/low/denied/recovered readings and a fall during backup. The native test only reads the temporary volume.

## Implemented explicit backup lifecycle

`storage backups list` reports bounded metadata and validation statuses. `storage backups prune` previews by default; `--apply` executes the policy against the current inventory under the same exclusive application writer lock. Neither command migrates the database or marks abandoned sessions. Listing now operates independently of main-file readability/existence. No automatic pruning runs at monitor startup. Library callers must hold that lock throughout prune inspection/removal, including previews; stored session state alone is insufficient.

Defaults retain the two newest eligible healthy copies and consider only copies older than 30 days, deleting at most 16. Allowed ranges: `--keep-latest` 1–16, `--older-than-days` 1–3650, `--max-delete` 1–16. Age/order comes from the backup filename UTC stamp; clock changes or edited names can affect eligibility. A future-dated copy is retained. Pruning never deliberately removes the final validated eligible copy. Each apply recomputes the preview; it is not a frozen approval token.

Only strict `sessions.sqlite.pre-v2-HEX.sqlite` or `pre-compact-HEX.sqlite` names are eligible. Newly generated standalone backups carry application ID `NDIA`; older unmarked copies require `--include-legacy` and the same structural checks. The live DB must pass the shared SQLite/schema/policy/foreign-key check before any deletion. Each eligible snapshot must pass that check, supported schema/table/column checks, and marker checks. Structured `inspection` results distinguish corruption, inconsistency, unsupported data, unavailable reads and incomplete/limited checks; see [result semantics](STORAGE_CHECKS.md). The old ambiguous `invalid` label is no longer emitted. These checks establish basic SQLite/schema readability, not authentic provenance, complete application-level validity or a proven restoration. Marker/names are not authentication. [SQLite integrity-check limits](https://sqlite.org/pragma.html#pragma_quick_check).

Validation uses percent-escaped read-only immutable SQLite URIs only for standalone copies with no WAL/SHM/journal sidecar. It disables trusted schema behavior and executes fixed SQL. Immutable access avoids creating sidecars but assumes the inspected copy is not being changed; network paths are unsupported. Symbolic links and nonregular entries are excluded. Unknown, incomplete, corrupt, unsupported and unchecked artifacts are retained; reports omit arbitrary filenames/text. Size/modification checks refuse changed candidates before unlink. The application lock protects cooperating app writers; malicious same-user filesystem replacement is outside this boundary. [SQLite URI and immutable contract](https://sqlite.org/uri.html).

Directory accounting refuses more than 1,024 entries or 256 matching regular artifacts. Each inventory validates at most 64 snapshots of at most 512 MiB each, newest first, with a shared five-second/10,000-progress-callback cooperative budget across integrity/schema queries; larger or remaining copies are explicitly unchecked and retained. Deliberately larger storage policies can therefore require manual review of large backups. The current-DB preflight has its own five-second/callback budget and 512 MiB initial allocation cap. These cannot interrupt OS-blocked I/O. Partial removal errors report per-entry retention and actual deleted bytes. Inventory in a prune report is the **pre-removal** snapshot; rerun `list`/`status` for remaining allocation. Excess/unknown artifacts and an unreadable/missing main database require deliberate manual recovery/review; this command does not force-delete them. No secure-erasure or tamper-proof deletion claim.

Synthetic tests cover preview/apply, explicit legacy inclusion, protected newest/only healthy copies, corrupt-current refusal, sidecars/unknown/temp accounting, age/deletion/directory/validation bounds, changed candidates, reserved URI characters and no snapshot writes. Portable CI also checks symlink exclusion. Actual CLI tests use isolated synthetic copies and verify writer-lock refusal; no real user backup was pruned.

Two [synthetic restoration rehearsals](RECOVERY_CORPUS.md#standalone-snapshot-restoration-rehearsals) exercise published migration and compaction snapshots as independent databases. The cases verify committed WAL data, custom policy, history, exports, integrity and writes after reopening. An inventory result of `passed` still describes the bounded structural inspection of that specific file.

The [offline runtime cutover and rollback rehearsal](RECOVERY_CORPUS.md#offline-runtime-cutover-and-rollback-rehearsal) exercises the CLI against an existing synthetic runtime. It preserves the entire original data directory with its committed WAL while validating a separately staged snapshot, then confirms that rollback recovers the newer session and original policy. The rehearsal runs with test readers closed and the application writer lock held. The directory moves leave a brief gap in which `storage check` reports `missing`.

The [recovery corpus v1](RECOVERY_CORPUS.md), added 2026-12-05, terminates dedicated synthetic children at four known Store transaction boundaries. Committed WAL rows survive, unfinished batch/retention/migration transactions roll back, prior purging resumes and the completed migration backup remains readable. Five malformed/versioned main-file cases refuse prune deletion and preserve exact main/backup bytes. These checks do not establish power-loss durability or general corruption repair.

## Paths and synchronization

Windows runtime default: `%LOCALAPPDATA%\NetworkDiagnostic\` with separate data/log/temp/export subdirectories. Resolve the OS location rather than assuming a username or drive. Future Linux: XDG state/data/cache directories. These paths are outside the source repository; reject or warn on a detected OneDrive/network-synchronized live DB path. Do not create these locations until implementation requires them and filesystem permissions permit it.

Build proposal after approval: `CARGO_TARGET_DIR` points to `%LOCALAPPDATA%\NetworkDiagnosticDev\target`; use a cache path outside OneDrive for frontend packages. The `.gitignore` protects Git but cannot stop OneDrive synchronization. Keep source where the owner selected it. No runtime data, caches, database, ETL or packet capture should be stored in this repository.

## Logical tables

| Table group | Key contents |
| --- | --- |
| schema_migrations, app_settings | Version/checksum, migration result, validated settings |
| sessions, clock_segments, utc_anchors | State, configuration, start/end, platform, clock mappings and gaps |
| capabilities, collector_health | Availability/reasons/versions, dropped samples, queue pressure |
| entities, network_snapshots, route_epochs, targets | Session-local identities and sensitive configuration, method/path context |
| observations, probe_observations | Immutable interval samples and explicit statuses, source IDs |
| metric_aggregates | Versioned bucketed statistics with counts and quality coverage |
| anomaly_events, retained_windows, manual_markers | Event boundaries, recorder coverage and user indications |
| analysis_runs, findings, evidence_links | Rule versions, hypothesis/confidence, supporting/counterevidence |
| interventions, comparisons | User-declared attempted fix, matched-session metadata and outcome |

Initial schema should implement only Phase 1 groups. Use schema migrations in transactions, foreign keys, indexes on `(session_id, segment_id, time)` and target/path/time as justified. Avoid a huge indexed JSON blob per high-frequency sample; use typed rows and narrow optional metadata. Final DDL follows workload measurement, not invented certainty.

## Write/read design

One writer consumes a bounded queue and commits every second or 256 rows, whichever comes first. Start with 4,096 queued observations; reserve health reporting so dropped observations remain visible. Batch work in a dedicated worker, never on the probe timer/UI. Track commit latency, drops and storage errors. On sustained pressure, reduce optional detail and eventually pause collection with a visible reason; never block all probes indefinitely or silently discard evidence.

Propose WAL, foreign keys ON, busy timeout five seconds, and `synchronous=FULL` initially. Measure fsync overhead before any durability tradeoff. WAL supports concurrent readers with one writer and requires same-host shared state. Bound read transactions and checkpoint regularly; long readers can prevent checkpoint progress. [SQLite WAL](https://sqlite.org/wal.html).

Track installed SQLite runtime version and review current advisories, including WAL-related fixes documented upstream, before choosing a bundled version. “Use SQLite” is not a version/security decision.

## Retention and disk limits

Proposed defaults: seven days raw retention, 30 days coarse aggregates, 512 MiB database budget, 64 MiB WAL soft cap, 10 MiB rotating logs. All are configurable and unvalidated. Initial footprint planning: four probes/sec plus ~20 system rows/sec at 150–300 bytes/row is roughly 311–622 MB/day before indexes, not a storage benchmark. Quota will usually dominate raw retention; display actual estimated coverage and make the tradeoff visible.

Run bounded cleanup before allocation pressure and between batches. Delete oldest unpinned sessions/rows according to policy, preserving evidence referenced by retained findings until those findings expire. Pinned incident windows still count against quota; if nothing is eligible, pause new persistence and disclose loss rather than exceeding bounds indefinitely. Bound in-memory recorder to 16 MiB initially; retained data may be truncated and must carry coverage flags.

Use short reader lifetimes/checkpoints and incremental reclaim where appropriate; no unbounded vacuum while gaming. Stop advanced recording if WAL growth cannot be controlled. Reserve free space (proposed max of 256 MiB or twice expected next batch/checkpoint need); handle disk full with rollback, health event and recoverable Interrupted state. These behaviors require integration/soak tests.

## Recovery and migrations

Crash restart marks previously Running sessions Interrupted, retains committed observations and reports the possible last-batch gap. Never copy an open WAL DB as if the main file alone were a complete export. Use a consistent SQLite backup or transactional export. Make a quota-aware backup before migration; fail safely on newer schemas or failed migration without destructive retry. Test rollback, old/new schema rejection and corrupted input.

## Privacy, export and deletion

Rely on user-local filesystem ACLs; SQLite is not encrypted by default. OS disk encryption may protect data at rest but must not be claimed as app-provided encryption. Redact endpoints, addresses, usernames/paths, host/device identifiers, SSID/BSSID and process names by default in shareable exports. Use a per-export mapping to preserve relationships without stable cross-export identifiers. Give a field preview and explicit local save/share choice.

JSON bundle: versioned manifest, provenance, units/clocks, quality, config, observations, derived summaries and findings; bounded entries/uncompressed size and checksums. CSV is a flattened export with status/units and no formula-executing cells; human report links evidence and limitations. Imported paths/archive entries cannot escape a staging directory; disable external references/SQL/script execution.

Deletion removes sessions and dependent data, recorder files and exports managed by the app. Reclaim WAL/backups under policy and disclose that filesystem/SSD/OneDrive backups cannot guarantee forensic erasure. Never promise secure deletion or encrypted storage without an implemented verified mechanism.
