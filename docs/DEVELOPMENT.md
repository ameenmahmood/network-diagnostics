# Phase 1 development and CLI usage

The authorized [isolated fuzzing smoke](FUZZING.md) completed on 2026-12-10: 20,000 total engine executions with ASan/coverage and no observed findings. Optional fuzz tools/caches/builds stay beneath the external development fuzz directory. `python -B -m unittest discover -s tools/tests -p 'test_*.py'` runs the ordinary helper contracts. The separate fuzz smoke command is explicit and bounded. Product Rust remains 1.100.1.

The [fuzzing preparation guide](FUZZING.md) documents stable oracle tests and `python -B tools/prepare_fuzz.py`, which only writes a fresh external candidate workspace. It installs/runs no engine; the separately authorized setup and smoke results are recorded in that guide.

Architecture/Phase 1 approved 2026-12-02. This is an internal Windows network-measurement prototype, not the finished diagnostic product or a public software release.

## Implemented

Rust 1.100.1 workspace: portable typed model, bounded scheduler/rate budget, clock segmentation, RTT/timeout/jitter statistics and baseline-relative spike flags; Windows adapter/address/gateway discovery, destination-specific routing on bounded workers, route-change notifications, event-based IPv4 and synchronous IPv6 ICMP on independent bounded workers; single-writer SQLite batches, transactional initialization, interrupted-session recovery, bounded session duration/storage and default redacted JSON/CSV export.

CLI commands: `discover`, `monitor`, `history`, `summary`, `export`, `replay`, `storage status`, `storage check`, `storage configure`, `storage maintain`, `storage backups list/prune`. No collection begins until `monitor` is explicitly invoked. No hostname resolution, payload capture, game integration, admin service, cloud, AI, OS changes or automated repairs. The summary explicitly reports root cause inconclusive because synchronized system/game evidence is not implemented.

## Isolated Windows toolchain

The approved setup installed the official SHA256-verified rustup installer into `%LOCALAPPDATA%\NetworkDiagnosticDev`. Process-local `RUSTUP_HOME`, `CARGO_HOME`, and `CARGO_TARGET_DIR` keep compiler/cache/build output outside OneDrive. No global PATH, security setting or OS configuration was changed. Existing MSVC build tools linked actual test and release executables successfully.

`tools/dev.ps1` configures those process-local directories and invokes Cargo. It expects this isolated setup; it does not install tools automatically. System/tool installations still require approval. On another machine, use an approved equivalent setup and an external target directory. No macOS support work is included.

```powershell
.\tools\dev.ps1 build --release --locked
.\tools\dev.ps1 test --workspace --locked
.\tools\dev.ps1 -CargoArgs @('fmt','--all','--','--check')
.\tools\dev.ps1 -CargoArgs @('clippy','--workspace','--all-targets','--locked','--','-D','warnings')
.\tools\dev.ps1 -CargoArgs @('test','--workspace','--locked','native_loopback','--','--ignored')
python -B tools/check_docs.py
```

PowerShell may consume a standalone `--` passed to a script. Use the explicit `-CargoArgs` array when Cargo needs that separator. Native loopback tests are ignored in the ordinary suite and must be invoked explicitly; they send only local-host probes. CI runs them separately on Windows. Linux CI tests portable code but does not implement or validate live Linux monitoring.

The ordinary suite now includes synthetic storage recovery children and recording mutation corpus v1 on both platforms. Parent tests invoke the internal ignored child fixture themselves, terminate only their own child and use dedicated temporary databases. Do not invoke the ignored fixture directly. The standard native-loopback filter excludes it. See [boundaries, reproducibility and limits](RECOVERY_CORPUS.md). This adds tests to internal 0.1.4 without changing shipping behavior or dependencies.

## Run

```powershell
$nd = Join-Path $env:LOCALAPPDATA 'NetworkDiagnosticDev\target\release\network-diagnostic.exe'
& $nd --help
& $nd discover
& $nd discover --for-target 127.0.0.1
& $nd monitor --target 127.0.0.1 --target ::1 --duration 10
& $nd history
# Use an actual returned session ID in the following commands:
& $nd summary SESSION_ID
& $nd export SESSION_ID --output "$env:TEMP\diagnostic-session.json" --format json
& $nd export SESSION_ID --output "$env:TEMP\verified-session.json" --verify-replay
& $nd replay --input "$env:TEMP\diagnostic-session.json"
```

Discovery output contains sensitive local configuration; do not commit it. External monitoring requires deliberately selected literal IPs. `--gateway` adds each selected external target's route next hop, without substituting a different router if the tunnel/path lacks one. Duplicate next hops are coalesced and all targets count toward the four-target cap. No gateway is hardcoded.

Unscoped IPv6 link-local gateways are skipped with an explanation; the external target remains selected. Route lookups share the worker ceiling and cannot block other destinations' scheduling. Pending-lookup due slots become compressed `route_lookup_pending` gaps with explicit missing coverage. See [route and shutdown behavior](ROUTE_SHUTDOWN.md).

Default interval 1,000 ms, timeout 2,000 ms; interval allowed 1,000–60,000 ms, timeout 100–2,000 ms, duration 1–86,400 seconds. At most two outstanding probes/target, eight globally, token bucket four starts/sec with burst four. Missed due slots become explicit `skipped_range` records, never catch-up traffic. Ctrl-C stops new launches and drains native requests before closing buffers/handles; cancellation is cooperative rather than freeing pending API buffers. Queued workers recheck the duration deadline before submitting a probe. Terminal collector gaps become skipped ranges and explicit session-end metadata; sessions with missing due slots are marked interrupted. Legacy sessions lacking end metadata display coverage unknown.

Internal 0.1.3 extends the ceiling to route-plus-probe work, closes an invocation gate on stop/errors and drains workers even after queue failures. IPv6's synchronous worker call honors the API's documented timeout; asynchronous IPv6 does not. Already submitted requests retain measured outcomes. A panicked worker leaves final coverage unknown. OS-blocked native calls can still delay cleanup; this is not a hard wall-clock shutdown guarantee.

## Storage, export and privacy

`summary` displays the stored scheduler window alongside the planned duration, stop reason and final elapsed collection time. An early stop can report zero missing slots within a partial window. A full planned window can still report missing slots. Expected slots are counted per target, and missing slots cover all targets. Missing, oversized, duplicated or inconsistent final records produce unknown coverage. For each target, the summary shows the number of timed echo API invocations and their nearest-rank p95 lateness relative to the scheduled due time. That count includes timed submissions the API rejected. The p95 is unavailable when a target has no valid timing. Probe RTT appears separately, and ICMP timeouts alone leave the cause and application packet loss inconclusive. For a cross-check against recorded observations and skipped ranges, export the session and use `replay`.

Within each summary group, the longest timeout streak counts consecutive scheduled slots with recorded ICMP timeouts and shows the first and last due times. When longest streaks tie, the summary shows the earliest one. Missing slots and other outcomes break the streak. The quality-filtered calculation also breaks at impaired samples. A group without eligible replies or timeouts shows the metric as unavailable.

The local summary and replay use the same spike analysis. Each group shows eligible reply, provisional crossing, established-baseline crossing and crossing cluster counts. If a crossing occurred, the summary shows the peak RTT, its applied threshold, and elapsed completion time. The summary also shows the bounds of the largest cluster when it contains multiple crossings. A group without eligible replies shows unavailable spike evidence. [Spike analysis fields](RECORDING_REPLAY.md#replay-latency-spike-evidence).

The baseline evaluation count gives the number of replies tested against an established threshold, including those without a crossing.

Target timing includes a count of echo API invocations at least 100 ms after their due times and the subset without a recorded impairment flag. The count is shown when the target has usable invocation timing.

Runtime DB: `%LOCALAPPDATA%\NetworkDiagnostic\data\sessions.sqlite`. An exclusive OS file lock prevents concurrent monitor/configuration/maintenance writers from recovering each other's sessions. Local access uses inherited user-local filesystem permissions, not app-provided encryption. Abandoned Running sessions become Interrupted on the next monitor or maintenance/configuration start under that lock. History/summary/export/status open read-only and do not migrate/recover; summaries/exports use consistent read snapshots.

Defaults: seven-day retention and 512 MiB storage budget. Configure 1–365 days and 16–8192 MiB; settings persist and apply at idle maintenance/startup. One startup step removes at most 256 expired observation/event rows and requests at most 64 reclaimed pages. `purging` sessions resume after restart and cannot be exported as intact. Use additional bounded idle steps when needed:

```powershell
& $nd storage status
& $nd storage check
& $nd storage configure --retention-days 7 --max-storage-mib 512
& $nd storage maintain --steps 16
# Optional idle rebuild for legacy databases lacking incremental reclamation:
& $nd storage maintain --steps 16 --compact
# Inspect, then preview removal of old excess safety copies (no deletion):
& $nd storage backups list
& $nd storage backups prune --keep-latest 2 --older-than-days 30 --max-delete 16
# Deliberate removal using the same policy recomputed at execution:
& $nd storage backups prune --keep-latest 2 --older-than-days 30 --max-delete 16 --apply
```

Database schema v2 migration and optional legacy rebuild require consistent safety backups plus working space within budget. Backups, partial copies and sidecars count alongside DB/WAL/SHM; reducing the budget does not delete evidence automatically. Windows collection requires 256 MiB caller-available space plus a 2 MiB reserve; unavailable readings refuse guarded work. Bounded idle reclamation requires only 2 MiB. Linux native space collection is explicitly unsupported, so guarded migration/reclamation refuses there; offline reads/replay/backup commands remain portable. Small recovery/settings writes remain available. Read-only status exposes the free-space reading and guard configuration, allocation, expiration and quota state. These snapshots cannot reserve space or prevent all disk-full races.

Backup pruning is always explicit and idle, preserves recent healthy copies, and leaves unknown/incomplete/corrupt/unchecked files alone. Existing unmarked backups require `--include-legacy` after review. Backups may retain expired data and prevent quota recovery. Pruning refuses an unreadable current DB and reports partial unlink failures. SQLite backup/check/rebuild budgets are cooperative, not hard wall-clock I/O deadlines. See [storage policy and limits](STORAGE.md) before managing backups. Pinning, full flight-recorder policy and broad recovery validation remain open; these safeguards do not complete the storage acceptance gate.

JSON export uses a consistent SQLite read snapshot and defaults to omitting raw target addresses, route/device/interface details and free-text observation reasons; it preserves session-local target IDs, path epochs, timing/quality, outcomes and native error codes. CSV exports generated IDs and typed values only, with empty missing values; it does not export arbitrary text cells. `--include-sensitive` applies only to JSON and explicitly includes local endpoint/route identities. Exports are fully written and synced to a temporary sibling before an atomic no-overwrite hard link publishes the destination. Failed writes remove the temporary file and never expose a partial destination. Filesystems without hard-link support explicitly reject this operation; automatic fallback is not implemented.

Default JSON replaces the stored session ID with a file-local label and uses fixed values for unrecognized platform or version text. Clock anchors and timing remain present as evidence. Review the export before sharing.

Use `--verify-replay` to validate a JSON file with the bounded replay loader before publishing it. The write stops at the replay byte limit, and the destination remains absent if the loader rejects the snapshot. The check establishes replay compatibility and internal consistency. See [replay limits](RECORDING_REPLAY.md#accepted-format-and-limits).

`replay --input PATH` validates a bounded v1 JSON export and prints deterministic per-path raw/filtered statistics with replay provenance and independently checked end coverage. Legacy coverage stays unknown. This in-memory import does not add records to live history, modify input/runtime data or send probes. Redacted targets remain unknown. The report omits sensitive metadata/free text; parser errors do not echo imported values. Limits include 64 MiB, 345,600 observations, 65,536 events, 64 KiB/event, 32 nesting levels and 4,096 path groups. See the [recording format, limits and compatibility](RECORDING_REPLAY.md). Persistent library import, archives/checksummed manifests and anomaly/rule replay remain deferred. Default JSON export additionally removes capability reasons and substitutes generic markers for unknown event payloads.

Internal 0.1.5 adds [structured read-only checks](STORAGE_CHECKS.md). `storage check` prints JSON and exits nonzero unless basic readability is established; it does not create a missing runtime, recover or migrate. Backup entries expose typed inspection reasons, and listing is independent of main-file health. Pruning refuses any unsuccessful main preflight. Five-second/callback and 512 MiB inspection limits can leave valid larger data inconclusive; ordinary read-only WAL coordination can create auxiliary files.

The Windows localhost lifecycle check compares `storage check-session` with replay of a verified redacted export from the same recording. It checks both record counts and terminal scheduler coverage, refusal to replace the existing export, and identical main database bytes before and after the read-only commands.

## Measurement limitations and remaining work

The explicit [synthetic resource harness](RESOURCE_MEASUREMENTS.md) uses the existing release CLI plus a capped Store/export fixture example and Windows query-only child counters. Generated data/reports stay outside OneDrive/Git. Its small contract tests run in CI; the full size series is opt-in and does not establish monitoring/game/soak overhead.

RTT is Windows API RTT with millisecond resolution, not input/game latency. Headline timeout rate uses reply+timeout only and is not asserted game or physical packet loss. Summaries group by target/clock segment/route epoch; jitter pairs never cross gaps. Due time, actual echo-API invocation time, completion and native RTT are distinct in the current implementation. Earlier validation snapshots timestamped worker entry just before native preparation; the run record identifies its exact binary and this refinement.

Wire transmission and late network reply arrival remain unobserved. Native source binding does not prove VPN/compartment path selection; scoped link-local IPv6 CLI inputs are explicitly rejected until scope-aware input is implemented. Clock gaps are identified as possible resume/scheduling gaps rather than falsely confirmed sleep events. Event loss, suspend behavior, cancellation races and route/VPN behavior need broader controlled validation.

Spike flags are provisional heuristics, not causal findings. Full anomaly episode coalescing, recorder windows, direct fault-domain rules, CPU/memory/disk/process/events, frame/game telemetry and cross-domain diagnosis remain later work. Exact current gates and evidence are in [Phase 1 validation](PHASE_1_VALIDATION.md).

## Dependency checks

Exact direct versions and Cargo.lock are committed. Generate/check the path-free license inventory and CycloneDX source SBOM:

```powershell
.\tools\dev.ps1 metadata --format-version 1 --locked | python -B tools/dependency_inventory.py
.\tools\dev.ps1 metadata --format-version 1 --locked | python -B tools/dependency_inventory.py --check
```

The SBOM includes all Cargo-resolved packages, including target-specific/optional packages, and checksums; it is not a final shipped-binary inventory or license-notice bundle. The official RustSec auditor is installed only in the isolated development directory, with its release digest verified before use. CI downloads a checksum-pinned official auditor and checks the current advisory database. Audit success means no known matching advisories in that database, not proof of safety. [RustSec release](https://github.com/RustSec/rustsec/releases/tag/cargo-audit/v0.23.0).
