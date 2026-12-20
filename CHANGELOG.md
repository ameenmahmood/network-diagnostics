# Changelog

## Unreleased — test clock discontinuity in the coordinator

- Validate preserved due times and RTT through a synthetic backward UTC jump in the actual collection loop.

## Unreleased — verify four-target worker capacity

- Exercise the eight-worker limit and per-target cap with synthetic held requests and recorded capacity skips.

## Unreleased — paired timeout timing quality

- Count late invocations and timeout windows without overlap for matched target slots.

## Unreleased — preserve recorder commit outcomes

- Report a final WAL checkpoint failure separately after the session transaction succeeds.

## Unreleased — local clock anchor inspection

- Add a read-only command for stored monotonic and UTC anchors to support manual log correlation.

## Unreleased — check replay input before opening

- Reject directories and other nonregular replay inputs before opening them for content.

## Unreleased — compact replay reports

- Add `replay --compact` to write the same report as a single JSON line.

## Unreleased — timeout run boundaries

- Count timeout runs and adjacent replies per target in local summaries and replay.

## Unreleased — cancel queued route lookups during stop

- Check for stop or deadline expiry before a queued route worker calls the native lookup API.

## Unreleased — verify a snapshot during recorder finalization

- Cover an export that reads while the recorder commits its final observation and coverage.

## Unreleased — measure bounded stored-session inspection

- Extend the offline release harness to check original stored-session counts and coverage at three fixture sizes.

## Unreleased — structured stored-session checks

- Include a machine-readable status in session inspection and report fixed failure reasons for unreadable, missing, inconsistent or oversized recordings.

## Unreleased — reject ambiguous stored coverage

- Refuse redacted export when a stored skipped range or terminal coverage record repeats a required field.

## Unreleased — preserve original events for strict validation

- Validate stored session events without first collapsing duplicate JSON fields.

## Unreleased — validate stored session states

- Restrict history to known state labels and refuse exports when a stored state cannot be interpreted.

## Unreleased — reasons for recorded skipped probes

- Report recorded launch-budget skips, worker-capacity skips and unknown reasons per target in local summaries and replay.

## Unreleased — native snapshot consistency

- Extend the Windows loopback test to reconcile stored session counts and coverage with a verified redacted export and replay.

## Unreleased — drain ready replies during shutdown

- Close echo admission at stop and save ready observations while admitted workers finish independently.

## Unreleased — deadline-driven monitor wakeups

- Wake for the next probe, clock sample or collection deadline while preserving missed-slot accounting.

## Unreleased — verify a recorded session

- Add a read-only session check that validates stored observations and scheduler coverage with the bounded replay loader.

## Unreleased — validate stored session headers

- Bound stored header text and reject headers whose session ID contradicts the selected session.

## Unreleased — validate stored observation rows

- Bound stored observation reads and require the payload to agree with its indexed target, time and sequence fields in summaries and exports.

## Unreleased — bound stored event reads during export

- Apply event kind and payload byte limits before retrieving stored event text for JSON export.

## Unreleased — reuse unimpaired RTT statistics

- Reuse the raw summary for groups with no impairment flags and sort RTT samples in place.

## Unreleased — enforce probe rate at echo admission

- Charge launch credit at the Windows echo submission barrier and record an explicit skipped observation when credit is exhausted.

## Unreleased — echo submission coverage

- Count accepted submissions, failed submissions and unattempted echo calls per target in replay and local summaries.

## Unreleased — exact probe launch budget

- Refill the global probe budget in integer nanoseconds and preserve its latest refill point on stale readings.

## Unreleased — borrow replay event payloads

- Read deferred event payloads from the existing bounded input buffer instead of copying each payload before strict decoding.

## Unreleased — verify JSON before publication

- Add `export --verify-replay` for bounded JSON compatibility and consistency checks before publishing the file.

## Unreleased — session header privacy in default exports

- Replace the stored session ID with a file-local label and mask unrecognized platform and collector-version text.

## Unreleased — typed coverage in default exports

- Export only the structured coverage and storage policy fields. Refuse publication when a stored gap or end window cannot be safely represented.

## Unreleased — event text in default exports

- Project clock, capability, route notification and anomaly events into fixed shareable fields and remove unexpected text.

## Unreleased — redacted route availability

- Preserve unknown route availability in redacted exports and omit unsafe route references.

## Unreleased — finalization under storage pressure

- Verify that a synthetic low-space refusal preserves committed rows and permits an interrupted marker, and that a SQLite page-cap failure cannot publish a partial final transaction.

## Unreleased — recording finalization recovery evidence

- Exercise process termination before and after the terminal transaction in the isolated synthetic storage suite and verify that both recovered recordings pass strict replay.

## Unreleased — atomic recording finalization

- Save the final observation batch, session-end coverage and terminal state together so a failed commit leaves the prior recording intact.

## Unreleased — measured late echo invocations

- Count echo API invocations at least 100 ms late and report how many lacked a recorded scheduling impairment flag.

## Unreleased — zero-reply echo classification

- Record local echo API failures with zero replies as submission failures while retaining the invocation timestamp and native code.

## Unreleased — replay scheduler gap evidence

- Report counts by recorded gap reason and the scheduled bounds of each target's longest explicit gap range.

## Unreleased — recorded route evidence

- Report each observed target and route epoch's recorded availability and relative time of its first route report, while omitting route identities.

## Unreleased — recorded clock anchor coverage

- Show anchor counts, relative time bounds and the maximum recorded uncertainty for each observed clock segment in replay.

## Unreleased — paired echo invocation timing

- Report p95 time separation between the recorded echo API invocations for each eligible target pair, with a separate value for joint timeouts.

## Unreleased — joint timeout streak timing

- Locate the longest run of consecutive jointly observed ICMP timeouts in each replay target pair.

## Unreleased — paired timeout slot exclusions

- Show why scheduled slots were excluded from pairwise timeout outcomes and count slots with neither observation when the end window is verified.

## Unreleased — paired ICMP timeout evidence

- Compare replies and timeouts across configured targets at matching scheduled slots in offline replay.

## Unreleased — established-baseline reply coverage

- Count how many replies actually used an established spike threshold in local summary and replay.

## Unreleased — spike threshold reuse

- Reuse the computed spike threshold while the baseline contains the same RTT values.

## Unreleased — offline spike crossing clusters

- Show nearby latency spike crossings as clusters in local summaries and replay. Report the total and the largest observed cluster without retaining every cluster.

## Unreleased — late probe completion handling

- Keep the live spike baseline on the current route and clock segment when an older probe finishes late. Older timeout and scheduling observations remain visible.

## Unreleased — local latency spike evidence

- Show provisional and baseline spike crossings in the local CLI summary, including the peak crossing and its threshold.

## Unreleased — replay latency spike evidence

- Recompute observed latency spike crossings in offline replay. Each route and clock group reports warm-up and baseline counts with a bounded peak example.

## Unreleased — bounded spike threshold calculation

- Compute the detector's exact median and median absolute deviation with one fixed-size scratch buffer.

## Unreleased — replay coverage reconciliation

- Reconcile each target's coverage directly from its sorted observations and gap ranges, avoiding a temporary list of observation references.

## Unreleased — timeout streak timeline

- Show where the longest observed ICMP timeout streak occurred on the session timeline, using the scheduled due times of its first and last slots.

## Unreleased — observed echo timeout streaks

- Report the longest consecutive ICMP timeout streak in local summary and replay. Missing slots, other outcomes and changed paths break streaks.

## Unreleased — replay wire data lifetime

- Release validated event payloads before replay analysis. Keep the event count, typed end coverage and skipped ranges used by the report.

## Unreleased — buffered replay output

- Write replay JSON through a bounded output buffer and report output write failures through the CLI error path.

## Unreleased — replay observation windows

- Show first and last observed schedule slots and latest completion for each replay target, clock segment and route epoch.

## Unreleased — local summary dispatch timing

- Show final elapsed collection time and per-target echo API dispatch lateness in the local CLI summary. Local summary and replay share the dispatch calculation.

## Unreleased — cumulative UTC anchor deviation

- Refresh the clock segment when UTC diverges by more than 100 ms from the current monotonic anchor, even when each individual adjustment is small.

## Unreleased — per-target replay dispatch timing

- Replay reports the count of timed echo invocations and p95 scheduler lateness per target, including timing for rejected API submissions.

## Unreleased — replay termination evidence

- Include the recorded stop reason and final elapsed time in replay coverage when the recording has a validated end window. The scheduler horizon still determines observation coverage.

## Unreleased — anomaly detector boundary tests

- Add deterministic fixtures for baseline warm-up, MAD thresholds, recovery, history eviction and clock resets. The fixtures also verify that impaired replies and timeouts cannot advance recovery.

## Unreleased — collector handle audit in both family orders

- Sample handles before and after warm-up and run the collector audit with either address family first. The observed handle increases followed the first two echoes in both orders.

## Unreleased — Windows collector handle ownership

- Check for a successful IPv4 event creation before assigning its cleanup owner. Add a repeatable Windows experiment that samples handle counts after individual route and loopback operations.

## Unreleased — longer loopback handle-count check

- Add an opt-in three-minute Windows loopback recording with handle counts summarized by elapsed-time window. The report includes sample counts and leaves windows without measurements unavailable.

## Unreleased — order-balanced loopback resource sampling

- Add an opt-in comparison that runs the control and sampled conditions in both orders. Report per-pair differences and leave the dispatch-lateness difference unavailable when either run lacks a full set of API invocations.

## Unreleased — loopback recorder resource sampling

- Add an opt-in Windows experiment that compares scheduling coverage with and without periodic process sampling. It reports CPU time, private memory and early and late handle counts for a bounded dual-stack loopback workload.

## Unreleased — Windows console stop validation

- Add a Windows CI smoke check that sends Ctrl+C to an isolated dual-stack loopback monitor and verifies the saved early-stop window by replaying its export.

## Unreleased — second-adapter IPv4 route comparison

- The Windows route helper can verify a second adapter's on-link IPv4 selection against the default route and Windows' reference lookup. It reports the result without printing the supplied address.

## Unreleased — non-loopback route comparison

- Add a developer check that compares CLI route discovery with Windows for reserved IPv4 and IPv6 destinations. Both default-route comparisons passed locally. The helper sends no probes and omits raw adapter and route details from its output.

## Unreleased — native loopback discovery

- Add a Windows CLI regression for IPv4 and IPv6 loopback route discovery. It correlates each destination-specific route with the software loopback adapter's family-specific index, checks the on-link gateway result and verifies that discovery leaves the temporary runtime empty.

## Unreleased — replay sampling and coverage

- Replay reports now include planned duration, probe interval, timeout and per-target counts of expected slots, recorded observations, API submissions and explicit gaps. Targets with zero observations appear in coverage, and expected slots are null when final coverage is unknown. The report identifies itself as `icmp-summary-v2`.

## Unreleased — summary coverage

- Show the recorded and planned scheduler windows, stop reason, expected slots per target and missing slots across all targets in `summary`. Missing or invalid final records show unknown coverage while probe statistics remain available.

## Unreleased — target market update, 2026-12-10

- Make individuals with demanding internet reliability needs the primary audience, with professional esports players as a specialist segment. Replace broad gamer-first positioning across project guidance, requirements, roadmap, feasibility, competitive positioning and validation plans.
- Prioritize dependable bounded recording, explicit measurement coverage, incident evidence, redacted support/ISP reports and follow-up comparisons. Keep planned alerts/background modes and esports telemetry distinct from implemented Phase 1 capabilities; retain application-loss interpretation limits and all collection/release gates.

## Unreleased — offline runtime rollback rehearsal

- Exercise the CLI before, during and after an offline synthetic runtime swap. Reject an invalid staged database, preserve the original database with its committed WAL, check the restored export and replay, then roll back and recover the newer session and original retention policy.

## Unreleased — synthetic backup restoration

- Rehearse restoring the migration and compaction safety snapshots in fresh synthetic stores. Verify committed WAL data, history, storage policy, redacted exports, SQLite integrity, foreign keys and independent writes after reopening.

## Unreleased — 2026-12-10

- Complete the authorized isolated nightly/cargo-fuzz setup and two bounded ASan recording smoke runs: 10,000 executions each, coverage feedback, zero observed findings/artifacts. Preserve raw logs/corpora outside Git/OneDrive; this does not close broad fuzzing or Phase 1 acceptance.
- Add a sequential offline smoke supervisor with fixed input/time/RSS/output/storage limits, owned-child cleanup and five portable helper contracts. Preparation copies the reviewed target lockfile without resolving or running commands. CI audits separate inert tool/target locks alongside the product lock; product packages/features/version remain unchanged.
- Patch four dependencies in the separate cargo-fuzz 0.13.2 tool lock after current advisories, retain tool/runtime license notices and record a path-free tooling inventory. No global PATH, default toolchain, OS or product dependency change.

## Unreleased — 2026-12-09

- Patch existing serde/serde_core/serde_derive to 1.0.230 and serde_json to 1.0.157 after the fresh advisory gate reports three JSON vulnerabilities and yanked Serde 1.0.229 packages. Add a bounded synthetic regression for RawValue map injection, recursion limits and non-ASCII boolean keys; refresh lockfile/SBOM.

- Prepare two engine-neutral recording parse/replay fuzz oracles, inactive pinned engine adapters, six synthetic seeds per target and a file-only external workspace preparer. Add four stable Rust and four Python preparation contracts to existing Windows/Linux checks. No fuzz runtime dependency or schema change.
- Review native Windows tooling, exact candidate releases, licensing discrepancy and an isolated bounded ASan smoke proposal. Installation, linked-engine validation and coverage-guided execution await explicit approval; preparation is not fuzzing evidence.

## Unreleased — 2026-12-06

- Add streaming dense recording shape v1 at 4,096 groups/65,536 events, portable exact-limit/metric/privacy/order and one-over-limit tests, and opt-in resource experiment v2 with 38 checked child results. Keep raw generated data/process samples outside Git/OneDrive.
- Add deterministic shared backup-callback budget regressions for passed/interrupted/deferred copies and explicit incomplete/unknown artifact reasons/accounting. Extract a private budget-parameter helper; test-only controls compile out of product builds. Default production budgets, formats, schemas, dependencies and internal 0.1.5 remain unchanged.

## Unreleased — 2026-12-05

- Integrate tested Phase 1 PRs #3–#8 into main together with original commit history preserved. Verify the source/proposed/actual merge trees match, run the full applicable local checks and follow main's automatic post-merge validation. This remains an internal prototype with open Phase 1 acceptance gates, not a software release.
- Record owner authorization for tested pushes and careful merges into main without repeated permission. Require reviewed scope/destination, successful current checks, verified commit/tree identity and post-merge validation; retain all other approval boundaries.
- Add an explicit bounded offline Windows resource harness, synthetic Store/export fixture generator and counter/output/timeout/path helper regressions. Measure 1,024/16,384/131,072 observations, two-copy inventories and exact/over-64-MiB replay. Replace speculative whole-file input growth with capped fallible buffer reservation and a separate overflow byte; preserve accepted formats and add exact-boundary/Interrupted/read-privacy regression. Synthetic measurements show reduced boundary peak commit; this is not a general memory/overhead guarantee. Internal 0.1.5, schemas and dependencies remain unchanged.
- Internal 0.1.5: add bounded read-only `storage check` with typed corruption, unsupported/inconsistent data, unavailable-read and budget/limit results, numeric error codes and fixed privacy-safe reasons. Backup listing works with a missing/damaged main file and exposes the same structured inspection results. Pruning requires a successful shared main/schema/policy/foreign-key preflight; incomplete/unavailable/inconclusive copies remain protected. No automatic repair, schema migration or new dependency/feature.
- Add portable synthetic child-process termination tests at committed WAL, unfinished observation batch, retention and migration boundaries. Verify rollback, idempotent recovery, resumable purging, consistent safety copies, integrity and foreign keys. Five closed-file damage/version cases retain all recovery artifacts.
- Add deterministic recording mutation corpus v1: six seeds, 3,072 generated mutation attempts, 23 exact invalid-contract cases, fragmented/interrupted readers and observation-order invariance. Check replay determinism, metrics/counts and canary privacy. This is a bounded smoke corpus; coverage-guided fuzzing, power-loss and broad recovery gates remain open.
- The earlier recovery/mutation corpus changed no shipping behavior, schema, package version or dependencies (internal 0.1.4). Current advisory audit passes on 2026-12-05.
- Fix timestamp-only temporary-directory collisions exposed by hosted Windows replay tests. Reuse a test-only allocator with a process counter, exclusive creation and bounded collision retries across storage/CLI fixtures. Add a deterministic identical-clock/concurrency/existing-path/exhaustion regression; preserve pre-existing artifacts.
- Fix the worker-panic fixture's sleep-based ordering exposed by a hosted Windows rerun. The panicking route now waits for prepared probe work, which waits for actual admission closure before attempting submission. Assert cancellation, no submission, drained ownership and unknown coverage; shipping coordinator behavior is unchanged.

## Unreleased — 2026-12-04

- Internal 0.1.4: Windows caller-available volume-space guard behind a portable provider, explicit unavailable/low-space errors and status, backup/rebuild forecasts and a smaller emergency-maintenance reserve. Database/export schemas remain unchanged.
- Add bounded safety-backup inventory and idle explicit pruning with preview, protected healthy copies, opt-in legacy handling, immutable structural checks and partial-failure reporting. Count incomplete/unknown artifacts and sidecars toward quota; never prune them automatically. Add synthetic storage and actual CLI regressions; real disk-full/power-loss and wider recovery gates remain open.
- Internal 0.1.3: destination route lookups move off the coordinator timer into bounded workers; pending lookups record compressed coverage gaps. Added route-result validation, per-destination epoch tests and scoped-gateway exclusion.
- Stop, deadline and queue/worker failures close a concurrent submission gate and drain owned workers. Preserve actual outcomes and invocation timestamps after submission; a panic leaves coverage unknown. Added synthetic stop/queue/denial/panic/route tests and strict replay accounting checks.
- Use synchronous IPv6 echo on independent workers because the asynchronous API ignores its timeout argument; retain event-based IPv4 and handle both pending indication forms. Native loopback passes; broad hardware/VPN/cancellation and overhead gates remain open.

## Unreleased — 2026-12-03

- Internal 0.1.2: bounded read-only JSON loading/replay with strict typed events, duplicate/schema/size/depth/record limits, cross-record schedule/coverage reconciliation and deterministic per-path raw/filtered summaries. Added synthetic and actual-export round-trip/privacy/hostile-input tests; native loopback lifecycle now replays its export. Default exports remove capability reasons and replace unknown payloads with redacted markers. Persistent catalog import and anomaly/rule replay remain deferred.
- Owner accepted and merged foundation PR #1 and CLI/storage PR #2 into main; post-merge Windows/Linux/documentation/advisory CI passed. This acceptance does not close the remaining Phase 1 evidence gates.
- Internal 0.1.1: persisted retention/quota commands, database schema v2 with consistent safety backups, bounded resumable expiration/incremental reclamation and explicit cancellable idle legacy rebuild. Unified writer locking; read-only inspection and consistent summaries. Added synthetic recovery/quota/reader-contention and CLI lock regressions. Backups remain retained/counted; free-space forecasting and the complete storage gate remain open.
- Preserved the partial real-network recording after a long collection pause. Fixed terminal skipped-slot accounting, explicit end coverage/interrupted state, legacy coverage labeling and queued-worker deadline enforcement, with synthetic regressions. No replacement external run was started.

## Foundation and initial CLI — 2026-12-02

- Recorded owner approval of architecture/Phase 1 and installed the isolated pinned Rust 1.100.1 toolchain without global PATH changes.
- Implemented the first Windows network CLI: discovery, destination-specific routes, bounded independent IPv4/IPv6 ICMP, clock/quality handling, statistical/anomaly flags, SQLite sessions/history and default-redacted JSON/CSV export.
- Added meaningful model/scheduler/clock/coordinator/storage/native-wrapper regressions, Windows/portable CI, current dependency audit, license inventory and source SBOM.
- Started the explicitly approved gateway/external validation, subsequently recorded as partial coverage; raw diagnostics remain outside source control. Full Phase 1 acceptance, system/game telemetry and causal diagnosis remain open.

- Established Phase 0 feasibility report, architecture, proposed ADRs, telemetry/storage/rule specifications, capability matrix, competition and licensing research, and phased acceptance criteria.
- Recorded workspace/tool/Git inspection and owner decisions to use this workspace root and the existing public repository.
- Added persistent agent guidance, privacy/security boundaries, documentation checks, and a minimal documentation CI workflow.
- Preserved and excluded the pre-existing nested clone.

The original foundation contained no application. The subsequent internal prototype adds network measurements only; no installer/public software release or confirmed root-cause diagnosis is included.
