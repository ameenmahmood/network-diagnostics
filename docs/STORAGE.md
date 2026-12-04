# Proposed local storage and retention

Status: accepted design, partially implemented. Schema v2 adds persisted retention/quota, consistent migration backups and bounded idle reclamation to the initial session writer/export implementation. Read-only bounded JSON loading into offline summary replay is implemented in 0.1.2; [recording replay](RECORDING_REPLAY.md) does not persist imported sessions or change this schema. Free-space forecasting, recorder/pinning and persistent library import remain unimplemented; DuckDB remains deferred. See DEVELOPMENT.md and PHASE_1_VALIDATION.md. The implemented subset below takes precedence over the longer-term proposals that follow.

## Implemented Phase 1 policy

Internal version 0.1.1 keeps telemetry/export schema v1 separate from database schema v2. Defaults are seven days and 512 MiB; validated ranges are 1–365 days and 16–8192 MiB. `storage configure` saves settings without deleting sessions. The next monitoring startup performs one maintenance step before creating a session; `storage maintain --steps 16` explicitly performs up to 16 idle steps (allowed 1–128). A process-wide exclusive OS file lock serializes monitoring, configuration, migration and maintenance; queries do not recover or migrate databases. [Rust file locking](https://doc.rust-lang.org/std/fs/struct.File.html#method.try_lock).

Each step removes at most 256 observation/event rows from one expired completed/interrupted session, then its header when empty. A committed `purging` state allows restart recovery and prevents exporting partially deleted sessions as intact. Once purging starts it finishes even if retention is subsequently increased. Sessions expire by creation UTC; clock changes can affect expiration. Running sessions are protected. Summaries and exports use read snapshots; pinned readers explicitly defer checkpoint truncation rather than producing a false cleanup success.

New databases enable incremental auto-vacuum before WAL/table initialization. A maintenance step requests at most 64 reclaimed pages and a nonblocking truncate checkpoint. Older databases need an explicit idle `storage maintain --compact` rebuild to enable incremental metadata. Rebuild first creates a consistent backup, checks quota for backup plus conservative temporary working space, and uses a ten-second SQLite VM progress budget; backup copies step 128 pages with a five-second elapsed budget. These cooperative budgets cannot interrupt an OS-blocked I/O call. Failure preserves committed rows and retains any completed safety backup. [SQLite auto-vacuum/incremental reclaim and checkpoints](https://sqlite.org/pragma.html), [VACUUM working space](https://sqlite.org/lang_vacuum.html), [rusqlite progress handler](https://docs.rs/rusqlite/0.43.0/rusqlite/struct.Connection.html#method.progress_handler).

Before a v1→v2 migration, SQLite's backup API creates a consistent sibling `sessions.sqlite.pre-v2-*.sqlite`, atomically published without overwrite; a raw copy of the open main file is insufficient. Schema changes commit in one transaction. Insufficient backup budget aborts without schema migration; read-only history/export remains available. An intentional `storage configure --max-storage-mib N` supplies a larger migration budget and then saves that policy. [SQLite backup API](https://sqlite.org/backup.html).

Quota accounting includes DB/WAL/SHM and completed `sessions.sqlite.pre-*.sqlite` backups, with a 2 MiB collection reserve and a database page ceiling. Lowering quota never evicts live evidence. An over-budget store refuses further collection. This is conservative application accounting, not a hard filesystem cap: WAL/readers and a batch can temporarily consume more space. Backups are retained and counted, never automatically deleted; they can retain expired observations and prevent quota recovery. Users must deliberately manage their own backup/export copies. Row deletion/reclamation does not promise secure erasure. No free-volume forecasting or complete backup lifecycle is implemented yet.

Synthetic temporary-database tests cover settings, read-only legacy access, successful/failed backed-up migration, budget refusal, bounded restartable retention, preservation of recent/running sessions, actual page reclamation, pinned-reader checkpoint deferral and cancelled/successful legacy rebuild. They do not establish performance or power-loss guarantees on arbitrary disks.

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
