# Synthetic recovery and recording corpus v1

## Standalone snapshot restoration rehearsals

Two portable tests copy a published safety snapshot into a newly allocated temporary directory as its sole database file. The migration case pins a read transaction before writing five timestamped observations and a session-end event. The legacy main file retains its previous bytes and a separate reader cannot see the new session until its snapshot ends. The migrated source emits a version 1 backup that contains the committed WAL data. The legacy rebuild case copies the pre-compaction version 2 snapshot, checks its custom retention and quota policy, and verifies that the restored history excludes a session added after backup creation. [SQLite backup API](https://sqlite.org/backup.html), [SQLite WAL](https://sqlite.org/wal.html).

Each restored database passes the product storage check, full SQLite integrity and foreign-key checks. The tests compare the restored redacted JSON byte for byte with the source export recorded before backup. They load that export through the strict recording parser and verify all five RTTs and completed coverage. Unredacted fields remain present in the database and absent from the redacted export. The restored version 1 database can migrate through a normal writer open. Both copies accept an independent session that persists through reopening, while the original database and published snapshot retain their bytes. This evidence covers these small synthetic snapshots. Recovery from physical damage and replacement of an existing runtime remain separate validation tasks. [SQLite integrity checks](https://sqlite.org/pragma.html#pragma_integrity_check).

## Offline runtime cutover and rollback rehearsal

The CLI integration test uses a closed synthetic database as the snapshot input. The standalone snapshot tests above exercise actual backup creation. An owned child commits a newer session to the synthetic runtime and exits without closing the database connection. The test confirms that the main file still has its pre-write bytes and that the WAL contains the newer session. The CLI rejects a malformed staged candidate while the original database and WAL retain their bytes. It then validates an intact staged copy. Checking the staged WAL-mode database may leave an empty coordination WAL. [SQLite WAL file lifecycle](https://sqlite.org/wal.html#the_wal_file).

With test readers closed and the application writer lock held at its original path, the test moves the whole data directory aside, including its WAL. The CLI reports a missing database during the gap and leaves the path absent. After the staged directory moves into place, CLI history and policy match the older snapshot. Its redacted export matches the baseline byte for byte and replays to the expected 30 ms mean. The retained original database and WAL keep their bytes. Rollback parks the restored directory and moves the original directory back. The CLI again sees the newer WAL session and the original retention policy.

The rehearsal uses same-volume directory renames while the synthetic runtime is offline. The writer lock excludes participating application writers. Readers and other SQLite clients must be closed separately. Multiple renames leave an interval in which the runtime has no database. Interruption during the move, recovery on a real installation and physical storage faults remain open.

## Prior recovery and fuzz evidence

Added 2026-12-10: the [bounded recording ASan/coverage smoke](FUZZING.md) passes 20,000 total engine executions. It sends no probes and uses no database or real recording. This is separate from the original deterministic corpus below and provides no power-loss/restoration evidence.

Prepared 2026-12-09: [coverage-guided fuzzing target/tooling review](FUZZING.md) adds stable oracle checks and external file-only preparation. No engine run, broad fuzzing, native fault or recovery gate is closed by that preparation.

Added 2026-12-06: a separate [dense path/event shape v1](RESOURCE_MEASUREMENTS.md#v2-maximum-groupevent-shape) exercises 4,096 groups, 65,536 events, filtering/jitter gaps, order invariance and one-over-limit failures. It does not alter the six seeds/3,072 mutation attempts in the original mutation smoke corpus below. Internal version remains 0.1.5; no dependency or accepted-format change.

Added 2026-12-05 within Phase 1. This milestone adds regression evidence to internal 0.1.4 without changing the shipping parser/storage behavior, schemas or dependencies. All fixtures are generated synthetic data. Runtime databases and temporary files stay in dedicated OS-temporary directories outside the source workspace; none are committed.

## Storage termination boundaries

The ordinary storage suite launches its own current test binary at six boundaries. An internal ignored fixture entry is selected explicitly by each parent. Parents retain the returned child handle, wait for a bounded file handshake, terminate only that child, wait for exit, and then reopen the synthetic database. Test-only SQLite update hooks pause actual `Store` operations inside transactions; callbacks perform no queries or modifications on the originating SQLite connection. Hook invocation does not prove the corresponding row has already changed, so the tests assert the transaction outcome rather than a physical write position. [SQLite update-hook contract](https://sqlite.org/c3ref/update_hook.html).

| Boundary | Reopen assertions |
| --- | --- |
| Four-row batch committed, connection remains open with WAL | Four rows survive; read-only access keeps the recorded Running state; explicit recovery marks it Interrupted exactly once |
| 128th observation-insert callback in the next 256-row batch | Only the previous four committed rows survive; the unfinished batch is absent |
| Session-state update callback during finalization | Four earlier observations survive, the final two rows and end coverage are absent, and explicit recovery marks the session interrupted |
| Finalization returned with the writer still open | All six rows and the coverage window survive together, and recovery leaves the session completed |
| 128th deletion callback in a second retention step | The first committed 256-row cleanup survives; the current step rolls back, leaving 344 rows in a protected purging session; bounded maintenance resumes and preserves a recent session |
| Policy-row insertion callback during v1→v2 migration | Old schema/data remain readable, the partial policy table is absent and the already published consistent safety copy opens independently; a later migration succeeds |

Reopened fixtures also pass SQLite integrity and foreign-key checks. Five separate closed-file cases cover non-SQLite bytes, an empty file, a truncated header, a damaged signature and a newer schema. The newer-schema case changes the documented big-endian user-version header field in a closed synthetic copy. Each case first establishes that the two valid legacy copies would otherwise permit one prune deletion. After damage, read-only opening/pruning refuses and the main bytes and both recovery copies remain unchanged. These are chosen corruption cases, not a general salvage/restore implementation. [SQLite database header](https://sqlite.org/fileformat.html#the_database_header).

Both finalization cases also produce a redacted export that passes strict replay after reopening and recovery.

A synthetic volume reading below the collection reserve refuses the final batch and coverage. The existing interruption fallback can still mark the session interrupted, and its redacted export replays with the previously committed observations and unknown terminal coverage. A separate in-memory SQLite page cap returns `SQLITE_FULL` during finalization without publishing any part of that transaction. These tests use no physical disk-space exhaustion.

The handshake budget is 20 seconds, with a test-child orphan watchdog at 30 seconds. Cleanup first drains the owned child; directory removal verifies the canonical target is under the canonical OS temporary root with the fixture prefix. The helper environment variables are used only in a test binary. No product diagnostic process, real session, user backup, network target or OS configuration participates.

An additional hosted Windows rerun exposed timestamp-only fixture-name collisions between parallel replay tests. Shared test-only allocation now combines a process counter with the PID/time label, exclusively creates each directory and retries at most 32 existing-path collisions. It never adopts or removes a colliding directory. The regression injects identical clock values, exercises eight concurrent callers, preserves an existing sentinel, tests bounded exhaustion and rejects path-like prefixes. Storage, export, replay, storage-CLI and native-CLI fixtures reuse this allocator. No host clock or environment is changed to reproduce the collision.

Process termination leaves the operating system and storage stack running. It does not establish power-loss durability, torn-sector recovery, flush correctness or hardware/filesystem behavior. WAL state belongs with its database; these tests inspect/reopen the complete fixture rather than copy an open main file alone. Hardware failure and broader storage-fault testing remain separate gates. [SQLite WAL](https://sqlite.org/wal.html), [atomic commit assumptions](https://sqlite.org/atomiccommit.html).

## Recording mutation smoke corpus

The offline parser/replay suite builds six seeds: complete redacted, sensitive, unknown coverage, explicit gaps, early user stop, and multiple targets/path epochs with explicit unavailable outcomes. Together they exercise all supported event kinds. Corpus revision v1 uses an explicit fixed xorshift state and 512 mutation attempts per seed, 3,072 executions total; repeated inputs can occur. Each generated input is below 16 KiB and is discarded after analysis.

Eight mutation families alter bytes/UTF-8, delete fragments, insert hostile tokens, truncate, duplicate fragments, overflow a number, add valid surrounding whitespace, or append a second JSON value. Accepted inputs must replay deterministically, preserve observation totals, keep filtered counts bounded, produce finite nonnegative metrics and keep absent reply metrics absent. Reports omit the synthetic private canary and reserved endpoint identities. Errors are bounded and omit the canary. Failures identify corpus revision, seed and case index without printing the input.

Additional exact-oracle cases reject 23 known-invalid contracts, including duplicate nullable fields, unknown nested fields, inconsistent submission/coverage, extreme integers, invalid Unicode and trailing data. Six seed recordings also survive seven fragmented-reader strides with an interrupted read (42 combinations), and reversing observation arrival order preserves every summary (six comparisons). Existing tests separately cover the production byte/record/depth/group caps and actual export/CLI privacy behavior.

This is a deterministic mutation smoke suite, not coverage-guided fuzzing, proof of parser completeness, a measured memory/latency benchmark or a diagnostic accuracy evaluation. It does not establish recording authenticity. No fuzzing toolchain or new dependency was installed. Wider mutation dictionaries, coverage measurement/minimization, larger valid recordings and long-running campaigns remain open. [SQLite's distinction between regression, malformed-input and fuzz testing](https://sqlite.org/testing.html).

## Reproduce

The normal locked workspace tests run both corpora on Windows and portable CI. Focused commands with the isolated toolchain:

```powershell
.\tools\dev.ps1 -CargoArgs @('test','-p','diagnostic-storage','--locked','recovery_tests')
.\tools\dev.ps1 -CargoArgs @('test','-p','network-diagnostic','--test','recording_corpus','--locked')
```

The ignored child fixture is driven by its parent tests; do not invoke it directly. The existing opt-in native loopback command remains separate and does not select this fixture:

```powershell
.\tools\dev.ps1 -CargoArgs @('test','--workspace','--locked','native_loopback','--','--ignored')
```
