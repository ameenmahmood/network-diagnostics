# Proposed local storage and retention

Status: accepted design, partially implemented. The initial SQLite session/observation/event schema, writer and exports exist; DuckDB remains deferred. Full migration backup, configurable retention/quota, free-space forecasting, compaction, recorder/pinning and import remain unimplemented. See DEVELOPMENT.md and PHASE_1_VALIDATION.md; do not interpret the proposals below as completed controls.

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
