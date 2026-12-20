# Bounded offline recording replay

Validated narrowly on 2026-12-10: the [two isolated ASan/coverage smoke targets](FUZZING.md) each reached 10,000 executions with no observed finding. Their linked adapters are now exercised; broader input coverage, maximal budgets and full Phase 1 gates remain open. No shipping format or parser change participates in this extension.

Prepared 2026-12-09: [engine-neutral parse/replay fuzz oracles](FUZZING.md) and synthetic seed/size/reader/privacy contracts run under stable Rust. Campaign cap is 1 MiB; it does not replace the product parser limit. The thin adapters were unbuilt templates at that preparation snapshot; the separate 2026-12-10 build/smoke result is recorded above.

Implemented in internal 0.1.2 within Phase 1. `replay --input PATH` loads an existing v1 JSON export, validates it and prints deterministic JSON summaries. This is an in-memory import into offline analysis: it does not add sessions to history, write a recording catalog, start collectors, resolve addresses, execute embedded text or modify the input/runtime database. Persisted library import is deferred.

```powershell
$nd = Join-Path $env:LOCALAPPDATA 'NetworkDiagnosticDev\target\release\network-diagnostic.exe'
& $nd replay --input "$env:TEMP\diagnostic-session.json"
```

## Accepted format and limits

Replay checks the path type before opening the input and checks the opened handle before reading JSON. A stable Linux FIFO is refused before content open, which could otherwise wait for a writer. Symbolic links to regular files continue to work. Path resolution can race concurrent changes, and filesystem calls can still be delayed by storage. [Linux file open behavior](https://man7.org/linux/man-pages/man2/open.2.html), [Rust path metadata](https://doc.rust-lang.org/std/fs/fn.metadata.html).

Accept one regular UTF-8 JSON file in the existing export shape: `redacted`, `state`, `header`, `observations`, `events`. Header telemetry schema must equal 1. Redacted headers contain a target count and probe timing; sensitive headers contain the original configuration. These representations cannot be mixed. Missing redacted addresses stay unknown; no placeholder IPs are invented. Known event kinds are clock anchor, route, route notification, capability, provisional anomaly, skipped range, session end, storage policy and the explicit redacted-event marker. Unknown event kinds/schemas/fields and duplicate object fields are rejected. CSV, archives and external references are unsupported.

| Limit | Value |
| --- | --- |
| Input bytes | 64 MiB; read at most one extra byte to detect overflow |
| JSON nesting | 32 levels, checked before deferred event decoding |
| Observation count | 345,600; file byte limit may bind earlier |
| Event count / individual raw payload | 65,536 / 64 KiB |
| Targets / clock-route summary groups | 4 / 4,096 |
| Header text | Session ID: 96 ASCII token characters; platform/collector version: 128 UTF-8 bytes each |
| Session configuration | Existing 1–86,400 seconds, 1–60-second interval, 100–2,000 ms timeout |
| Relative completion/event times | At most seven days to accommodate collection pauses |
| Finite replay RTT | 0–60,000 ms; an interchange guard, not an accuracy claim |

The byte/record/depth caps bound work and allocations, not a hard peak-memory or wall-clock guarantee. Large valid 24-hour exports can exceed the byte/group/event caps and are explicitly rejected. Whole-file input and typed records occupy memory; calculations reuse contiguous observation slices instead of cloning the whole recording again. Input-buffer growth now uses fixed-size reads and fallible capped geometric reservation; the single overflow byte is read separately, with Interrupted retries and fixed-message allocation/read errors. Allocator overhead and typed/analysis allocations remain separate. OS-blocked I/O is not cancellable through this synchronous command yet. [Initial synthetic size/boundary measurements](RESOURCE_MEASUREMENTS.md) show reduced speculative allocation; broader shapes, fuzzing and resource/soak acceptance remain open.

Add `--verify-replay` to a JSON `export` command to check compatibility before publishing. This option applies the 64 MiB limit while writing the temporary file, then runs the same strict loader on those bytes before exposing the destination. If validation fails, the CLI reports the reason and removes the temporary file. The option works with default redaction and explicit sensitive JSON. Ordinary export remains available for saving recordings that exceed replay limits.

All JSON export modes bound individual stored event fields. A kind can occupy up to 64 bytes and an event payload up to 64 KiB. SQLite checks their stored byte lengths before returning the text to the exporter. A row exceeding either bound stops publication with a fixed error. [SQLite byte length](https://www.sqlite.org/lang_corefunc.html#octet_length).

Local summary, JSON export and CSV export cap stored observation payloads at 4 KiB per row. A decoded observation must agree with its stored target, segment, route epoch, sequence and completion time. Invalid rows produce fixed errors so unrelated text or conflicting target identities cannot enter a report.

Stored session headers also have a 4 KiB limit. The reader requires the header ID to match its session key before using the metadata. Malformed headers return a fixed error.

Strict typed decoding retains duplicate-field detection, including inside event payloads. Events use the existing serde_json `raw_value` feature to defer payload parsing until the known kind and size can be checked; raw text is then decoded into strict typed contracts, never executed or copied into console output. Error messages give bounded fixed reasons or JSON line/column rather than reflecting attacker-supplied field names/values. A depth scan precedes deferred parsing. [Serde strict containers](https://serde.rs/container-attrs.html), [serde_json RawValue](https://docs.rs/serde_json/latest/serde_json/value/struct.RawValue.html), [JSON end validation and recursion limits](https://docs.rs/serde_json/latest/serde_json/struct.Deserializer.html).

Deferred event payloads borrow the bounded input buffer during validation. Replay releases the buffer before analysis. The [matched synthetic experiment](RESOURCE_MEASUREMENTS.md#borrowed-replay-event-payloads) checks the memory effect and report stability.

## Integrity and interpretation

Validate target membership, unique target/sequence identity, schedule-aligned due times, dispatch/completion order, API submission/outcome consistency, and non-regressing per-target clock/route ordering. Normalize observations by target and scheduled sequence. Skipped ranges must be positive, disjoint, within the schedule/event time and not overlap observations.

When session-end metadata exists, independently reconcile every target's observed plus explicitly skipped slots against the stop horizon, expected count and missing-slot total. Reject contradictory terminal metadata. A completed recorded window can be shorter than the configured duration after user stop; the report distinguishes those facts. Legacy recordings without an end record remain coverage unknown, including those marked completed by older binaries. Validation establishes internal consistency only, not recording authenticity or actual network behavior.

0.1.3 also recognizes `route_lookup_pending` skipped ranges from bounded route workers. A worker panic can leave new recordings without a final coverage record; missing end metadata is therefore reported as `coverage.status: unknown`, replacing the older `unknown_legacy` label. It does not infer that a recording is old merely because coverage is unknown.

Output uses `provenance: replay`; original provenance/state are explicitly reported source claims. Recompute raw and quality-filtered API RTT/timeout/jitter statistics per target/clock segment/route epoch using the same pure statistics implementation as live summaries. Missing RTT stays null, and jitter pairs never bridge missing sequences or changed paths. Root cause remains inconclusive without synchronized system/game evidence.

A group with zero scheduling impairment flags uses the same statistics for both views. The [matched release experiment](RESOURCE_MEASUREMENTS.md#reuse-of-unimpaired-group-statistics) compared report bytes and process CPU with zero and mixed flags.

The report omits original session IDs, endpoints, route/device details, platform/version strings and free text even for a sensitive input. Default exports now also omit capability-error reasons and replace unknown event kinds/payloads with a generic redacted marker. Older redacted exports containing capability reasons may be rejected; re-export from the local database with the current CLI. Unknown events in sensitive exports remain unsupported until a typed versioned contract is added. Export files themselves can still contain metadata; review before sharing.

Default exports keep clock anchor times and uncertainty with fixed reason labels. Unrecognized reason or capability fallback text becomes `redacted`. Route notifications keep the supported refresh label. Provisional anomalies keep the target and sequence, a recognized kind and, for a spike event, its parsed numeric threshold and provisional flag. Unrecognized notifications and anomalies use the generic redacted event marker.

Default exports keep only typed scheduler gap, end-window and retention policy fields. Extra fields are removed. Repeated retained fields are invalid even when their last value would pass validation. Unreadable policy values become a generic marker. An invalid stored gap or terminal window stops publication, because silently removing it could misrepresent the session's coverage. Replay still reconciles the complete set of gaps and observations.

The default export uses a file-local `redacted-session` label in place of the stored session ID. Known platform labels and three-part numeric collector versions remain available as provenance. Other platform and version values appear as `unknown`. The sensitive export keeps the stored header and the replay loader still reads existing v1 exports.

## Sampling and per-target coverage

Report version `icmp-summary-v2` adds `sampling` and `target_coverage`. The sampling object gives the configured duration in seconds, interval in milliseconds and timeout in milliseconds. Use `coverage.horizon_ns` for the recorded scheduler window when final coverage is available. The planned duration includes any portion after an early stop.

When replay reconciles a recorded window, `coverage.stop_reason` carries the validated reason from the source. Values are `duration`, `user_stop` and `collector_error`. `coverage.actual_end_ns` gives the recorded elapsed time when collection ended, which can follow `coverage.horizon_ns` while admitted work finishes. The horizon still determines the expected due slots. When final coverage is unknown, replay omits these termination fields.

`target_coverage` contains one row for each configured target, up to four. Rows use session-local IDs such as `t0`. `recorded_observations` includes recorded local outcomes such as unavailable targets. `api_submitted_observations` counts only records marked `api_submitted`. `explicit_gap_slots` counts slots represented by skipped-range events. For a reconciled window, recorded observations plus explicit gaps equal `expected_due_slots` for each target. If the end record is absent, expected slots are null and explicit gaps describe only the gap events present in the input. A target can therefore have zero observations and still have known gaps.

`api_submission_failed_observations` and `api_not_attempted_observations` complete the recorded send-state breakdown. The three counts add up to recorded observations for each target. A gap does not contribute to any send state. Local `summary` shows the same counts for targets with recorded observations.

`skipped_observation_reasons` counts recorded `skipped` outcomes with the `not_attempted` send state. The counters are `echo_launch_budget`, `worker_capacity` and `unknown_reason`. Older ambiguous labels, absent labels and unrecognized text contribute to `unknown_reason`. The object is null when no skipped outcomes were recorded. Default exports remove observation reasons, so a replay of a redacted recording counts all skipped observations under `unknown_reason`. Local `summary` and replay of sensitive recordings can report the recognized labels from stored observations. The recording format stays v1 and the report contains only counts.

`gap_evidence` breaks explicit gap slots down by recorded wake gaps, pending route lookups and end-of-session gaps. The counts add up to `explicit_gap_slots`. `longest_range` gives the first and last scheduled due times, slot count and fixed reason of the longest individual range. Equal-length ranges keep the earliest, and the evidence is null with no explicit ranges. The fields describe collection gaps and leave connection availability during those slots unknown.

`timed_echo_invocations` counts records with an echo API invocation timestamp, including local submission failures. `dispatch_lateness_p95_ms` is the nearest-rank 95th percentile of elapsed time from scheduled due time to that invocation for the target. It is null when there are no timestamped invocations. This is scheduler evidence. Echo RTT and application traffic have separate timing.

`late_dispatches` counts timestamped invocations at least 100 ms after their scheduled due time, including the subset without a recorded scheduling impairment flag. No valid timing produces null. The replay calculation preserves the original quality flags and leaves the cause of a timing difference unresolved.

Each group includes an `observation_window` in elapsed nanoseconds. `first_scheduled_due_ns` and `last_scheduled_due_ns` bound the due times of stored observations in that group. `latest_completion_ns` is the greatest completion timestamp among those observations, including impaired and local outcomes. A late completion can extend past another group's first due time. These are observation bounds. They leave the exact route transition time and continuity within the window unknown.

Group metrics include `longest_timeout_streak` in scheduled slots. A streak requires consecutive recorded ICMP timeouts in the same target, clock segment and route epoch. Missing slots and other outcomes break streaks. The quality-filtered view also breaks at impaired samples. When there are no eligible replies or timeouts, the value is null. A group with replies and zero timeouts reports zero.

`longest_timeout_streak_window` gives the scheduled due times of the first and last observations in the reported streak. When runs tie for the longest, it reports the earliest one. If no streak occurred the window is null. The timestamps locate observed slots and leave the duration of any connection interruption unknown.

`target_coverage.timeout_run_boundaries` counts all timeout runs for the target and how many have a reply in the slot immediately before or after the run, in the same clock segment and route epoch. Missing slots, other outcomes, and changes of clock segment or route epoch interrupt runs. The quality-filtered view also breaks at impaired observations. Each view is null with no eligible replies or timeouts and reports zero runs if all eligible observations are replies. Local `summary` uses the same calculation.

The input recording format remains v1. Consumers that check the analysis version can accept `icmp-summary-v2` to read the sampling and per-target coverage fields. API submission and coverage describe the collector's evidence. Application loss and root cause require further evidence.

Replay validates the whole recording before emitting JSON. Analysis retains the event count and derived coverage and gap records after validation releases the original event payloads. The CLI writes the report through a fixed-size output buffer and exits with an error if output cannot be completed. Consumers reading from a pipe or file should check the exit status before using the report.

Use `replay --input PATH --compact` to write the same JSON values on one line with a final newline. The default remains indented for interactive inspection. The 4,096-group synthetic report used 5,445,100 bytes in compact form and 8,372,646 bytes in the default form.

## Recorded clock anchor coverage

`clock_evidence.observed_segments` lists each segment represented by probe observations in ascending ID order. A row reports `anchor_count`, first and last anchor times in elapsed nanoseconds, and `max_anchor_uncertainty_ns` as recorded by the source. With no recorded anchors for a segment, the count is zero and the times and uncertainty are null. `anchors_without_observations` counts other anchors without giving them segment rows. The report groups anchors by their segment ID and preserves elapsed time. It omits UTC timestamps and anchor reason text. Matching an ID does not establish a wall-clock mapping or the reason for a segment boundary.

## Recorded route coverage

`route_evidence.observed_epochs` lists each observed target and route epoch in ID order. `first_report_ns` is the elapsed time of its first route report, or null when there is none. When the source reports availability, `availability` contains `available` or `unavailable`. It shows `conflicting` when both claims appear and `unknown` when neither appears. Explicit null route details in a sensitive recording indicate unavailable. A missing details field leaves availability unknown. Route reports for epochs without observations are counted in `reports_without_observations`. Addresses, next hops and interface identifiers stay out of the replay report. A recorded route selection leaves the path of any particular packet unresolved.

A redacted route report omits `route_available` when stored route details are missing or invalid. With an explicit null in storage it reports `false`, and with valid route details it reports `true`. A report with an invalid target or epoch reference becomes a generic redacted event. Previously exported boolean availability claims remain readable.

## Paired ICMP timeout evidence

`timeout_comparisons` contains one row per unordered pair of configured targets, up to six rows. Each pair uses session-local IDs. `joint_eligible_slots` counts common scheduled slots where both targets recorded a reply or timeout without a scheduling impairment flag, in the same clock segment. The `outcomes` object counts both replies, either target timing out alone, and both targets timing out. Those four counts sum to the joint total. A pair without joint eligible evidence reports zero joint slots and null outcomes. Single-target recordings produce an empty array.

`excluded_slots` reports slots recorded by only one target, plus slots with a clock mismatch, scheduling impairment or an outcome outside the comparison. When both observations are present, the first applicable exclusion is counted in that order. An explicit skipped range can account for a slot without supplying an observation. `neither_recorded` counts slots where both observations are absent inside a reconciled end window and is null if that window is unknown. For a reconciled recording, eligible and excluded counts add up to the expected due slots for each pair.

`longest_joint_timeout_streak` gives the slot count and first and last scheduled due times for the longest run where both targets timed out. Missing or excluded slots, replies, and changes in either route epoch or the shared clock segment break a streak. Ties keep the earliest run. The value is null if there were no paired timeouts. The window locates samples on the timeline and leaves outage duration unknown.

Matching refers to the scheduled slot. `dispatch_separation.p95_ms` gives the nearest-rank 95th percentile of the absolute difference between the two recorded echo API invocation times across joint eligible slots. `both_timeouts_p95_ms` applies the same calculation to slots where both timed out. A percentile is null when its sample set is empty. These times describe the collector and leave wire timing unknown. Joint ICMP timeouts leave both the location of the problem and application packet loss unresolved.

`dispatch_separation.joint_slots_with_late_invocation` counts joint eligible slots where either recorded invocation starts at least 100 ms after its scheduled due time. The original impairment flags remain intact. `both_timeout_windows_without_overlap` counts paired timeouts whose recorded invocation-to-observation-completion intervals share no positive duration, including intervals that only meet at an endpoint. Each count is null with no corresponding eligible evidence. These timing counts help evaluate the scheduled-slot comparison while leaving the timing of individual packets unknown.

## Replay latency spike evidence

`spike_detection_version: icmp-median-mad-v1` identifies the shared [detector threshold policy](TELEMETRY_SPEC.md#initial-anomaly-policy). Each group's `latency_spikes` is null without a usable reply. Otherwise it gives the number of eligible replies evaluated, provisional crossings during warm-up, crossings against an established baseline, and one peak crossing if present. The peak is the highest RTT crossing and ties keep the earliest one in analysis order. Its fields give the scheduled sequence, elapsed completion time, API RTT, threshold, and provisional state.

`baseline_evaluated_replies` counts replies that used an established threshold. A group can report zero baseline crossings with zero baseline evaluations when recording stops during warm-up.

Replay evaluates recorded replies without the scheduling impairment flag in completion order, breaking ties by scheduled sequence. A new target, route epoch or clock segment starts its own baseline. The analysis operates on recorded replies and can differ from live event arrival order. Recorded anomaly event text remains a source claim. Crossing counts describe individual samples and leave episode duration and cause unresolved.

`crossing_clusters` counts groups of crossings whose consecutive completion times are at most three seconds apart, with a new cluster after three eligible below-threshold replies. Missing, impaired or timed-out samples do not advance recovery. `largest_crossing_cluster` reports the first and last observed crossing completion times and crossing count for the largest cluster. Ties retain the earliest cluster. The field is null if there were no crossings. Times bound the recorded evidence and leave continuity and outage duration unknown.

## Verification

The [dense synthetic shape](RESOURCE_MEASUREMENTS.md#v2-maximum-groupevent-shape) additionally checks exact 4,096-group/65,536-event acceptance, one-over-limit and out-of-order rejection, deterministic raw/filtered metrics and privacy on four targets/four clock segments. Its explicit resource measurement is limited to that fixture; it does not close broader fuzzing or performance/soak gates.

Synthetic tests cover strict/duplicate schema fields, unsupported versions/kinds, trailing JSON, depth/byte/event/group bounds, reader failures, unsafe timing/outcome/coverage claims, overlapping gaps, source redaction consistency, legacy/partial windows and deterministic golden metrics. Actual synthetic SQLite exports round-trip through both redacted and sensitive paths. CLI tests verify that hostile text is not echoed, input bytes remain unchanged and runtime directories are not created. The explicit Windows loopback lifecycle test also replays its actual exported session. No external target or real diagnostic database is used for this milestone.

Added 2026-12-05: [recording mutation corpus v1](RECOVERY_CORPUS.md) exercises six synthetic seeds with 3,072 bounded mutation attempts, 23 exact invalid-contract cases, 42 fragmented/interrupted reader combinations and six observation-order comparisons. It checks deterministic reports, finite/bounded metrics, count reconciliation and canary privacy. Repeated inputs are possible; this is smoke regression evidence, not coverage-guided fuzzing or a measured large-input performance guarantee. Internal 0.1.4/parser behavior is unchanged; broader fuzzing remains open.
