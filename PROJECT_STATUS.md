# Project status and handoff

## Verify collection through a UTC discontinuity

Branch `codex/verify-coordinator-clock-jump` supplies a synthetic UTC sample source to the actual coordinator. A backward jump produces a second recorded clock segment while the three scheduled due times and reported RTTs stay unchanged. Strict replay accepts the complete window.

Local Windows verification passed 151 ordinary Rust tests, three native loopback checks, isolated Ctrl+C replay, 21 Python contracts, strict Clippy, formatting and documentation. The preceding [worker bounds PR #89](https://github.com/ameenmahmood/network-diagnostics/pull/89) was pushed at `3d0af8486a76ae5e6fabd44f258cc2265144a76a`. The fixture uses a test-only UTC source and leaves native suspend/resume acceptance open.

## Verify four-target worker limits

Branch `codex/verify-four-target-worker-bounds` holds synthetic submitted requests until all four targets have two active workers. The actual coordinator records one capacity skip for each target at the next slot, drains eight held requests and produces terminal coverage accepted by strict replay.

Local Windows verification passed 150 ordinary Rust tests, three native loopback checks, isolated Ctrl+C replay, 21 Python contracts, strict Clippy, formatting and documentation. The preceding [paired timing PR #88](https://github.com/ameenmahmood/network-diagnostics/pull/88) was pushed at `5cf8485d52be8c532d25a40549a14922779cca83`. The fixture simulates prolonged requests without network traffic and leaves native timing and soak limits open.

## Report timing quality for paired timeout observations

Branch `codex/report-paired-timeout-timing` extends each pair's dispatch timing report with counts for late invocations and joint timeout windows without positive overlap. The synthetic test covers overlapping, touching and disjoint windows as well as the exact 100 ms lateness boundary. A same-slot outcome comparison stays descriptive even when its underlying timing differs.

Local Windows verification passed 149 ordinary Rust tests, three native loopback checks, isolated Ctrl+C replay, 21 Python contracts, strict Clippy, formatting and documentation. The preceding [checkpoint outcome PR #87](https://github.com/ameenmahmood/network-diagnostics/pull/87) was pushed at `a73161883455cfd511e129dcdfc5a1684745970f`. Timing uses recorded echo invocation and observation completion, with network packet timing unresolved.

## Preserve a committed session if its final checkpoint fails

Branch `codex/preserve-commit-on-checkpoint-error` reports completed, deferred and failed checkpoint outcomes separately from the recorder's final transaction. A synthetic connection authorizer denies the checkpoint after commit. The regression reproduced an error despite a readable completed session, then verified the new failed-checkpoint result and complete coverage. The pinned-reader test also verifies the deferred outcome.

Local Windows verification passed 148 ordinary Rust tests, three native loopback checks, isolated Ctrl+C replay, 21 Python contracts, strict Clippy, formatting and documentation. The preceding [clock anchor PR #86](https://github.com/ameenmahmood/network-diagnostics/pull/86) was pushed at `106a4117578e6a8e4fc291ab59594d2d308c923a`. The injected checkpoint error occurs inside the fixture connection and provides no physical disk-failure evidence.

## Inspect recorded local clock anchors

Branch `codex/show-local-clock-anchors` adds `storage clock-anchors SESSION_ID` for manual log correlation. It reports typed elapsed and UTC timestamps, segment IDs and collection uncertainty from a bounded read-only snapshot. The CLI test checks empty output, ordering, suppression of stored reason text, a mismatched timestamp and unchanged database bytes.

Local Windows verification passed 147 ordinary Rust tests, three native loopback checks, isolated Ctrl+C replay, 21 Python contracts, strict Clippy, formatting and documentation. The preceding [replay path PR #85](https://github.com/ameenmahmood/network-diagnostics/pull/85) was pushed at `ef6e946654f62a8bd1ab9e269da772a4e5b693cb`. The command shows recorded anchors and leaves wall-clock interpolation and discontinuity diagnosis unresolved.

## Check the replay input type before opening

Branch `codex/preflight-replay-input` checks the input path before opening it and checks the opened handle before loading JSON. The portable regression expects a fixed error for a directory. A Linux-only fixture checks that a FIFO with no writer returns promptly and leaves the runtime absent.

Local Windows verification passed 146 ordinary Rust tests, three native loopback checks, isolated Ctrl+C replay, 21 Python contracts, strict Clippy, formatting and documentation. The FIFO case is covered by the Linux test entry point. The preceding [compact replay PR #84](https://github.com/ameenmahmood/network-diagnostics/pull/84) was pushed at `901fbde911d71ce4905e68a1b1c168ca5d01876f`. See the [file input contract](docs/RECORDING_REPLAY.md#accepted-format-and-limits).

## Offer compact replay JSON

Branch `codex/compact-replay-json` adds `replay --compact` for piping or saving reports. Both forms contained the same values for synthetic redacted and sensitive recordings. On the 4,096-group fixture, the pretty report occupied 8,372,646 bytes and the compact report occupied 5,445,100 bytes. Input hashes matched, the runtime stayed absent, and a closed output pipe returned exit status 1.

Local Windows verification passed 145 ordinary Rust tests, three native loopback checks, isolated Ctrl+C replay, 21 Python contracts, strict Clippy, formatting and documentation. The preceding [timeout interval PR #83](https://github.com/ameenmahmood/network-diagnostics/pull/83) was pushed at `964f14f7d12aaddeed9435544214a82ee1aa134e`. The size difference was measured on one synthetic report.

## Count replies next to timeout runs

Branch `codex/report-timeout-run-boundaries` reports raw and quality-filtered per-target counts of timeout runs with adjacent replies. A synthetic recording verifies gaps, route and clock changes, scheduling impairment and local errors. The dense 4,096-group replay left prior report fields equal, preserved the input, and produced 8,372,646 bytes within the existing 8 MiB measurement bound.

Local Windows verification passed 145 ordinary Rust tests, three native loopback checks, isolated Ctrl+C replay, 21 Python contracts, strict Clippy, formatting and documentation. The preceding [queued route cancellation PR #82](https://github.com/ameenmahmood/network-diagnostics/pull/82) was pushed at `3f93eead08e18b88d2c8313689c840fec20f1b84`. Adjacent replies locate observed samples. The connection state between scheduled slots remains unknown.

## Cancel queued route lookups during stop

Branch `codex/cancel-queued-route-lookups` checks the shared stop gate and collection deadline before a queued blocking task enters the route backend. A synthetic one-worker test reproduced a post-stop lookup, then verified that the fix keeps the scheduled row as a cancelled observation and preserves the terminal window. A lookup that has entered the native API still drains normally.

Local Windows verification passed 144 ordinary Rust tests, three native loopback checks, isolated Ctrl+C replay, 21 Python contracts, strict Clippy, formatting and documentation. The preceding [snapshot regression PR #81](https://github.com/ameenmahmood/network-diagnostics/pull/81) was pushed at `e0243142d4ef763e246c112706d077fe77f922a8`. The test controls queued worker entry and establishes no runtime bound for an OS call already in progress.

## Verify export during final session commit

Branch `codex/verify-active-session-read-snapshot` tests an actual read-only SQLite export while another connection commits a final observation, terminal window and completed state. The export consistently captures the earlier running state and one observation. The next stored-session check sees both observations and the committed end record. An active reader deferred the final checkpoint while the writer's commit remained available in WAL.

Local Windows verification passed 143 ordinary Rust tests, three native loopback checks, isolated Ctrl+C replay, 21 Python contracts, strict Clippy, formatting and documentation. The preceding [resource harness PR #80](https://github.com/ameenmahmood/network-diagnostics/pull/80) was pushed at `1ce2f54812d8851dd926b60f551918ca83ccbd24`. This test coordinates the transition in a synthetic database and measures no writer throughput.

## Measure stored-session inspection across fixture sizes

Branch `codex/measure-session-inspection-boundaries` adds nine release child contracts to the bounded synthetic harness. All 47 contracts passed, including three stored-session checks each at 1,024, 16,384 and 131,072 observations. Inputs were unchanged, the exact replay byte boundary behaved as expected, and the report retained 403,507,848 synthetic bytes outside the source tree. See the [session inspection measurements](docs/RESOURCE_MEASUREMENTS.md#stored-session-inspection).

Local Windows formatting, strict Clippy, 142 ordinary Rust tests, 21 Python contracts and documentation passed. The preceding [structured session inspection PR #79](https://github.com/ameenmahmood/network-diagnostics/pull/79) was pushed at `036cb78fe597a749276373ed02f519d33cf741f2`. These release checks used closed synthetic databases.

## Return structured session inspection outcomes

Branch `codex/structured-session-inspection` adds a status to `storage check-session` and reports fixed failure reasons on standard output with a nonzero exit status. The CLI tests check valid and inconsistent snapshots, an absent session in an existing runtime, and an absent database without creating runtime artifacts. Original session IDs and imported text stay out of diagnostics.

Local Windows verification passed 142 ordinary Rust tests, three native loopback checks, isolated Ctrl+C replay, 20 Python contracts, strict Clippy, formatting and documentation. The preceding [coverage validation PR #78](https://github.com/ameenmahmood/network-diagnostics/pull/78) was pushed at `b5cbbc8f4aef90d627b3d45653c5466b00c951fd`. See the [session result contract](docs/STORAGE_CHECKS.md#check-one-stored-session).

## Reject duplicate stored coverage fields

Branch `codex/reject-ambiguous-coverage-fields` checks the original fields used to produce redacted scheduler coverage. A repeated retained field makes a skipped range or terminal window invalid before publication. Unrelated fields are still omitted. The synthetic test covers duplicate counts, including an escaped spelling of the same field name, and reproduced the earlier last-value behavior.

Local Windows verification passed 142 ordinary Rust tests, three native loopback checks, isolated Ctrl+C replay, 20 Python contracts, strict Clippy, formatting and documentation. The preceding [original event validation PR #77](https://github.com/ameenmahmood/network-diagnostics/pull/77) was pushed at `38f08c72833ff079bf5efce0c674ddfc14f3967a`. See the [default export contract](docs/RECORDING_REPLAY.md#sampling-and-per-target-coverage).

## Validate original stored event fields

Branch `codex/validate-original-stored-event-payloads` keeps the original bounded event JSON in sensitive exports and stored-session checks. The synthetic regression showed that normalizing it into a map previously hid a duplicate field from strict replay. Inspection now fails, and verified sensitive export leaves the intended destination and temporary files absent.

Local Windows verification passed 141 ordinary Rust tests, three native loopback checks, isolated Ctrl+C replay, 20 Python contracts, strict Clippy, formatting and documentation. A targeted rerun also verified cleanup after refusal. The preceding [state validation PR #76](https://github.com/ameenmahmood/network-diagnostics/pull/76) was pushed at `ae098cc5a1b27fae4c4d9d782fd3fc5e5a65459b`. Default redacted export still projects shareable fields.

## Allowlist stored session states

Branch `codex/validate-stored-session-states` restricts states read from SQLite. History shows `unknown` for an unexpected value. Session headers, storage inspection and both JSON export modes refuse it with a fixed error. The synthetic regression reproduced history echoing a malformed state and now checks the three recording states, retention cleanup, and error behavior before any export bytes are emitted.

Local Windows verification passed 140 ordinary Rust tests, three native loopback checks, isolated Ctrl+C replay, 20 Python contracts, strict Clippy, formatting and documentation. The preceding [skip reasons PR #75](https://github.com/ameenmahmood/network-diagnostics/pull/75) was pushed at `07f07586e17b0b3ab1d2a6ef2ae941896854cddd`. Read-only checks leave the stored state untouched.

## Show recorded reasons for skipped probes

Branch `codex/report-recorded-skip-reasons` counts two fixed labels plus unknown reasons for recorded skipped observations with no echo API attempt. Local summaries and sensitive replay can show the recognized labels. Redacted recordings keep the v1 fields and report unknown reasons. The CLI regression covers both export modes, an older ambiguous label, untrusted free text and an unrelated reply carrying a recognized label.

Local Windows verification passed 139 ordinary Rust tests, three native loopback checks, isolated Ctrl+C replay, 20 Python contracts, strict Clippy, formatting and documentation. The preceding [loopback verification PR #74](https://github.com/ameenmahmood/network-diagnostics/pull/74) was pushed at `4b1b320beff747c2d2bd679201cb9831b7eb107d`. See the [per-target report](docs/RECORDING_REPLAY.md#sampling-and-per-target-coverage). Physical faults remain outside the evidence from these synthetic and localhost sessions.

## Check stored and replayed coverage on Windows loopback

Branch `codex/verify-native-session-snapshots` checks one completed localhost recording through `storage check-session`, verified redacted export and replay. The opt-in Windows test compares both record counts and the reconciled coverage window, tests refusal to replace the export and checks that the source database bytes stay the same.

Local Windows verification passed 138 ordinary Rust tests, the three native loopback checks, isolated Ctrl+C replay, 20 Python contracts, strict Clippy, formatting and documentation. The preceding [shutdown PR #73](https://github.com/ameenmahmood/network-diagnostics/pull/73) was pushed at `c7cd095ac14bc721846b87233673057edb764738`. This evidence covers localhost collection and storage. External route and fault tests remain open.

## Save ready probe results during shutdown

Branch `codex/drain-ready-probes-during-stop` closes echo admission and drains workers through the completion loop. A synthetic test reproduced a delayed ready reply under the previous blocking barrier. It now observes the reply reach the writer before releasing the second admitted worker, then checks both saved replies and complete terminal coverage through strict replay. See [stop and ownership](docs/ROUTE_SHUTDOWN.md#stop-and-ownership-contract).

Local Windows verification passed 138 ordinary Rust tests, three native loopback checks, isolated Ctrl+C replay, 20 Python contracts, strict Clippy, formatting and documentation. The parent [deadline wakeup PR #72](https://github.com/ameenmahmood/network-diagnostics/pull/72) was pushed at `e019028d2e377c273c52a4825bfd932f89413ca6`. Shutdown still depends on admitted native calls returning.

## Wake the monitor at scheduled deadlines

Branch `codex/wake-monitor-at-scheduled-deadlines` replaces the fixed polling timer with a wait for the next probe, one-second health sample or stop deadline. The scheduler test checks each wake boundary and preserves the existing missed-slot logic. Coalesced route events record when the monitor observed the notification. See [clock sampling](docs/TELEMETRY_SPEC.md#clock-mapping).

Local Windows verification passed 137 ordinary Rust tests, three native loopback checks, isolated Ctrl+C replay, 20 Python contracts, strict Clippy, formatting and documentation. Four matched 15-second release runs each replayed 30 replies with complete coverage. Their CPU readings overlapped. The parent [session inspection PR #71](https://github.com/ameenmahmood/network-diagnostics/pull/71) merged as `dc23df3b50032670f1e1d9042794c5050577e495`. See [scheduled wake measurements](docs/RESOURCE_MEASUREMENTS.md#scheduled-wakeups).

## Read-only validation of a stored session

Branch `codex/check-stored-session` adds `storage check-session SESSION_ID`. It reads a consistent snapshot and validates the original header, observations and events with the replay loader. The buffer uses the existing 64 MiB write limit and the loader reads it directly. Output contains only the observed state, counts and terminal coverage. See [session validation](docs/STORAGE_CHECKS.md#check-one-stored-session).

Local Windows verification passed 136 ordinary Rust tests, three native loopback checks, isolated Ctrl+C replay, 20 Python contracts, strict Clippy, formatting and documentation. The synthetic CLI test checks a valid session and rejects an overlapping gap without producing output. The baseline [Phase 1 evidence PR #70](https://github.com/ameenmahmood/network-diagnostics/pull/70) merged as `e4e902f9565b1bc75a61afed8c8b1df6c3d74a85` and passed hosted post-merge checks. The report describes consistency for the selected snapshot. Recording authenticity remains unverified.

## Verified export and Phase 1 acceptance evidence

Branch `codex/document-verified-export-and-phase1-evidence` documents `export --verify-replay` alongside current scheduler, outcome and export checks. A five-second release run recorded ten replies across IPv4 and IPv6 loopback with complete coverage. Verified redacted export, strict replay and read-only storage check passed. [Phase 1 acceptance evidence](docs/PHASE_1_VALIDATION.md#acceptance-matrix).

The release run used an isolated directory and the product code reviewed in [session header PR #69](https://github.com/ameenmahmood/network-diagnostics/pull/69). External-path comparison, hardware failure recovery and long-run performance remain open.

## Validate stored session headers

Branch `codex/bound-session-header-reads` reads session state and a bounded header in one query. It refuses mismatched IDs and malformed or oversized headers before the metadata is used. Tests exercise the exact 4 KiB boundary, excess bytes, a private canary and a mismatched ID. See [export and replay limits](docs/RECORDING_REPLAY.md#accepted-format-and-limits).

Local Windows verification passed 136 ordinary Rust tests, three native loopback checks, isolated Ctrl+C replay, 20 Python contracts, strict Clippy, formatting and documentation. A release CLI check wrote and replayed a verified 37,643,481-byte redacted export and refused the oversized sensitive path with no output or temporary file. The copied synthetic database hash matched. The parent [observation validation PR #68](https://github.com/ameenmahmood/network-diagnostics/pull/68) was pushed at `e597a73869899dee6489123f1dae5b35750f879a`. Authenticity and real storage failures remain open.

## Validate stored observation rows before reporting

Branch `codex/validate-stored-observation-rows` bounds stored observation text at 4 KiB per row and checks that JSON agrees with the indexed target, segment, epoch, sequence and completion time. The three readers share a fixed-error decoder. Synthetic tests cover the exact boundary, a malformed payload and a contradictory target reference. See [export and replay limits](docs/RECORDING_REPLAY.md#accepted-format-and-limits).

Local Windows verification passed 135 ordinary Rust tests, three native loopback checks, isolated Ctrl+C replay, 20 Python contracts, strict Clippy, formatting and documentation. The release harness passed all 38 synthetic contracts, preserved input hashes and left the dense replay runtime absent. Its 403,501,938 bytes of artifacts are local. [Event bounds PR #67](https://github.com/ameenmahmood/network-diagnostics/pull/67) merged as `c243d13f500551344a02d7c38c657e3e28aaabfb`. Physical media damage and broad soak coverage remain open.

## Bound stored event fields during JSON export

Branch `codex/bound-stored-event-export` checks event kind and payload byte lengths in SQLite before returning those fields to Rust. The ordinary and replay-verified exporters refuse over-limit rows with a fixed error. The boundary test uses multibyte text at 64 KiB, then checks one-byte excesses in the payload and kind. See [export and replay limits](docs/RECORDING_REPLAY.md#accepted-format-and-limits).

Local Windows verification passed 134 ordinary Rust tests, three native loopback checks, isolated Ctrl+C replay, 20 Python contracts, strict Clippy, formatting and documentation. The parent [RTT summary PR #66](https://github.com/ameenmahmood/network-diagnostics/pull/66) was pushed at `1b4e6faa9f4ec516a3a17ababd22104f4fea32db`. The fixture changes only disposable SQLite rows. Wider corruption recovery remains open.

## Reuse unimpaired RTT statistics

Branch `codex/reuse-unimpaired-rtt-statistics` reuses the raw summary when a target/path/clock group has zero scheduling impairment flags. Both views keep their existing total RTT order and use an in-place sort. The matched release tests yielded identical replay reports for three 131,072-row shapes and identical local summary output. Measured CPU fell on the two unflagged inputs and overlapped on the mixed-flag input. See [resource measurements](docs/RESOURCE_MEASUREMENTS.md#reuse-of-unimpaired-group-statistics).

Full local verification passed 133 ordinary Windows Rust tests, three native loopback checks, isolated Ctrl+C replay, 20 Python contracts, strict Clippy, formatting and documentation. An initial Windows helper cleanup returned a sharing violation on a disposable stderr file. The isolated helper rerun and full rerun passed. The parent [echo admission PR #65](https://github.com/ameenmahmood/network-diagnostics/pull/65) merged as `221019b09c92b6e4c40855332aaec7fad34dce50`. These measurements cover offline summaries. Live observer effects and soak acceptance remain open.

## Rate limiting at echo admission

Branch `codex/rate-limit-at-echo-invocation` moves the rate decision from route completion to the Windows echo admission barrier. A worker without credit records a skipped, unattempted observation. Deadline and closed-gate checks precede the charge. The credit lock is released before the native call. Synthetic gate tests verify exact refill, unchanged credit after expiry and concurrent admitted workers. See [route and queue bounds](docs/ROUTE_SHUTDOWN.md#route-and-queue-bounds).

Local Windows verification passed 133 ordinary Rust tests, three native loopback checks, isolated Ctrl+C replay, 20 Python contracts, strict Clippy, formatting and documentation. The parent [echo submission PR #64](https://github.com/ameenmahmood/network-diagnostics/pull/64) was pushed at `6a9ba24a63897c1181b635dfd211f54b356fd6f4`. [Exact budget PR #63](https://github.com/ameenmahmood/network-diagnostics/pull/63) merged as `9bd6a29f0af1c81b8c145c5947802512b9adf28e`. The admission timestamp comes from the worker. OS scheduling between admission and wire activity remains unobserved.

## Echo submission evidence per target

Branch `codex/show-echo-submission-outcomes` reports the recorded send-state breakdown for each target in replay and local summaries. Recorded API submissions, failed submissions and unattempted calls account for all observation rows. Explicit gaps remain outside those counts. The replay and summary fixtures cover a failed submission, an unattempted route and a target with no rows. See [per-target coverage](docs/RECORDING_REPLAY.md#sampling-and-per-target-coverage).

Local Windows verification passed 132 ordinary Rust tests, three native loopback checks, isolated Ctrl+C replay, 20 Python contracts, strict Clippy, formatting and documentation. The parent [probe budget PR #63](https://github.com/ameenmahmood/network-diagnostics/pull/63) was pushed at `488ae5c6915f04357d2b9b87c66e5ef138a2b0b0`. [Borrowed replay payloads PR #62](https://github.com/ameenmahmood/network-diagnostics/pull/62) merged as `0c6d09056cfb74c30bf3defcd9fbb8a574a7cf76`. Send-state counts describe recorded API outcomes. Wire transmission remains unobserved.

## Exact probe launch budget

Branch `codex/make-probe-budget-exact` stores the four-starts-per-second budget in elapsed nanoseconds and keeps the latest refill point. The stale-clock regression reproduced an early admission one nanosecond before the next full token on the previous implementation. After the fix, boundary, frequent-poll and saturation tests pass. See [route and queue bounds](docs/ROUTE_SHUTDOWN.md#route-and-queue-bounds).

Local Windows verification passed 132 ordinary Rust tests, three native loopback checks, isolated Ctrl+C replay, 20 Python contracts, strict Clippy, formatting and documentation. The parent [borrowed payload PR #62](https://github.com/ameenmahmood/network-diagnostics/pull/62) was pushed at `06b9f031b9c35c029786d7d47f1e14a91410c65c`. The determinism tests exercise scheduler admissions. Timing on congested external paths remains unverified.

## Borrowed event payloads during replay validation

Branch `codex/borrow-replay-event-payloads` uses borrowed raw payloads in the existing deferred parser. The retained typed evidence and replay report stay independent of the input buffer. Twelve matched release runs produced identical reports across dense recordings, extended event text and the exact 64 MiB boundary. Sampled private memory fell on the first two fixtures. Peak commit remained close. See [resource measurements](docs/RESOURCE_MEASUREMENTS.md#borrowed-replay-event-payloads).

Local Windows verification passed 130 ordinary Rust tests, three native loopback checks, isolated Ctrl+C replay, 20 Python contracts, release compilation, strict Clippy, formatting and documentation. The baseline [replay-verified export PR #61](https://github.com/ameenmahmood/network-diagnostics/pull/61) merged as `0f3efc7d1f99334d286dc003675ff6a1eb223c52`. Validation now keeps the bounded buffer alive until its borrowed payloads are consumed. Native monitoring overhead and generalized peak-memory gains remain unverified.

## Verify JSON exports before publication

Branch `codex/verify-recording-before-export` adds `export --verify-replay`. It applies the replay byte limit during the write and checks the temporary file with the strict loader before publishing. The focused CLI test compares an accepted file byte for byte with ordinary export and verifies that an overlapping gap leaves no destination or temporary file. See [replay limits and export verification](docs/RECORDING_REPLAY.md#accepted-format-and-limits).

Local Windows verification passed 130 ordinary Rust tests, three native loopback checks, isolated Ctrl+C replay, 20 Python contracts, strict Clippy, formatting and documentation. The parent [header privacy PR #60](https://github.com/ameenmahmood/network-diagnostics/pull/60) was pushed at `a5ded632511f91a06312d735633ad68641d225be`. [Typed coverage PR #59](https://github.com/ameenmahmood/network-diagnostics/pull/59) merged as `16bf26ddc32a34f49017a222c917367c5fb8236f`. Replay verification establishes structural and coverage consistency. Data authenticity and external network behavior remain outside its evidence.

## Session header privacy in default exports

Branch `codex/redact-export-header-identities` replaces the stored identifier with a file-local label. The default header keeps known platform labels and three-part numeric collector versions. Other values are unknown. The numeric timing, source provenance and sensitive-header contract are preserved. See [recording redaction rules](docs/RECORDING_REPLAY.md#integrity-and-interpretation).

Local Windows verification passed 128 ordinary Rust tests, three native loopback checks, isolated Ctrl+C replay, 20 Python contracts, strict Clippy, formatting and documentation. The round-trip test verifies that seeded original header values stay absent from the default export and present in the sensitive export. The change builds on [coverage export PR #59](https://github.com/ameenmahmood/network-diagnostics/pull/59) at `031e34aed9755863e9811131dc76f41cb98233d4`. Next, let users verify a JSON export with the same bounded loader as offline replay before publication.

## Typed coverage fields in default exports

Branch `codex/validate-shareable-coverage-fields` projects skipped ranges, terminal coverage and storage policy into their existing typed fields. Unknown extras are removed. Invalid coverage records stop publication and leave any earlier export intact. The synthetic export test preserves a known missing slot, verifies it with strict replay and checks cleanup after an unsafe record. See [recording redaction rules](docs/RECORDING_REPLAY.md#integrity-and-interpretation).

Local Windows verification passed 128 ordinary Rust tests, three native loopback cases, isolated Ctrl+C replay, 20 Python contracts, strict Clippy, formatting and documentation. This builds on [event redaction PR #58](https://github.com/ameenmahmood/network-diagnostics/pull/58) at verified remote head `8fd5572922a1e787a47cb786486c7aeab797b21e`. Next, check identifying header values and provide a way to verify an export before publication.

## Restrict free text in default event exports

Branch `codex/project-redacted-event-fields` gives clock anchors, capability data, route notifications and provisional anomalies explicit shareable payloads. It keeps recognized labels, numeric fields and valid references. Unrecognized details get a fixed redaction label or generic marker. The sensitive export keeps the stored data. See [recording redaction rules](docs/RECORDING_REPLAY.md#integrity-and-interpretation).

The synthetic legacy export fixture verifies both the default and sensitive paths using a canary in unexpected fields. Strict replay accepts the default export. Local Windows verification passed 127 ordinary Rust tests, three native loopback checks, isolated Ctrl+C replay, 20 Python contracts, strict Clippy, formatting and documentation. [Route availability PR #57](https://github.com/ameenmahmood/network-diagnostics/pull/57) merged as `0388b41578a7e4093747048f9872e6e23d816866`. Next, validate the coverage and policy fields shared in default exports.

## Preserve unknown route availability in redacted exports

Branch `codex/preserve-unknown-export-route` preserves the distinction between absent route details and an explicit unavailable route. Default export only emits a boolean claim when it can read the source details. Invalid references become generic markers, and strict replay reports unknown availability with the elapsed event time when a valid reference lacks details. See [recorded route coverage](docs/RECORDING_REPLAY.md#recorded-route-coverage).

Local Windows verification passed 126 ordinary Rust tests, three native loopback checks, isolated Ctrl+C replay, 20 Python contracts, strict Clippy, formatting and documentation. The working change builds on `5dcb759b1c4ece97d171aa9b0e80deb76109c9fa`, where [Rust and advisory checks](https://github.com/ameenmahmood/network-diagnostics/actions/runs/49730328818) and [documentation](https://github.com/ameenmahmood/network-diagnostics/actions/runs/49730328966) passed after merge. The new export regression uses only synthetic legacy and malformed data. Next, check other free-text event fields against the default export privacy contract.

## Recording finalization under storage pressure

Branch `codex/test-finalization-storage-pressure` tests two persistence failures with synthetic inputs. A fake zero-byte volume reading refuses the tail and end record and still permits the interruption fallback. The reopened recording keeps the earlier row and replays with unknown coverage. An in-memory SQLite page cap returns `SQLITE_FULL` without persisting finalization data or state. See [recovery evidence](docs/RECOVERY_CORPUS.md#storage-termination-boundaries).

The focused storage suite passed 49 tests. Local verification also passed 125 ordinary Windows Rust tests, three native loopback checks, strict Clippy, formatting and documentation. The parent [process-exit recovery PR #55](https://github.com/ameenmahmood/network-diagnostics/pull/55) was pushed as `084392bd6bdc7f25c51079c4d2a7ceaa6c95d60e`, and [atomic finalization PR #54](https://github.com/ameenmahmood/network-diagnostics/pull/54) merged as `447f7902a391f9976339db0eefbb1c4240c6f366`. Physical disk-full and power-loss validation remain open.

## Recording finalization recovery evidence

Branch `codex/test-terminal-coverage-recovery` adds two termination boundaries using the owned synthetic child fixture. A stop at the uncommitted state update preserves the first batch and leaves coverage unknown after recovery. A stop after finalization preserves all observations and the completed window. Both redacted exports pass strict replay. See [storage termination boundaries](docs/RECOVERY_CORPUS.md#storage-termination-boundaries).

The focused recovery test, 124 ordinary Windows Rust tests, three native loopback checks, isolated Ctrl+C smoke, the debug build, strict Clippy and formatting passed. The tests build on [atomic finalization PR #54](https://github.com/ameenmahmood/network-diagnostics/pull/54) at `00e0b2a7fc978bb463cd9e19df20022fa9f71180`. The fixtures exercise process termination and do not simulate device power loss. Next, check the terminal fallback when the free-space guard refuses the last batch.

## Atomic recording finalization

Branch `codex/commit-terminal-coverage-atomically` commits the final observation batch, available session-end coverage and terminal state together. A synthetic SQLite state-update failure rolls back the last batch and end record while preserving an earlier batch. A retry produces a strict-replayable export. The test also checks that interruption recovery cannot overwrite a committed completion. See [storage policy](docs/STORAGE.md#implemented-phase-1-policy).

Local verification passed 123 ordinary Windows Rust tests, three native loopback checks, isolated Ctrl+C smoke, the debug build, strict Clippy, formatting and documentation. The parent [measured dispatch lag PR #53](https://github.com/ameenmahmood/network-diagnostics/pull/53) merged as `3210666986a9525accbc6de0ae19460acd7b864a`. The storage regression uses synthetic SQLite data. Next, verify recovery on both sides of the final commit using the isolated child-process harness.

## Measured late echo invocations

Branch `codex/show-observed-dispatch-lag` counts invocations at or above the collector's 100 ms lag threshold and identifies the subset without the recorded flag. The summary and replay share the calculation and keep the original observation flags. [Timing evidence](docs/RECORDING_REPLAY.md#sampling-and-per-target-coverage).

The CLI fixtures cover the exact threshold, late rejected calls, flagged and unflagged samples, and unavailable invocation timing. Local verification passed 122 ordinary Windows Rust tests, three native loopback checks, isolated Ctrl+C smoke, the debug build, strict Clippy, formatting and documentation. The parent [zero-reply classification PR #52](https://github.com/ameenmahmood/network-diagnostics/pull/52) merged as `71e50e7cbf79f67c2d02949c19d7c89f1a32aa7c`. The reviewed change `829eb44cff69c488d157c4bae22602e3613f234e` was pushed with a matching head and clean tree. Next, make final coverage and its last observations durable together.

## Zero-reply echo classification

Branch `codex/classify-zero-reply-echo-errors` classifies explicit timeout and reachability results separately from zero-reply local call errors. A rejected echo still retains its invocation timestamp and native error code. [Native result contract](docs/ROUTE_SHUTDOWN.md#stop-and-ownership-contract).

The focused Windows classifier test covers buffer, permission, unknown and zero status cases. A synthetic coordinator exercise confirms route denial and echo rejection preserve distinct evidence while the healthy target continues and replay accepts the recording. Local verification passed 122 ordinary Windows Rust tests, three native loopback checks, isolated Ctrl+C smoke, the debug build, strict Clippy, formatting and documentation. The parent [scheduler gap PR #51](https://github.com/ameenmahmood/network-diagnostics/pull/51) merged as `5492a8429b6d0e382dd4bb6e3a44a1316022d7a3`. The reviewed change `384b41be37c2d0d7331f1da08e5a3280793ea400` was pushed with a matching head and clean tree. Next, surface observed dispatch lag alongside the source scheduling-impairment flag.

## Replay scheduler gap evidence

Branch `codex/show-recorded-gap-reasons` summarizes explicit skipped ranges for each target using typed reason values. It reports how many due slots each reason covers and where the longest individual range falls on the scheduled timeline. Missing terminal coverage still leaves the full expected count unknown. [Replay coverage](docs/RECORDING_REPLAY.md#sampling-and-per-target-coverage).

The synthetic CLI contract covers all three supported reasons, longest-range ties, unavailable evidence, and rejection of an unknown private-text reason. Local verification passed 121 ordinary Windows Rust tests, three native loopback checks, isolated Ctrl+C smoke, the debug build, strict Clippy, formatting and documentation. The parent [recorded route PR #50](https://github.com/ameenmahmood/network-diagnostics/pull/50) merged as `1584da00a0b54cad86dd903fd486922aa2334094`. The reviewed change `3d1b1c2e8923e006de894aa6f6252da9df40383e` was pushed with a matching head and clean tree. Next, verify how the live collector classifies an echo API failure with zero replies.

## Recorded route coverage

Branch `codex/show-redacted-route-evidence` adds a bounded row per observed target and route epoch. Replay reports the earliest elapsed route report time and the available, unavailable, conflicting or unknown source claim. It excludes route identities. Sensitive legacy events with missing route details stay unknown. [Replay contract](docs/RECORDING_REPLAY.md#recorded-route-coverage).

The same test exercises redacted and sensitive recordings, absence, contradictory claims and route identity canaries. Local checks passed 121 ordinary Windows Rust tests, three native loopback checks, the isolated Ctrl+C smoke, debug and release builds, strict Clippy, formatting and documentation. The release resource harness passed all 38 child contracts after the report was streamlined to fit the existing dense output limit. The parent [clock coverage PR #49](https://github.com/ameenmahmood/network-diagnostics/pull/49) merged as `e9e6e82cc51f42b5f0ebbd21ea44302fce640a34`. The reviewed change `df45e9d0251018115dde6479707d9967d4975551` was pushed with a matching head and clean tree. Next, report the reasons behind explicit scheduler gaps.

## Recorded clock anchor coverage

Branch `codex/show-clock-anchor-evidence` carries the observed segment IDs, relative anchor bounds and maximum reported uncertainty through recording validation into replay. Segments without anchors retain explicit unknown values. Anchors without probe observations are counted without adding report rows. [Replay contract](docs/RECORDING_REPLAY.md#recorded-clock-anchor-coverage).

The targeted CLI fixture verifies multiple anchors in one segment, one segment with no anchor, one anchor without observations, and omission of UTC and reason canaries. Local checks passed 120 ordinary Windows Rust tests, three native loopback checks, isolated Ctrl+C smoke, the debug build, strict Clippy, formatting and documentation. The parent [paired timing PR #48](https://github.com/ameenmahmood/network-diagnostics/pull/48) merged as `d99639c9e001c02e3e693d5c89f506dfc1d24a2c`. The reviewed anchor change `c66406e12a1051a3d15ea68adc631c52c5da2fbb` was pushed with a matching remote head and clean tree. Next, retain the corresponding redacted route evidence for replay groups.

## Paired echo invocation timing

Branch `codex/show-paired-dispatch-separation` reports p95 separation between two recorded echo API invocations. It evaluates all eligible slots and the subset where both observations timed out. An empty population produces null. [Replay timing contract](docs/RECORDING_REPLAY.md#paired-icmp-timeout-evidence).

The CLI fixture exercises unequal dispatch times in both directions, a separate joint-timeout percentile, excluded clock and scheduling rows, and unavailable pair timing. Local checks passed 119 ordinary Windows Rust tests, three native loopback checks, isolated Ctrl+C smoke, the debug build, strict Clippy, formatting and documentation. The verified parent [joint timeout streak PR #47](https://github.com/ameenmahmood/network-diagnostics/pull/47) merged as `911a6234b68d89bfe21a8567ff17eea7ca188a7c`. The reviewed change `723a9985464e7e756ca605118dac9b8f80d74ba7` was pushed with a matching head and clean tree. Next, expose redacted clock anchor coverage alongside the segment IDs.

## Joint timeout streak timing

Branch `codex/locate-joint-timeout-streaks` reports the longest run of consecutive paired timeouts with its first and last due times. Gaps, ineligible samples, path changes and clock boundaries break consecutive runs. [Replay evidence](docs/RECORDING_REPLAY.md#paired-icmp-timeout-evidence).

The local suite passed 119 ordinary Windows Rust tests, three native loopback checks, isolated Ctrl+C smoke, the debug build, strict Clippy, formatting and documentation. Tests verify the first longest run, both timeline bounds, path and clock resets and unavailable evidence. The parent [exclusion coverage PR #46](https://github.com/ameenmahmood/network-diagnostics/pull/46) tracks its hosted verification. Live route variation, suspend and long-run checks remain open.

## Paired timeout slot exclusions

Branch `codex/explain-excluded-timeout-slots` counts the reasons recorded slots cannot contribute to paired timeout outcomes. Slots with no observation on either target remain unknown without a reconciled end window. [Replay fields](docs/RECORDING_REPLAY.md#paired-icmp-timeout-evidence).

The targeted CLI fixture verifies one-sided observations, both missing, clock mismatches, scheduling impairment and other outcomes. It checks each pair with unknown and reconciled end coverage. The local suite passed 118 ordinary Windows Rust tests, three native loopback checks, isolated Ctrl+C smoke, the debug build, strict Clippy, formatting and documentation.

The reviewed change `5ad43a69496af05c9ce986ef45f8bc6480d02c20` was pushed to the verified origin with a matching head and a clean tree. The parent [paired timeout PR #45](https://github.com/ameenmahmood/network-diagnostics/pull/45) and the branch PR track hosted checks. Next, locate the longest sequence of jointly observed ICMP timeouts.

## Paired ICMP timeout evidence in replay

Branch `codex/compare-recorded-target-timeouts` compares recorded replies and timeouts at matching scheduled slots for every configured target pair. Only replies and timeouts without a scheduling impairment flag in the same clock segment contribute. Pairs without joint eligible observations show unknown outcome counts. [Replay contract](docs/RECORDING_REPLAY.md#paired-icmp-timeout-evidence).

Local verification passed 118 ordinary Windows Rust tests, three native loopback checks, isolated Ctrl+C smoke, the debug build, strict Clippy, formatting and documentation. The synthetic CLI case covers both timeout directions, joint timeouts, missing rows, clock mismatches, excluded impairment and unreachable outcomes, and a target with no observations.

The parent [established-baseline coverage PR #44](https://github.com/ameenmahmood/network-diagnostics/pull/44) merged as `155edfb2b59d2c9f16b51953097aa0ef44239aae`. The reviewed change `fe7119cc51943fdd3b12639931018b626f657ac8` was pushed with a matching remote head and a clean tree. The branch PR tracks hosted checks. Next, show why recorded slots were excluded from a pair.

## Established-baseline reply coverage

Branch `codex/report-established-spike-exposure` counts the replies evaluated against an established spike threshold in local summary and replay. It distinguishes a clean warmed baseline from a group that stopped recording during warm-up. The live anomaly event format stays stable. [Replay evidence](docs/RECORDING_REPLAY.md#replay-latency-spike-evidence).

Local verification passed 117 ordinary Windows Rust tests, three native loopback checks, isolated Ctrl+C smoke, the debug build, strict Clippy, formatting and documentation. The shared replay and stored fixture verifies both warmed and warm-up-only counts.

The reviewed change `6210c9b31a8706840a60c2e8b78ebce8bcd32da8` was pushed with a matching remote head and a clean tree. The parent [threshold reuse PR #43](https://github.com/ameenmahmood/network-diagnostics/pull/43) and the branch PR track hosted checks. Native suspend, route variation and long-running observer effects remain Phase 1 gates.

## Reuse unchanged spike thresholds

Branch `codex/reuse-identical-spike-thresholds` reuses a warmed threshold while the baseline RTT values stay identical. Expiry, new values and path or clock changes refresh it. The chronological timestamps still advance on equal replacements. [Detector policy](docs/TELEMETRY_SPEC.md#initial-anomaly-policy).

Ten detector tests, 117 ordinary Windows Rust tests, three native loopback checks, isolated Ctrl+C smoke, debug and release builds, strict Clippy, formatting and documentation passed. Sixteen matched release replays kept output byte-identical for each fixture. CPU dropped in the periodic comparison and the varied comparison overlapped. [Measurements](docs/RESOURCE_MEASUREMENTS.md#offline-latency-spike-analysis).

The parent [crossing clusters PR #42](https://github.com/ameenmahmood/network-diagnostics/pull/42) merged as `f348a7ad2a68f14c83883b16a0be5138c4cd90fa`. The reviewed change `7feb6421403918d38f979b8ebc48456b214f4de4` was pushed with a matching remote head and a clean tree. The branch PR tracks hosted checks. Next, expose how many eligible replies were evaluated against an established baseline.

## Offline spike crossing clusters

Branch `codex/group-offline-spike-crossings` groups consecutive offline spike crossings within three seconds while recovery is pending. The reports keep a cluster count and the largest observed cluster only. Its completion-time bounds describe the observed crossings. Live episode updates remain open. [Replay contract](docs/RECORDING_REPLAY.md#replay-latency-spike-evidence).

Local verification passed 116 ordinary Windows Rust tests, three native loopback checks, isolated Ctrl+C smoke, debug and release builds, strict Clippy, formatting and documentation. Tests cover the three-second boundary, filtered rows, recovery and equal-length ties, with output checks through both CLI entry points. The 4,096-group dense synthetic replay produced 7,583,801 output bytes and left its input and absent runtime directory intact.

The parent [late completion fix PR #41](https://github.com/ameenmahmood/network-diagnostics/pull/41) merged as `600cbe831b51daebb172a4919d9d9f6c6f671ec8`. The reviewed change `e3c13fd7614a4c2837f81254275148a9843bc307` was pushed with a matching remote head and clean working tree. The branch PR tracks hosted checks. Next, investigate repeated threshold work measured on long offline recordings.

## Preserve the live baseline after late completions

Branch `codex/preserve-live-baseline-on-late-probe` prevents an old route or clock segment from replacing the live detector's newer baseline. Timeout and scheduling evidence remains available for old completions. The observation is still recorded on its original path. [Anomaly policy](docs/TELEMETRY_SPEC.md#initial-anomaly-policy).

The regression observed a false provisional spike before the fix, then passed for both route and clock transitions. Eight focused detector tests, 115 ordinary Windows Rust tests, three native loopback checks, isolated Ctrl+C smoke, the debug build, strict Clippy, formatting and documentation passed.

The reviewed fix `0c0db371665810fcecd2b7b94cbced6da604b363` was pushed with a matching remote head and a clean tree. The parent [local spike evidence PR #40](https://github.com/ameenmahmood/network-diagnostics/pull/40) and the branch PR track hosted checks. Next, coalesce nearby spike crossings for offline summaries.

## Latency spike evidence in local summaries

Branch `codex/show-local-latency-spikes` shares the offline detector summary between local summaries and replay. Each stored path and clock group lists eligible replies, provisional and established-baseline crossings, and a peak example with its threshold and elapsed completion time. Groups without eligible replies show unavailable evidence. [CLI output](docs/DEVELOPMENT.md#storage-export-and-privacy).

Local verification passed 114 ordinary Windows Rust tests, three native loopback checks, the isolated Ctrl+C smoke, debug build, strict Clippy, formatting and documentation. The same synthetic observations are exported to replay and written to an isolated database to verify parity across both normal CLI entry points.

The parent [offline spike evidence PR #39](https://github.com/ameenmahmood/network-diagnostics/pull/39) merged as `116bd741900cce717f3d2f380e4bb378a14d55c9`. The reviewed local summary change `05a85808a8169e2b4758c954f20d596868816885` was pushed with a matching remote head and a clean tree. The branch PR tracks hosted checks. Next, verify the live detector when an old route or clock segment returns a late completion.

## Recomputed latency spike evidence in replay

Branch `codex/replay-latency-spike-evidence` uses the shared detector in completion order for each target, clock segment and route epoch. The replay report counts provisional and baseline threshold crossings and includes one peak example with its applied threshold. Groups without eligible replies report unknown spike evidence. [Replay fields](docs/RECORDING_REPLAY.md#replay-latency-spike-evidence).

Local verification passed 114 ordinary Windows Rust tests, three native loopback checks, isolated Ctrl+C smoke, debug and release builds, strict Clippy, formatting and documentation. The shuffled fixture covers warm-up, completion ordering, impaired replies, path resets and unknown evidence. Eight isolated synthetic release runs preserved existing report fields. The long fixture took 344–347 ms with spike analysis enabled. [Resource measurements](docs/RESOURCE_MEASUREMENTS.md#offline-latency-spike-analysis).

The parent [threshold calculation PR #38](https://github.com/ameenmahmood/network-diagnostics/pull/38) merged as `b1f714c6313a6dc96b780507055c79860b1bbd77`. The reviewed replay change `6f3b288975bf7ef69068faee7416fd8ebcdf1eec` was pushed with a matching remote head and clean tree. The branch PR tracks hosted checks. Next, surface the independently recomputed evidence in local summaries.

## Bounded spike threshold calculation

Branch `codex/bound-detector-median-work` computes the median and median absolute deviation using exact selection in one fixed-size buffer. The detector retains its chronological history and threshold policy. The new regression compares both medians against full sorting for all 181 warmed baseline sizes. [Threshold policy](docs/TELEMETRY_SPEC.md#initial-anomaly-policy).

Seven focused detector tests and 113 ordinary Windows Rust tests passed. Native loopback, isolated Ctrl+C, the debug build, strict Clippy and formatting also passed. The comparison checks arithmetic equivalence. End-to-end resource effects remain unmeasured.

The baseline [replay reconciliation PR #37](https://github.com/ameenmahmood/network-diagnostics/pull/37) merged as `14d83f32e5868ffa234532df998accea3dab9775`. Its Windows, Linux, documentation and dependency checks passed. Next, use the detector in offline replay with a versioned, bounded spike summary.

The reviewed detector change `5202af93e480970f22ccbcfafcfecdeb42024384` was pushed to the verified origin with a matching head and a clean tree. The branch PR tracks hosted checks and merge state.

## Replay coverage reconciliation on sorted slices

Branch `codex/reconcile-coverage-on-slices` reconciles terminal coverage directly from the normalized observation and skipped-range slices. Each target uses its own slices, including empty targets. This removes the temporary observation reference list and preserves the per-target horizon and overlap checks in the [recording contract](docs/RECORDING_REPLAY.md#integrity-and-interpretation).

Local verification passed 112 ordinary Windows Rust tests, three native loopback checks, isolated Ctrl+C smoke, the debug build, strict Clippy, formatting and documentation. The multi-target CLI regression covers observed slots, an empty target with gaps, and rejection of a gap overlapping the later target's observation.

The reviewed replay change `06ac818889a333557e85bfcbf29c22b861794b31` was pushed to the verified origin with a matching head and clean working tree. The parent [timeout streak timeline PR #36](https://github.com/ameenmahmood/network-diagnostics/pull/36) and this branch track hosted checks. Phase 1 still needs live route and suspend validation under authorized conditions.

## Timeout streak timeline

Branch `codex/locate-timeout-streaks` shows the first and last scheduled due times for the longest timeout streak in each raw and filtered view. Ties retain the earliest streak. Missing and zero-length streaks have no window. These times locate observed slots on the session timeline. Actual application outage duration remains unknown. [Replay report fields](docs/RECORDING_REPLAY.md#sampling-and-per-target-coverage).

Local verification passed 112 ordinary Windows Rust tests, three native loopback checks, isolated Ctrl+C smoke, the debug build, strict Clippy, formatting and documentation. The focused fixture covers late completion, equal-length ties, and absent windows. The CLI replay regression confirms the serialized elapsed times.

The parent [timeout streak PR #35](https://github.com/ameenmahmood/network-diagnostics/pull/35) merged as `8065848cc16679c9bc2e8e7ff0ec5f36aace88d2`. The reviewed timeline change `2611c00368e2045201f24dfac95c90c551f4bf61` was pushed to the verified origin with a matching head and clean tree. The branch PR tracks hosted checks. The next step is to review the allocation used during final coverage reconciliation.

## Longest observed timeout streak

Branch `codex/report-timeout-streaks` adds the longest consecutive ICMP timeout streak per target, route epoch and clock segment to the local summary and replay. Missing slots and other outcomes break streaks. The quality-filtered view also breaks at impaired observations. The metric is unavailable when the group has no eligible replies or timeouts. [Replay report contract](docs/RECORDING_REPLAY.md#sampling-and-per-target-coverage).

Local verification passed 111 ordinary Windows Rust tests, three native loopback checks, the isolated Ctrl+C smoke, the debug build, strict Clippy, formatting and documentation. Regression tests cover missing and impaired slots, boundary changes, unknown versus zero, and public CLI output. These are observed ICMP timeout slots. Application outage duration remains unknown.

The parent [replay wire lifetime PR #34](https://github.com/ameenmahmood/network-diagnostics/pull/34) merged as `a1b4b8280e75f75c0cb0ef592b9f7c7996dd3248`. The reviewed metric change `b615d55f95bf6fa67e52e582d3d20e0f6d8968cc` was pushed to the verified origin with a matching head and a clean tree. The branch PR tracks hosted checks. The next step is to locate long timeout streaks on the replay timeline.

## Replay wire data lifetime

Branch `codex/release-replay-wire-data` releases original event payloads during validation. Replay analysis retains the event count, derived coverage and gaps, and observations. Unused header text and sensitive configuration are dropped with the wire header after validation. The [recording contract](docs/RECORDING_REPLAY.md#integrity-and-interpretation) still applies.

Eight release runs on the 4,096-group fixture produced byte-identical reports and passed the existing dense replay contracts. Peak commit remained near 26 MiB. Local verification passed 110 ordinary Windows Rust tests, three native loopback checks, isolated Ctrl+C smoke, debug and release builds, strict Clippy, formatting and documentation. The next step is to make runs of consecutive observed timeouts visible in local summary and offline replay.

The reviewed change `cf8a4d86fd8a61afa720dfca9d481c6f2b36a06b` was pushed to the verified origin with a matching head and a clean tree. The parent [buffered output PR #33](https://github.com/ameenmahmood/network-diagnostics/pull/33) and the branch PR track hosted checks and merge state.

## Buffered replay output

Branch `codex/stream-replay-json` writes replay output through a fixed-size buffer. Invalid input is rejected before output begins. Output write failures produce a CLI error. The report content, indentation and trailing newline are preserved.

Eight isolated Windows release runs on the 4,096-group synthetic recording produced byte-identical 5,040,470-byte reports. Peak commit was approximately 26 MiB for both builds. The closed-pipe check, 110 ordinary Windows Rust tests, three native loopback checks, isolated Ctrl+C smoke, debug and release builds, strict Clippy, formatting and documentation passed. [Measurements and limits](docs/RESOURCE_MEASUREMENTS.md#buffered-replay-output-comparison).

The parent [observation windows PR #32](https://github.com/ameenmahmood/network-diagnostics/pull/32) merged as `549571a0f8c90180a3913eef674d41b7cf57a960`. The reviewed change `f62ce4957f30c1af258ba52c95ee2c89bf2d83e3` was pushed to the verified origin with a matching head and a clean tree. The branch PR tracks hosted checks. The next step is to review the data retained during offline replay and the memory cost of loading the recording.

## Replay observation windows

Branch `codex/scope-replay-group-timing` adds a monotonic observation window to each replay group. The first and last scheduled due times locate the recorded observations for a target, route epoch and clock segment. Latest completion is computed across all rows, including local and impaired outcomes. Group windows can overlap when an earlier observation completes late. The bounds leave exact route transition times and continuous collection unknown. [Replay report fields](docs/RECORDING_REPLAY.md#sampling-and-per-target-coverage).

Local verification passed 110 ordinary Windows Rust tests, three native loopback checks, the isolated Ctrl+C smoke, the debug build, strict Clippy, formatting and documentation. A shuffled synthetic fixture verifies an earlier scheduled row can have the latest completion, even across the next group's first due time. The existing dense shape exercises 4,096 groups. Next, stream the replay report to bound memory used during JSON output.

This branch builds on [local summary PR #31](https://github.com/ameenmahmood/network-diagnostics/pull/31), merged as `19efcb00bd2b2b8c2d146321a05c81380c50e51b`. The reviewed replay change `c0d6a82ab2bab5f2020ac2671fe70a74042f487f` was pushed to the verified origin with a matching head and a clean tree. Hosted checks and merge state are tracked on the branch PR.

## Local summary dispatch timing

Branch `codex/show-summary-dispatch-timing` shares the replay dispatch calculation with the local CLI summary. Each configured target reports the count of valid timed echo API invocations and their nearest-rank p95 lateness. Targets without timing show an unavailable p95. The summary also shows the final elapsed time for a validated stored end record. The [development guide](docs/DEVELOPMENT.md#storage-export-and-privacy) documents the output.

Local verification passed 110 ordinary Windows Rust tests, three native loopback checks, the isolated Ctrl+C smoke, the debug build, strict Clippy, formatting and documentation. Tests cover timed and empty targets, invalid and absent timing, and final elapsed time with valid and unknown coverage. The next step is to review the evidence available for offline analysis around route and clock boundaries.

The parent [UTC drift PR #30](https://github.com/ameenmahmood/network-diagnostics/pull/30) merged as `767ddef46256802316f078c0c99058757712a859`, and its main checks passed. The reviewed summary change `475471c6aaf23756252c6c37c42883e9742c53c7` was pushed with a matching remote head and a clean tree. [PR #31](https://github.com/ameenmahmood/network-diagnostics/pull/31) tracks its hosted checks and merge state.

## UTC drift against the current monotonic anchor

Branch `codex/segment-sustained-utc-drift` follows the replay timing work. `ClockTracker` now checks UTC deviation against both the last sample and the emitted anchor. A deviation greater than 100 ms starts a fresh segment. Periodic anchors renew the mapping without changing the segment. Monotonic sample times and collection-gap precedence are preserved. [Clock contract](docs/TELEMETRY_SPEC.md#clock-mapping).

Four focused clock vectors passed, covering gradual deviations in both directions, the strict boundary, a sudden reversal, periodic renewal, and the existing gap behavior. Local verification passed 109 ordinary Windows Rust tests, three native loopback integrations, the isolated Ctrl+C smoke, strict Clippy, formatting and the debug build. Actual suspend/resume remains unverified. Next, surface the shared scheduler timing calculation in local CLI summaries alongside echo RTT.

The reviewed five-file change `2e9d6f1fbc847895403e7026ae1ecaf225779e10` was pushed to the verified origin with a matching head and clean tree. The branch PR tracks checks and merge state. The parent [dispatch replay PR #29](https://github.com/ameenmahmood/network-diagnostics/pull/29) merged as `f02c49336e311b13042f65467becb37637365178`.

## Per-target dispatch timing in replay

Branch `codex/replay-dispatch-timing` follows the termination evidence merged in [PR #28](https://github.com/ameenmahmood/network-diagnostics/pull/28) as `bf7ee4bf185ad9f4200d0d56b218d8acd0528bad`. Replay adds a per-target count of timed echo API invocations and a nearest-rank p95 delay from the scheduled due time. The count can include rejected API calls and the p95 is null with no timed samples. [Replay coverage fields](docs/RECORDING_REPLAY.md#sampling-and-per-target-coverage).

Local validation passed 106 ordinary Windows Rust tests, three native loopback checks, isolated Ctrl+C smoke, the debug build, strict Clippy and formatting. Synthetic replay covers exact p95 with permuted input and a rejected API submission. The next clock step is to verify how sustained UTC deviation affects the current monotonic clock segment.

The reviewed six-file change `dffd2030eb79e0735b15cc42d05f2e192da2f5e5` was pushed to the verified origin. The remote head matched and the tree was clean. The branch PR tracks hosted checks and merge state.

## Recorded termination metadata in replay

Branch `codex/replay-termination-metadata` follows the deterministic detector corpus. Replay now includes the validated stop reason and final elapsed time when it can reconcile the recorded window. The scheduler horizon still determines the expected due slots. Legacy recordings without final coverage keep the unknown form. [Replay coverage fields](docs/RECORDING_REPLAY.md#sampling-and-per-target-coverage).

The ordinary Windows workspace suite passed with 105 tests. Three native loopback tests, the isolated Ctrl+C export/replay smoke, 20 Python helper tests, a debug build, strict Clippy, formatting and documentation also passed. Synthetic CLI cases cover duration completion, user stop, collector error and missing end metadata. The next replay step can distinguish timed echo API submissions from missed or locally unavailable measurements.

The reviewed six-file change `5a95fe2e69e2d6d59926e2b237bc553651a928af` was pushed to the verified origin with a matching remote head and clean working tree. The branch PR tracks its checks. The parent [detector PR #27](https://github.com/ameenmahmood/network-diagnostics/pull/27) merged cleanly as `47fb334294a7bd6b3a189a19bdaf80195ef12ce9`.

## Deterministic spike detector boundary coverage

Branch `codex/verify-anomaly-baseline` builds on the collector family-order audit merged in [PR #26](https://github.com/ameenmahmood/network-diagnostics/pull/26) as `673dee9c2cd4a69060467fd49ef99169047b39a2`. Five new tests in `crates/diagnostic-core/src/anomaly.rs` check warm-up and strict thresholds, nonzero MAD, three eligible recovery samples, history limits and clock-segment reset. The full detector suite includes the existing route-epoch and zero-MAD vector. No network traffic is needed for these fixtures. [Phase 1 metrics evidence](docs/PHASE_1_VALIDATION.md#acceptance-matrix).

The six focused detector tests, 105 ordinary Windows Rust tests, three native loopback checks, strict Clippy, formatting and documentation passed locally. Full episode coalescing, anomaly replay and causal attribution remain open. Next, carry the recorded termination reason and final elapsed time into offline replay.

The reviewed four-file change `9bd4abd7b91d7fce7a331d28638b56c72dbfe4c8` was pushed to the verified origin with a matching remote head and a clean working tree. The branch PR tracks hosted checks and the merge.

## Collector handle audit by address family order

Branch `codex/compare-collector-handle-order` starts from synchronized main `3650740cfe8740f2bb06d7248e0e468bdff6744b`, the [PR #25](https://github.com/ameenmahmood/network-diagnostics/pull/25) merge. Main passed [Rust and advisory CI](https://github.com/ameenmahmood/network-diagnostics/actions/runs/49450213009) and [documentation CI](https://github.com/ameenmahmood/network-diagnostics/actions/runs/49450212900).

Four fresh processes on Windows build 26300 ran the collector audit in both family orders. Each process gained two handles after its first echo and two after its second echo. Counts held through the next eight echoes. The address-family order did not change that pattern. The handle types and the link to the full recorder's later variation remain open. [Audit procedure and observations](docs/ROUTE_SHUTDOWN.md#windows-collector-handle-audit).

Local checks passed 100 ordinary Rust tests, three native loopback checks, four isolated audit runs, 20 Python helper tests, strict Clippy, formatting and documentation. The change only affects the optional audit and evidence. The next Phase 1 work can advance deterministic anomaly baseline and recovery coverage.

The reviewed five-file change `18286b2f0aa180619b715566982ad192a961bfed` was pushed to the verified public origin. The remote head matched and the working tree was clean. Final CI and merge state are tracked on the branch PR.

## Windows collector handle ownership audit

Branch `codex/audit-windows-handle-lifetimes` starts from synchronized main `9587cc42e2b702ce07cf184d8ee8ed000a11144e`, the [PR #24](https://github.com/ameenmahmood/network-diagnostics/pull/24) merge. Main passed [Rust and advisory CI](https://github.com/ameenmahmood/network-diagnostics/actions/runs/49444780501) and [documentation CI](https://github.com/ameenmahmood/network-diagnostics/actions/runs/49444780358).

On 2026-12-14, three fresh collector audit processes on Windows build 26300 with a non-admin token each showed a two-handle rise after the first measured IPv4 loopback echo and held at that level for the next three echoes. Route lookups, route-watch registration and drop, expired-deadline paths and IPv6 echo stayed at their own warmed baselines. The dedicated experiment is in `crates/collector-windows/tests/handle_ownership.rs`. The collector also now checks IPv4 event creation before assigning cleanup ownership. [Audit procedure and ownership table](docs/ROUTE_SHUTDOWN.md#windows-collector-handle-audit).

Local checks passed 100 ordinary Rust tests, three native loopback checks, the isolated Ctrl+C smoke, three handle audit runs, 20 Python helper tests, strict Clippy, formatting, a workspace debug build, documentation and the three lockfile audits against revision `e38d1f9528843c0beafa140dfd9f646e74728dec`. The event-creation failure branch was reviewed against the Windows contract. The observed two-handle step leaves the handle types, the relationship to the CLI's three-minute run and long-duration stability open. Next resource work can isolate first-use effects by reversing the family order within fresh test processes.

The reviewed seven-file change `af5e2b2333067c55705908c4f2ca7cce57ef0fc8` was pushed to the verified public origin. The remote head matched and the working tree was clean. Final hosted checks and merge state are tracked on the branch PR.

## Three-minute loopback handle-count check

Branch `codex/measure-loopback-handle-trend` starts from synchronized main `838698cb2f96d82d6c99a7c0e4d1558a9ccede26`, the [PR #23](https://github.com/ameenmahmood/network-diagnostics/pull/23) merge. Main passed [Rust and advisory CI](https://github.com/ameenmahmood/network-diagnostics/actions/runs/49440903207) and [documentation CI](https://github.com/ameenmahmood/network-diagnostics/actions/runs/49440903322).

On 2026-12-14, `tools/loopback_resource_probe.py --handle-trend` used the verified release binary on Windows build 26300. It replayed 360 replies with no missing due slots or scheduling-impaired observations. Handle samples held at 110 from seconds 30–90 and 112 in the final 30 seconds. The observed peak was 120. The new mode prints per-window sample counts and ranges, and the shared runner bounds the monitor to 210 seconds. [Run instructions and full results](docs/RESOURCE_MEASUREMENTS.md#three-minute-handle-count-check).

Local checks passed 100 ordinary Rust tests, three native loopback checks, the isolated Ctrl+C smoke, 20 Python helper tests, strict Clippy, formatting, documentation and the three lockfile audits against revision `e38d1f9528843c0beafa140dfd9f646e74728dec`. The handle-window regression covers exact boundaries and empty sample windows. Handle attribution and stability beyond this one three-minute run remain open. The next resource check can focus on the recorder's Windows handle ownership and which operation changes the count.

The reviewed seven-file change `b6b77c2aaa0d2446e121dfb4ba2d643dd2860815` was pushed to the verified public origin. The remote head matched and the working tree was clean. Final hosted checks and merge state are tracked on the branch PR.

## Order-balanced loopback resource comparison

Branch `codex/counterbalance-loopback-sampling` starts from synchronized main `8f18bc428ab7c5849e84b59d4a5d67a503f6131e`, the [PR #22](https://github.com/ameenmahmood/network-diagnostics/pull/22) merge. Main passed [Rust and advisory CI](https://github.com/ameenmahmood/network-diagnostics/actions/runs/49439050815) and [documentation CI](https://github.com/ameenmahmood/network-diagnostics/actions/runs/49439050966).

On 2026-12-14, `tools/loopback_resource_probe.py --counterbalanced` ran both orders using the same Windows build and release binary as the initial pair. All four 30-second recordings replayed with 60 replies and no gaps. Sampled-minus-control p95 dispatch delay was +1.06 ms and −1.50 ms. The child CPU differences also changed sign. Early and late handle ranges were 107–111 to 113 and 106 to 110. [Run instructions and results](docs/RESOURCE_MEASUREMENTS.md#compare-both-run-orders).

Local checks passed 100 ordinary Rust tests, three native loopback checks, the isolated Ctrl+C smoke, 19 helper tests, strict Clippy, formatting, documentation and all three lockfile audits against revision `e38d1f9528843c0beafa140dfd9f646e74728dec`. The new tests verify pair order and that missing CPU or unequal invocation coverage leaves the associated difference unavailable. The next resource check should measure handle counts over a longer bounded loopback window to see whether they stabilize. External-path overhead and the 24-hour acceptance gate remain open.

The reviewed six-file change `651775327986df0b75520b93be229f1ce97a655c` was pushed to the verified public origin. The remote head matched and the working tree was clean. Final hosted checks and merge state are tracked on the branch PR.

## Bounded loopback recorder resource measurements

Branch `codex/measure-loopback-recorder` starts from synchronized main `f8dffda315cea55a9d259c9af4cb72ba4f440a99`, the [PR #21](https://github.com/ameenmahmood/network-diagnostics/pull/21) merge. Main passed [Rust and advisory CI](https://github.com/ameenmahmood/network-diagnostics/actions/runs/49157603386) and [documentation CI](https://github.com/ameenmahmood/network-diagnostics/actions/runs/49157603432).

On 2026-12-14, `tools/loopback_resource_probe.py` ran a fixed-order control and sampled 30-second IPv4/IPv6 loopback pair using separate disposable runtimes. Both recordings replayed with 60 replies and no gaps. The sampled run reported 2.23 MiB p95 private memory after warm-up and 110 handles in both five-second comparison windows. P95 dispatch lateness was 18.24 ms and 18.47 ms, respectively. The helper reuses the query-only process counters in `tools/resource_probe.py`. [Reproduction, measurements and limits](docs/RESOURCE_MEASUREMENTS.md#short-loopback-recorder-experiment).

Local checks passed the release build, 100 ordinary Rust tests, three native loopback checks, the isolated Ctrl+C smoke, 17 helper tests, strict Clippy, formatting, documentation and three lockfile audits against advisory database revision `e38d1f9528843c0beafa140dfd9f646e74728dec`. The experimental pair has no timing threshold in CI. The next resource step is to collect bounded evidence across longer windows or repeated order-balanced comparisons. External-path overhead, causal observer effects and the 24-hour acceptance run remain open.

The reviewed eight-file change `e6666c48f55a9f474423824bd9d64c347d3b3162` was pushed to the verified public origin. The remote head matched and the working tree was clean. Final hosted checks and merge state are tracked on the branch PR.

## Isolated Windows Ctrl+C validation

Branch `codex/verify-windows-console-stop` starts from synchronized main `1f6bde6fc4ecf179bf4b37750064396b2add8b11`, the [PR #20](https://github.com/ameenmahmood/network-diagnostics/pull/20) merge. Main passed [Rust and advisory CI](https://github.com/ameenmahmood/network-diagnostics/actions/runs/49149812646) and [documentation CI](https://github.com/ameenmahmood/network-diagnostics/actions/runs/49149812704).

On 2026-12-13, five consecutive runs of `tools/windows_console_stop.py` on Windows build 26300 with a non-admin token saved a `user_stop` window with zero missing slots. They exited in 10–11 ms measured from the start of console event delivery, and all five exports passed strict replay. The helper confirms saved replies from both loopback targets before sending Ctrl+C from a detached worker in the monitor's private console. A synthetic console-membership check confirmed that an unexpected member prevents delivery. The Windows workflow now runs the same check. [Smoke check and limits](docs/ROUTE_SHUTDOWN.md#windows-ctrlc-smoke-check).

Local verification also passed the debug build, 100 ordinary Rust tests, three native loopback checks, 16 helper tests, strict Clippy, formatting, documentation and all three lockfile audits against advisory database revision `9af89d8dc6de67777f9d58b78106c8add835ea2b`. Only loopback traffic was sent and the disposable runtime was cleaned up.

The reviewed six-file change `a8780031b8c9d36adcdb83922c6dd2621ee40956` was pushed to the verified public origin. The remote head matched and the working tree was clean. Final hosted checks and merge state are tracked on the branch PR.

Next Phase 1 work can extend native permissions, cancellation and bounded resource evidence. The console check establishes normal loopback shutdown on the tested host. Native calls blocked by the OS, broader cancellation races, other console hosts and handle-soak evidence remain open.

## Native second-adapter IPv4 route comparison

Branch `codex/verify-alternate-ipv4-route` starts from synchronized main `ce5b8a71ae396c9900ddabe5b34af86f5c37c640`, the [PR #19](https://github.com/ameenmahmood/network-diagnostics/pull/19) merge. Main passed [Rust and advisory CI](https://github.com/ameenmahmood/network-diagnostics/actions/runs/49141021277) and [documentation CI](https://github.com/ameenmahmood/network-diagnostics/actions/runs/49141021292).

On 2026-12-13, the CLI and `Find-NetRoute` agreed on the source, next hop and interface index for an on-link IPv4 destination. The selected interface differed from the IPv4 default-route interface. The lookups ran with a non-admin token on Windows build 26300. The alternate case passed in Windows PowerShell and PowerShell 7. A lookup on the default adapter's on-link subnet and a lookup that selected the default route each correctly returned exit 1 when used as the alternate. The optional `-AlternateIPv4` check in `tools/compare_windows_routes.ps1` prints only flags for that address and sends no probes. [Route comparison instructions](docs/ROUTE_SHUTDOWN.md#repeat-a-non-loopback-route-comparison).

Local verification passed 100 ordinary Rust tests, three native loopback checks, 16 helper tests, strict Clippy, formatting, documentation and all three lockfile audits against advisory database revision `9af89d8dc6de67777f9d58b78106c8add835ea2b`. The default helper invocation still passes both baseline lookups, and the optional unavailable case returned exit 1 without revealing its input.

The reviewed five-file change `f58aa3a860e0035528814258668ad4ba86625933` was pushed to the verified public origin. The remote head matched and the working tree was clean. Final hosted checks and merge state are tracked on the branch PR.

Alternate IPv6 selection, split VPN and external IPv6 reachability remain open. The observed alternate IPv6 routes on this host are link-local or multicast. Next, cover an existing split-route topology if available, or advance isolated native CLI cancellation evidence within Phase 1.

## Native non-loopback route comparison

Branch `codex/verify-non-loopback-routes` starts from synchronized main `cc0cfb8357773a4d1dfcc4cb8e69d57fd1c429b0`, the [PR #18](https://github.com/ameenmahmood/network-diagnostics/pull/18) merge. Main passed [Rust and advisory CI](https://github.com/ameenmahmood/network-diagnostics/actions/runs/49139885538) and [documentation CI](https://github.com/ameenmahmood/network-diagnostics/actions/runs/49139885294).

On 2026-12-13, the Windows CLI and `Find-NetRoute` agreed on source, interface index and next hop for both IPv4 and IPv6 non-loopback lookups under a non-admin token on Windows build 26300. Both selected routes were default routes. The repeatable check in `tools/compare_windows_routes.ps1` uses two documentation destinations, sends no probes and prints only comparison results. See the [route comparison instructions](docs/ROUTE_SHUTDOWN.md#repeat-a-non-loopback-route-comparison).

Local checks passed the debug workspace build, formatting, strict Clippy, 100 ordinary Rust tests, three native loopback checks, 16 helper tests, documentation and all three lockfile audits against advisory database revision `9af89d8dc6de67777f9d58b78106c8add835ea2b`. The route helper returned exit 0 for both live lookups. Synthetic reference failure and mismatch checks each returned exit 1 with only aggregate output.

The reviewed five-file change `84ba5f92a7b8445c14c80c5ce08e5f588615885f` was pushed to the verified public origin. The remote head matched and the working tree was clean. Final CI and merge state are tracked on the branch PR.

Multi-adapter selection and split VPN routing remain open. The next native route evidence should cover distinct destination routes on a host with a suitable existing topology. External IPv6 reachability, live cancellation and soak checks retain their existing authorization boundaries.

## Native CLI loopback route discovery

Branch `codex/verify-native-route-discovery` starts from synchronized main `fef8cf9b82f35b43e5b7117913e7dedfd62e9e20`, the [PR #17](https://github.com/ameenmahmood/network-diagnostics/pull/17) merge. Main passed [Rust and advisory CI](https://github.com/ameenmahmood/network-diagnostics/actions/runs/49028851583) and [documentation CI](https://github.com/ameenmahmood/network-diagnostics/actions/runs/49028851641).

The test in `apps/cli/tests/native_smoke.rs` covers the real Windows CLI discovery path for both loopback families. It checks source selection, family-specific adapter matching, the on-link gateway result and an empty temporary runtime. The same two CLI lookups matched Windows `Find-NetRoute` for source, interface index and next hop on build 26300 with a non-admin token. Logs omit adapter identities and raw inventory. [Route validation evidence](docs/ROUTE_SHUTDOWN.md#evidence-and-limits).

Local verification passed 100 ordinary Rust tests, 16 helper tests, all three native loopback checks, strict Clippy, formatting, documentation and three dependency audits against 1,641 advisories at `9af89d8dc6de67777f9d58b78106c8add835ea2b`. The reviewed five-file change `22f928e0dde939d86312318b4bb31e7ed5d1c4f1` was pushed to the verified public origin. The remote head matched and the working tree was clean. Final CI and merge state are tracked on the branch PR. Multi-adapter lookup, split VPN and external IPv6 remain open under the existing Phase 1 review gates.

## Replay sampling and per-target coverage

Branch `codex/replay-sampling-coverage` starts from clean synchronized main `37a3615d0b50eb2508bd7c2e8543fa37e1eaa8da`, the [PR #16](https://github.com/ameenmahmood/network-diagnostics/pull/16) merge. Main passed [Windows, Linux and advisory CI](https://github.com/ameenmahmood/network-diagnostics/actions/runs/49019204155) and [documentation CI](https://github.com/ameenmahmood/network-diagnostics/actions/runs/49019204160).

Replay adds sampling settings and one coverage row per configured target. Expected slot counts remain null without a reconciled window. Observations, API submissions and slots represented by gap events are counted separately. The `icmp-summary-v2` report retains the earlier coverage and group metrics. The CLI regression covers partial recording and target-specific gaps, and the dense fixture covers complete four-target accounting. See [replay report fields](docs/RECORDING_REPLAY.md#sampling-and-per-target-coverage).

Local verification passed 100 ordinary Rust tests, 16 helper tests, both native loopback tests, strict Clippy, formatting, the release build, 36 Markdown files and three dependency audits against 1,641 advisories at `9af89d8dc6de67777f9d58b78106c8add835ea2b`. The reviewed eight-file implementation `e911c61294da36bac64745bcfe1173e4613dcde0` was pushed to the verified public origin. The remote head matched and the working tree was clean. Final CI and merge state are tracked on the branch PR. Native route and longer-run evidence remain open under the existing Phase 1 review gates.

## Summary coverage for reliability sessions

Updated 2026-12-12. The reliability-first positioning is on main through [PR #15](https://github.com/ameenmahmood/network-diagnostics/pull/15). The branch `codex/clarify-summary-coverage` starts from `870a580ade4ff2c4cc49837dc43707645a056d3a`, the positioning merge. [Baseline Rust and advisory CI](https://github.com/ameenmahmood/network-diagnostics/actions/runs/48710269982), [baseline documentation CI](https://github.com/ameenmahmood/network-diagnostics/actions/runs/48710269875).

Phase 1 `summary` now reports the stored scheduler window and planned duration alongside expected and missing due slots. The CLI, storage and recording model share a typed window check where their validation overlaps. The local summary checks one bounded final record and labels invalid or absent metadata as unknown. Replay retains independent slot reconciliation against observations and skipped ranges. The CLI regression also verifies that valid observations remain visible when coverage is unknown and that invalid stored text is omitted.

Local verification passed 99 ordinary Rust tests, 16 helper tests, both native loopback checks, strict Clippy, formatting, the release build, documentation and the three lockfile audits against 1,641 advisories at `9af89d8dc6de67777f9d58b78106c8add835ea2b`. The reviewed nine-file implementation `778c9d3d449503224ceaab2c139671249a7857e1` was pushed to the verified public origin. The remote head matched and the working tree was clean. Final CI and merge state are tracked on the branch PR. Future Phase 1 work includes native route validation and longer-run evidence under their existing review gates.

## Prior positioning handoff

Updated 2026-12-10. The owner selected individuals whose work or critical activities depend on extremely reliable internet, with professional esports players as a specialist segment, superseding broad gamer-first positioning. The intended value is to understand reliability, investigate failures and verify measured improvement. Dependable recording, explicit coverage, incident evidence, redacted support/ISP reports and follow-up comparisons lead the plan. Alerts/background modes remain planned; ICMP timeouts do not establish application packet loss, and zero-loss/uninterrupted-service guarantees are not promised.

Branch `codex/reliability-market-positioning` starts from clean synchronized main `67e72d3` — `Merge pull request #14 from ameenmahmood/codex/rehearse-runtime-rollback`. Meaningful files are AGENTS.md, README.md, ROADMAP.md, docs/PRODUCT_REQUIREMENTS.md, docs/FEASIBILITY_REPORT.md, docs/COMPETITIVE_ANALYSIS.md, docs/VALIDATION.md, docs/PHASE_1_PLAN.md, CHANGELOG.md and this status. The update records audience-specific workflows, pilot measures and conditional esports acceptance. Phase 1 remains the current implementation phase; no source, dependencies, formats, sampling defaults or collection/expense/release permissions change. The ignored nested clone remains untouched.

Local documentation checks pass for all 36 Markdown files and Git whitespace checks pass. The exact ten-file staged diff/list was reviewed; a limited added-line credential/private-key/personal-path/IPv4 scan found no matches, not a comprehensive secret-scanner guarantee. No Rust or native tests were rerun locally for this documentation-only change. Commit `2e364358bb2a19b9f356d1a27c5a84006dca5034` — `docs: focus product on internet reliability users` — was pushed successfully to the verified public origin; the remote head matched and the working tree was clean. [PR #15](https://github.com/ameenmahmood/network-diagnostics/pull/15) records final-head Windows/Linux/advisory/documentation checks and integration results under the standing merge gate. This publication note changes only the status; obtain its own final commit/merge identity from Git.

Existing implementation evidence and open Phase 1 gates below remain applicable. Next implementation work stays within those gates; later diagnostic, desktop, audience-pilot and commercial work retains its review boundaries. Earlier branch handoffs below are historical.

## Offline runtime rollback rehearsal

Branch `codex/rehearse-runtime-rollback` builds on main `38d902975b094f7f661409dd2ade3d46d6d5c0e8`. PR #13 merged the standalone backup restoration cases. Main passed [Windows, Linux and dependency CI](https://github.com/ameenmahmood/network-diagnostics/actions/runs/48692248546) and [documentation CI](https://github.com/ameenmahmood/network-diagnostics/actions/runs/48692248553).

`apps/cli/tests/replay_cli.rs` exercises staged validation, writer exclusion, the missing-path interval and directory rollback using an existing synthetic runtime. A closed snapshot serves as staging input. A dedicated test child writes a newer session in WAL. The CLI checks, exports and replays the staged data, then sees the newer WAL session and original retention after rollback. The original main file, original committed WAL and saved snapshot retain their bytes through the move. The first focused run found that SQLite can create an empty staging WAL during read-only checks. The final test distinguishes it from the original WAL containing committed frames. See [rehearsal evidence](docs/RECOVERY_CORPUS.md#offline-runtime-cutover-and-rollback-rehearsal).

Local verification passed 98 ordinary Rust tests, 16 Python helper tests, both native loopback integrations, strict Clippy, rustfmt, 36 documentation files and three advisory audits against 1,640 advisories at `b6bd079d7ce4e1ea314929f0f34728f9a4bef488`. The reviewed seven-file implementation `036188b3bd3ee549202468837e081c45de7da163` was pushed to the verified public origin. The remote head matched and the working tree was clean. Final CI and merge state are tracked on the branch PR. The rehearsal covers offline local moves with cooperative writer exclusion. Interrupted cutover, live recovery, physical storage faults, native route behavior and the broader soak gates remain open.

## Synthetic recovery and restoration

Branch `codex/verify-backup-restoration` builds on clean synchronized main `6a720808288b514b56d112f4052c93cb60236d17`, the PR #12 merge. Main passed [Windows, Linux and dependency audits](https://github.com/ameenmahmood/network-diagnostics/actions/runs/48690589564) and [documentation CI](https://github.com/ameenmahmood/network-diagnostics/actions/runs/48690589573).

Two portable tests in `crates/diagnostic-storage/src/recovery_tests.rs` rehearse restoring migration and compaction snapshots into fresh stores. They check schema, history, WAL-only committed observations, custom policy, exports, integrity, foreign keys and independent writes. The migration fixture holds a read transaction at the pre-write snapshot so session completion cannot checkpoint away the WAL-only condition. The compaction fixture saves an additional session later and verifies that it stays outside the older snapshot. The originals retain their bytes. See [restoration evidence](docs/RECOVERY_CORPUS.md#standalone-snapshot-restoration-rehearsals).

Local verification passed 97 ordinary Rust tests, 16 Python helper tests, both native loopback tests, formatting, strict Clippy, 36 Markdown files and all three advisory audits against 1,640 advisories at `b6bd079d7ce4e1ea314929f0f34728f9a4bef488`. The reviewed eight-file implementation `7d2cf66dca8578e4abff5c713a1f5912550c2fd7` was pushed to the verified public origin. The remote head matched and the working tree was clean. Final CI and merge state are recorded in the PR for this branch. Phase 1 remains open. The next storage gap is recovery from physical storage faults and restoration of an existing runtime. Native route and soak validation remain open.

## Previous Phase 1 handoff

Updated 2026-12-10. Current phase: **Phase 1 Windows network CLI; validation/hardening in progress**. Current work branch `codex/bounded-fuzz-smoke`, based on verified clean synchronized main `7ff7edb7b0981f265c56e95d7c2ea864d3ef0ac5` — `Merge pull request #11 from ameenmahmood/codex/fuzz-target-preparation`. PR #11 is merged; its reviewed/proposed/actual trees match and main's Windows/Linux/documentation/advisory checks passed. Earlier pending installation/merge statements below are historical. Obtain this handoff's own hash through Git; return to clean synchronized main after the standing merge gates pass.

## Current isolated fuzz smoke evidence

After the explicit proposed setup/run request, the owner directed proceeding on 2026-12-10. Installed nightly-2026-12-08 side-by-side, verified compiler/components and kept product Rust 1.100.1/default toolchain unchanged. Installed exact cargo-fuzz 0.13.2 source into the separate fuzz tools directory after four tool-only dependency patches resolved shipped-lock advisories. Independent tool/target/product audits now pass (1,640 advisories, no matching vulnerabilities/warnings, DB `b6bd079d7ce4e1ea314929f0f34728f9a4bef488`). Reviewed registry/source identities, license declarations/build operations and preserved LLVM exceptions/legacy NCSA/per-file notices locally; product redistribution clearance is not claimed. No OS installation/configuration or global PATH change.

Both externally materialized adapters built offline with ASan/coverage, debug/overflow checks and default MSVC main inclusion; the target lock hash stayed unchanged. Imports confirm the existing ASan runtime. Each sequential smoke reached its 10,000-execution cap before 60 seconds (3.115/1.963 seconds wall); coverage counters grew 1,329 → 1,914 and 1,463 → 2,015. No sanitizer diagnostic, warning, oracle failure, crash artifact, timeout or counter error was observed. Peak observed OS working sets 117.93/122.77 MiB, commit 175.84/174.79 MiB; final combined campaign 359,421 bytes. Raw logs/corpora/process data/binaries remain outside Git/OneDrive. These small engine-specific samples are not unique-case counts, full duration exposures, exhaustive fuzzing, fully instrumented std/native code, hardware/restore or live overhead evidence. See [protocol, exact identities and limits](docs/FUZZING.md).

Meaningful files: sequential `tools/fuzz_smoke.py`, five portable child/log/scan contracts, reviewed inert tool/target locks, path-free development-only inventory, preparation lock copying/hash contracts, CI advisory steps and affected guides/status/changelog. The production Cargo.lock/SBOM/package features/source are unchanged. Actual local checks pass: 95 ordinary Windows Rust tests, sixteen helper tests (including inventory/lock identity), both explicit native loopback/lifecycle integrations, release CLI/workspace/examples, strict Clippy/rustfmt, unchanged 56-entry/61-component production inventory, all three current advisory audits, 36-file documentation and whitespace checks. The auditor briefly reported cache-lock contention, then completed with no advisory findings; no advisory was ignored. Implementation `8822f7ec22d7130e1047ee82e0b4a7734d306570` — `test: add bounded ASan parser smoke workflow` — was reviewed, committed and pushed successfully to verified public origin/codex/bounded-fuzz-smoke; remote SHA matched and the working tree was clean. The exact nineteen-file staged diff/list was reviewed. A limited added-line credential/private-key/personal-path/IPv4 scan found no matches; this is not a comprehensive secret-scanner guarantee. [PR #12](https://github.com/ameenmahmood/network-diagnostics/pull/12) publishes this work. Initial documentation CI passes; current Windows/Linux/all-three-lock advisory and final merge results belong to that PR. This status-only publication follow-up changes no product source; obtain its own final hash through Git. Merge only after all current checks pass, verify the reviewed head/proposed/actual tree and follow main post-merge CI under standing authorization. The ignored nested clone remains untouched. No real diagnostic, external probe, network/host fault injection, continuous campaign or software release participates.

Next: complete local/hosted checks and careful integration under standing authorization, then choose the next bounded Phase 1 evidence gap. Broader fuzz exposure, native route/VPN/denial/cancellation/soak, real disk-full/power-loss and full restoration gates remain open. No Phase 2, desktop, game telemetry, cloud or release scope is started by this handoff.

## Historical preparation handoff

Updated 2026-12-09. Current phase: **Phase 1 Windows network CLI; validation/hardening in progress**. Current branch `codex/fuzz-target-preparation`, based on verified clean main `28a66c1ab65b545a26b75239e40bc735e4633c6b` — `test: cover dense replay shapes and shared backup budgets (#10)`. PR #10 is integrated; historical draft/pending statements below are superseded. Return to synchronized main after the standing merge gates pass; obtain this handoff's own hash through Git.

## Current fuzzing preparation and dependency security patch

Prepared two engine-neutral parse/replay oracles, four stable Rust contracts, two inactive engine adapters and six compact synthetic seeds per target. A standard-library Python preparer writes fresh exclusive candidate workspaces outside source/OneDrive without executing commands, installing tools or resolving fuzz dependencies. Four Python contracts cover path refusal, identity, isolation and preservation. Existing Windows/Linux CI now discovers both helper test modules. Meaningful files are `tools/fuzz_oracles.rs`, `apps/cli/tests/fuzz_oracles.rs`, `tools/fuzz_templates/`, `tools/prepare_fuzz.py`, its tests and affected guides/workflow. See [review, limits and proposed next gate](docs/FUZZING.md). Stable tests do not prove linked adapters, ASan, coverage-guided fuzzing or broad input/resource acceptance. Prepared local candidate manifests/corpora stay outside Git/OneDrive. Nightly/cargo-fuzz/libfuzzer-sys remain uninstalled/unresolved.

The fresh audit initially failed: three JSON advisories published since the prior snapshot and three yanked Serde package warnings. Patched only existing serde/serde_core/serde_derive to 1.0.230 and serde_json to 1.0.157, regenerated lockfile/path-free inventory/SBOM and added one bounded synthetic advisory regression. Reviewed four cached manifests/licenses and build-script differences; MIT/Apache license texts are unchanged. No new product packages/features, schema or version change (internal 0.1.5). See [dependency review and primary advisories](docs/DEPENDENCIES.md). Current audit passes: 1,630 advisories, zero matching vulnerabilities/no warnings, DB `94bf588e60c2b4779286058de56a44d65725d6ec` on 2026-12-09.

Actual local checks pass: 95 ordinary Windows Rust tests, ten Python helper tests, both explicit native loopback/lifecycle integrations, release CLI/workspace/example builds, strict Clippy/rustfmt, 56-entry/61-component inventory, 36-file documentation and whitespace checks. A first loopback invocation lost the Cargo `--` separator through PowerShell argument binding; the explicit argument array rerun passed. An initial new advisory regression assumed private-looking keys become ordinary objects; corrected it to the advisory's bounded nested-recursion rejection contract and reran successfully. No failed run is counted as passing. Implementation `49fec578b2bb37d418fc2f47c68f7c5b417af802` — `fix: patch JSON advisories and prepare bounded fuzz targets` — was committed and pushed successfully to verified public origin/codex/fuzz-target-preparation; the remote SHA matched and the working tree was clean. The exact 27-file staged diff/list was reviewed. A limited added-line credential/private-key/personal-path scan found zero matches; the only IPv4 literal is reserved synthetic 192.0.2.1. This is not a comprehensive secret-scanner guarantee. [PR #11](https://github.com/ameenmahmood/network-diagnostics/pull/11) publishes the implementation. Implementation [Windows/Linux/advisory checks pass](https://github.com/ameenmahmood/network-diagnostics/actions/runs/48441576236), including both native integrations and all helper contracts; [documentation passes](https://github.com/ameenmahmood/network-diagnostics/actions/runs/48441576313). This documentation-only publication follow-up changes no product source; obtain its own final hash and current CI/merge outcome through Git and the PR. Merge only after every current required job passes, verify exact head/merge-tree identity and main post-merge checks under the standing authorization. No external probes, real diagnostics/backups, host fault injection, fuzz engine installation/execution or OS changes participated. The ignored nested clone remains untouched.

Next gated task: owner approval for an isolated dated nightly/cargo-fuzz setup, actual transitive license/advisory reconciliation and two sequential 60-second ASan smoke runs, with input/RSS/time/storage limits and a checked outer watchdog. Installation remains an explicit AGENTS.md approval boundary despite standing push/merge authorization. No broader campaign, Phase 2, desktop, game telemetry, cloud or release is approved by this handoff.

## Historical evidence

Updated 2026-12-06. Current phase: **Phase 1 Windows network CLI; validation/hardening in progress**. Stable base is `main`; this work uses `codex/dense-replay-backup-budgets` from verified main `e476f1f3351ac94236d5d27e5246cecc799f23f8` — `docs: record verified main integration and merge policy (#9)`. Return to a clean synchronized main at delivery; obtain this handoff's own final commit/merge hash through Git. Standing authorization covers tested pushes and careful ready-PR merges within approved Phase 1 scope.


## Current dense replay and backup-budget evidence

The fixed streaming `dense_paths_events_v1` fixture is shared by portable integration tests and the explicit release fixture generator: 16,384 observations, four targets/clock segments, 4,096 groups and 65,536 events. Two tests verify exact-limit acceptance, independent raw/filtered metric expectations, jitter gaps, order invariance/privacy and three group/event/order rejection cases. Two synthetic inventory tests calibrate a shared callback allowance and distinguish passed/interrupted/deferred copies, preserve bytes, verify independent later checks and retain incomplete/unrecognized reasons/accounting. A private helper accepts the existing budget; injection controls compile only in tests. Production defaults, accepted formats, DB/export schemas, dependencies and internal 0.1.5 remain unchanged.

The explicit offline resource harness v2 passed all 38 child contracts with unchanged input hashes, absent boundary/dense runtime directories and no counter errors. Dense input is 10,531,428 bytes; three CLI processes measured 80–95 ms wall, 62.5 ms CPU, maximum observed peak working set 23.19 MiB, peak commit 25.98 MiB and sampled private bytes 24.15 MiB. Raw generated data/process measurements remain outside Git/OneDrive. These are chosen synthetic cases and one-machine samples, not coverage-guided fuzzing, hardware/restore evidence, all payload combinations, live monitoring overhead or a general resource guarantee. See docs/RESOURCE_MEASUREMENTS.md and docs/STORAGE_CHECKS.md.

Fresh local verification passes: 90 ordinary Windows Rust tests, six Python helper tests, both native loopback/lifecycle integrations, release CLI/example builds, strict Clippy/rustfmt, unchanged 56-entry/61-component source inventory, current audit (1,617 advisories; zero matching vulnerabilities/no warnings; DB 7720381ba9643c278c87f0a39c94c5e129d1522d, 2026-12-06) and 35-file documentation checks. Meaningful files are the shared streaming fixture, portable shape tests, release fixture/measurement harness, private inventory budget extraction/test controls, two storage regressions and affected guides/status/changelog. The exact fifteen-file staged implementation diff/list was reviewed. A limited added-line credential/private-key/personal-path/IPv4 scan found zero matches; this is not a comprehensive secret-scanner guarantee. Only source, synthetic tools and aggregate documentation are staged. Implementation `dfafb29c1c26f44ac9e1f734672eb2a3f4bd039d` — `test: cover dense replay shapes and shared backup budgets` — was committed and pushed successfully to verified public `origin/codex/dense-replay-backup-budgets`; remote SHA matched and the working tree was clean. Published through [PR #10](https://github.com/ameenmahmood/network-diagnostics/pull/10). Current hosted Windows/Linux/documentation/advisory results and the final merge outcome belong to that PR; merge only after every current check passes, verify head/tree identity, and verify main afterward under the standing authorization. This docs-only publication follow-up changes no product source; obtain its own final hash/merge/check state through Git and the PR. No external probes, real diagnostics/backups, host fault injection, installation, OS change or unrelated user files participate; the ignored nested clone stays untouched.

## Current merge authorization and integration result

The owner authorized autonomous tested pushes and careful merges into main on 2026-12-05, explicitly requiring double-checking and passing tests. This supersedes the historical per-merge approval wording below; all other scope/security/privacy/expense/release boundaries remain. AGENTS.md, CONTRIBUTING.md and product requirements record the standing gate. No outstanding review requests, review findings or unresolved threads were present on PRs #3–#8 when inspected.

PRs [#3](https://github.com/ameenmahmood/network-diagnostics/pull/3)–[#8](https://github.com/ameenmahmood/network-diagnostics/pull/8) are merged into main: offline replay, route/shutdown hardening, free-space/backup safeguards, recovery/parser corpus, read-only storage checks, and resource measurements/replay allocation correction. PR #8 was the combined integration; GitHub also marked ancestor PRs #3–#7 merged. All 17 original source/documentation commits remain in history, plus the merge commit. No force push, history rewriting, branch deletion, repository-protection bypass or settings change was used.

Tested candidate `81270dc683dd5cf6fc4da3bc27ab716c7772d1a7`, GitHub's proposed merge, and actual main integration `ee65717` have identical tree `dec603ba5d35c1fc2d3186f51bb953049e228626`. Each included PR head is reachable from main. [Candidate Windows/Linux/advisory checks passed](https://github.com/ameenmahmood/network-diagnostics/actions/runs/47576505954); [candidate documentation passed](https://github.com/ameenmahmood/network-diagnostics/actions/runs/47576506037). The earlier partially cancelled replay check was refreshed in a [successful full run](https://github.com/ameenmahmood/network-diagnostics/actions/runs/47576283338). Main's [post-merge Windows/Linux/advisory checks passed](https://github.com/ameenmahmood/network-diagnostics/actions/runs/47576774584), including native Windows loopback/lifecycle and Python helper contracts; [main documentation passed](https://github.com/ameenmahmood/network-diagnostics/actions/runs/47576774564). No open PRs remained after the six-PR integration.

Fresh local checks passed for all 86 ordinary Windows Rust tests, six Python harness tests, two explicit native loopback integrations, strict Clippy/rustfmt, release build and unchanged 56-entry/61-component inventory; documentation covers 35 Markdown files. Reviewed integration scope includes the exact 61-file combined scope/list, native worker/FFI lifetime changes, pruning/read preflights, bounded parser and dependency/feature diff. A limited added-line scan found no credential/private-key/personal-path patterns; 56 IPv4 occurrences are synthetic loopback/documentation inputs plus four unspecified-address and one multicast rejection fixture, not real diagnostics. This is not a comprehensive secret scan. No runtime data, raw process samples, unrelated files or build artifacts were published; the ignored nested clone remains untouched. Local main fast-forwarded safely to the verified remote integration and was clean before this docs-only follow-up. This is not a software release or completion of Phase 1 acceptance. Historical draft/unmerged statements below describe earlier handoffs and are superseded by this result.

## Completed foundation

Workspace/root and duplicate clone inspection; Git/remote/tool inventory; current primary-source feasibility and competitor research; all 26 requested report topics; architecture/model/storage/rule/security specifications; proposed ADRs, phased acceptance/validation strategy and agent continuity guidance. Root ignore/line-ending conventions and documentation checking/CI are included.

Implemented: pinned Rust workspace; Windows interface/gateway and destination-specific route discovery; independent rate/concurrency-bounded IPv4/IPv6 ICMP; timing/quality/status model; clock segments, statistics and provisional spike flags; SQLite sessions, batching, recovery, history and JSON/CSV export with default identity redaction. Internal 0.1.1 adds persisted retention/quota, backed-up schema v2 migration, bounded resumable expiry/reclamation, explicit idle legacy rebuild and unified writer locking/read-only queries. See [development](docs/DEVELOPMENT.md) and [acceptance evidence](docs/PHASE_1_VALIDATION.md).

Internal 0.1.2 adds bounded strict JSON loading into read-only offline summary replay, independently reconciled scheduler coverage, explicit replay/source-claim provenance, and redacted/sensitive export round trips. Default export now removes capability-error reasons and replaces unknown event payloads with redacted markers. See [recording format/limits](docs/RECORDING_REPLAY.md). No persisted import catalog or anomaly/rule replay yet.

Internal 0.1.3 adds bounded independent route workers, route-result validation/epochs, compressed pending-lookup gaps and a concurrent invocation gate. Stop/queue/fatal-error paths drain owned work. IPv6 now uses synchronous echo on its independent worker because the async API ignores Timeout. Known invocation timestamps survive exceptional post-submission errors. See [route/shutdown evidence and limits](docs/ROUTE_SHUTDOWN.md).

Internal 0.1.4 adds Windows caller-available volume-space checks behind a portable provider and explicit bounded backup inventory/pruning. Low or unavailable space refuses guarded collection/backups/rebuild; smaller bounded reclamation and small recovery/settings writes preserve recovery options. Pruning previews by default, requires explicit apply, protects recent healthy copies and retains unknown/incomplete/corrupt/unchecked files. No schema bump, background pruning or real-user backup deletion. See [implemented storage behavior and limits](docs/STORAGE.md).

The 2026-12-05 [synthetic recovery and recording corpus v1](docs/RECOVERY_CORPUS.md) extends internal 0.1.4 with test-only evidence: four controlled child-termination boundaries, five damaged/versioned main-file cases and six-seed recording mutation/replay checks. Production parser/storage behavior, schemas, package versions and dependencies are unchanged. This does not close the hardware recovery or coverage-guided fuzzing gates.

Internal 0.1.5 adds [bounded read-only storage validation](docs/STORAGE_CHECKS.md), explicit status/reason/code reports, independent backup listing with a missing/damaged main DB and shared schema/policy/FK preflight before pruning. Corruption, inconsistency, unsupported data, unavailable reads and incomplete/budget-limited checks are distinct. No automatic repair, DB/export schema change or third-party dependency/feature change.

The [synthetic resource experiment](docs/RESOURCE_MEASUREMENTS.md) measures larger main/backup reads and replay with the existing release CLI. Exact/over-64-MiB input exposed speculative allocation; capped fallible input-buffer growth and a separate overflow byte reduce the observed boundary peak commit from about 194 MiB to 98 MiB. Formats, internal version 0.1.5, schemas and dependencies are unchanged. This remains limited one-machine evidence, not monitoring/game/soak acceptance.

Not implemented: full Phase 1 acceptance/hardening, desktop/installer, synchronized system/game collectors, causal rule engine, full flight recorder, cloud/AI or Linux collectors. No confirmed root-cause diagnosis. The approved gateway/public-target run ended with partial coverage after a long collection pause (1,678 observations per target in the planned 1,800-slot window). Its detailed measurements and 159 self-resource samples remain local outside Git/OneDrive. It is not a completed uninterrupted 30-minute acceptance run. No stress, capture, driver/VPN/security changes or disruptive tests.

## Owner decisions and authority

Owner selected this root, accepted the existing public GitHub repository and approved architecture/Phase 1 on 2026-12-02. The isolated checksum-verified Rust setup was subsequently approved/executed without changing global PATH. Normal Git commits/pushes remain authorized. No final project license/public software release/deployment/disruptive diagnostics authorized. The 30-minute live run does not authorize indefinite/24-hour external monitoring. Existing ignored nested clone remains untouched.

On 2026-12-03 the owner explicitly accepted all then-open PRs; foundation #1 and CLI/storage #2 were merged in dependency order. That approval applied to those PRs, not permanent automatic merging of future review-required work. Phase 1 acceptance evidence gaps remain open.

## Original foundation Git outcome

Local checks passed: all 28 Markdown files passed UTF-8/newline/whitespace/fence/relative-link checks; checker positive/negative temporary fixtures passed; all 26 required report sections were confirmed; Git whitespace checks passed; ignore rules excluded the old clone, credentials, runtime DBs/captures and generated output. A limited pattern scan found no likely credential/private-key/IP-address patterns in the proposed files; this is not a secret-scanner security guarantee. External URL availability and heading fragments are outside the checker scope.

Foundation commit: `4759dd3081d561daba239dd48484cf7bf2829ac7` — `docs: establish diagnostic product architecture and project foundation` (33 files). Successfully pushed and remote SHA verified on `origin/codex/architecture-foundation`. [Hosted documentation CI passed for that commit](https://github.com/ameenmahmood/network-diagnostics/actions/runs/47019659153). [PR #1](https://github.com/ameenmahmood/network-diagnostics/pull/1) was subsequently accepted/merged by the owner on 2026-12-03.

This status-only follow-up records those verified outcomes; use `git log -1 --format=fuller` for the latest handoff commit hash. The working tree was clean after the foundation push; final handoff cleanliness/push is verified separately in the delivery message. The nested clone remained clean on main at `0b33b0a` and is ignored. No application or live diagnostic test was run. No application dependencies were installed or runtime telemetry collected.

## Current Phase 1 checks and Git outcome

90 ordinary Windows Rust tests and six resource-harness helper tests pass; both explicit native integrations pass (IPv4/IPv6 loopback and isolated actual CLI lifecycle/export/replay/crash recovery). Release build, strict Clippy/rustfmt, current audit, inventory and documentation checks pass. Ten new Windows validation tests cover typed missing/unsupported/corrupt/inconsistent/unavailable outcomes, unchanged v1/main data, policy/FK failures, cancellation/size caps, hook cleanup, code privacy, busy readers and independent backup inspection. The actual CLI regression checks JSON/exit status, absent-runtime preservation, read checks under the writer lock, and damaged/missing-main inventory. Portable CI additionally checks validation symlink refusal. Prior route/coordinator/recovery/mutation regressions remain. All new data is synthetic and temporary; no external probes, real user DB changes, ACL changes or host fault injection.

RustSec 0.23.0 audit: zero matching vulnerabilities/no warnings against DB commit `7720381ba9643c278c87f0a39c94c5e129d1522d` (1,617 advisories), checked 2026-12-05. Deterministic license inventory/source SBOM covers 56 third-party entries/61 total components; first-party versions advance to 0.1.5. No third-party dependencies, features or licenses changed for validation. These are limited evidence, not broad OS/hardware/diagnostic accuracy claims.

Prior CLI milestones, native lifecycle hardening, terminal coverage fix and storage configuration/reclamation were reviewed through [PR #2](https://github.com/ameenmahmood/network-diagnostics/pull/2), now merged into main after explicit owner acceptance. [Post-merge Windows/Linux/advisory CI passed for main 36d8c4c](https://github.com/ameenmahmood/network-diagnostics/actions/runs/47236460844); [documentation CI passed too](https://github.com/ameenmahmood/network-diagnostics/actions/runs/47236460914). The original invalid CI context was previously fixed. Main's exact tree matched the tested CLI branch and local main was fast-forwarded cleanly before this new branch.

## Blockers, risks, known bugs

- Architecture approved and toolchain working; no current setup blocker.
- Route fixtures validate processing of supplied OS results, not Windows route ranking or actual VPN/adapter behavior. Stop closes admissions/drains ownership but cannot interrupt an OS-blocked native call. Async IPv4 exceptional wait failures retain potentially referenced allocations rather than risk use-after-free; broad native races/handle soak remain open. A worker panic leaves coverage unknown.
- Full Phase 1 acceptance remains open: multi-adapter/VPN/scoped IPv6, real suspend/denial/cancellation races, real disk-full/power-loss and broader corruption recovery, persistent library import, coverage-guided parser fuzzing and large-file/long-duration validation. The new process-termination tests preserve the running OS/storage stack; the bounded mutation smoke corpus does not measure code coverage or prove parser completeness. Free-space snapshots cannot reserve space; backup checks do not prove restoration/authenticity. Linux native space collection is unsupported. See the acceptance matrix.
- Initial duration-shutdown panic and terminal missing-tail bug were fixed/tested; legacy recordings remain unchanged and coverage unknown. Storage now has bounded cleanup/configuration/rebuild coverage, but its budget is application accounting rather than a hard filesystem cap. Retained safety backups can contain expired observations and block quota recovery; they are never silently removed. Cooperative rebuild time budgets cannot interrupt OS-blocked I/O. No secure erasure claim.
- Legacy OS product label conflicts with build identity; exact edition/channel support is unresolved. See [environment inventory](docs/ENVIRONMENT.md).
- Public repository requires strict staged-data review. No final source license selected.
- OneDrive source synchronization can lock files; external build/cache/runtime paths are required in implementation.

## Next task

Prior merged storage code: `2b52227489ca0e64ee261767b12a435924ed5688` — `feat(storage): add configurable retention and resumable maintenance` — is included in main. Replay implementation `98670750ea70475b8b1ac54894cdea64a6a8883c` — `feat(replay): validate bounded recordings and recompute offline summaries` — was pushed to the verified public `origin/codex/offline-recording-replay`; remote SHA matched. [Draft PR #3](https://github.com/ameenmahmood/network-diagnostics/pull/3) is open against main and remains unmerged.

[Hosted Windows/Linux/advisory validation passed for 9867075](https://github.com/ameenmahmood/network-diagnostics/actions/runs/47238785542), including explicit Windows loopback replay; [documentation passed too](https://github.com/ameenmahmood/network-diagnostics/actions/runs/47238808155). Automatic push checks did not appear, so the existing workflows were dispatched manually without changing repository settings. The jobs endpoint intermittently returned HTTP 502; commit check records independently confirmed all four jobs successful. Local docs checks pass for 31 Markdown files. This documentation-only follow-up records the verified implementation result; use Git for its own final hash/push state.

Prior documentation-only CI [passed for d3462d4](https://github.com/ameenmahmood/network-diagnostics/actions/runs/47239474370). A subsequent complete [Windows/Linux/advisory run also passed](https://github.com/ameenmahmood/network-diagnostics/actions/runs/47240614406); another duplicate run was partially cancelled, not a code failure. PR #3 remains open and unmerged; it was not included in the owner's earlier acceptance of PRs #1/#2.

Hardening implementation `2ebc7ed6e512015375c5b7cd4e47fb81132858dd` — `fix(collector): isolate route work and drain submissions on stop` — was pushed successfully to verified public `origin/codex/route-cancellation-hardening`; remote SHA matched. [Draft PR #4](https://github.com/ameenmahmood/network-diagnostics/pull/4) is stacked on PR #3 and remains unmerged. [Hosted Windows/Linux/advisory CI passed](https://github.com/ameenmahmood/network-diagnostics/actions/runs/47387871097), including both Windows native integrations; [documentation CI passed](https://github.com/ameenmahmood/network-diagnostics/actions/runs/47387870834). All local tests/build/lint/audit/source inventory checks pass too; docs cover 32 Markdown files.

Meaningful new files are portable launch/route policy modules and fixtures, the extracted coordinator and synthetic stop/error corpus, native IPv6/pending/lifetime changes, replay gap/unknown-coverage handling, SBOM and affected guides. Working tree was clean after the implementation push; this documentation-only follow-up records verified outcomes, with its final hash/push available through Git. No unrelated changes or telemetry were staged; ignored nested clone remains untouched. Neither PR #3 nor #4 is automatically merged without new owner approval.

Storage implementation `3e2c66c9d0909d6da28389df5abf44105503089e` — `feat(storage): guard free space and add explicit backup pruning` — was pushed successfully to verified public `origin/codex/storage-space-backups`; remote SHA matched. [Draft PR #5](https://github.com/ameenmahmood/network-diagnostics/pull/5) is stacked on PR #4 and remains unmerged. Automatic [hosted Windows/Linux/advisory checks passed](https://github.com/ameenmahmood/network-diagnostics/actions/runs/47435499956), including native loopback/lifecycle and portable symlink exclusion; [documentation checks passed](https://github.com/ameenmahmood/network-diagnostics/actions/runs/47435498936). All corresponding local checks pass, including release build, 67 ordinary Windows tests, two explicit native integrations, strict lint/format, audit, inventory and 32-file documentation checks.

Meaningful files: portable space contract/status, isolated Windows volume provider, storage guard/backup inventory/pruning and synthetic regressions, CLI wiring/commands, lockfile/SBOM and affected guides. The exact 25-file staged implementation diff was reviewed; a limited added-line credential/private-key/personal-path/IP pattern scan found no matches (not a comprehensive secret-scanner guarantee). No runtime data, unrelated user changes or telemetry were staged; nested clone remains untouched. Working tree was clean after the implementation push. This documentation-only follow-up records verified outcomes; obtain its own final hash/push state through Git. PRs #3/#4/#5 remain unmerged without new owner approval.

Recovery/parser corpus implementation `00ddacf7b09accbf07909718c441e0ece1d1d779` — `test: cover storage recovery boundaries and recording mutations` — was pushed successfully to verified public `origin/codex/recovery-parser-corpus`; remote SHA matched. [Draft PR #6](https://github.com/ameenmahmood/network-diagnostics/pull/6) is stacked on PR #5 and remains unmerged. Automatic [hosted Windows/Linux/advisory checks passed](https://github.com/ameenmahmood/network-diagnostics/actions/runs/47489795632), including native Windows loopback/lifecycle and both portable corpora; [documentation checks passed](https://github.com/ameenmahmood/network-diagnostics/actions/runs/47489795607). All corresponding local tests/build/lint/format/audit/inventory/docs checks pass.

Meaningful files: storage test-only module and owned child harness, offline recording corpus, focused evidence/reproduction guide and affected status/specification documents. The exact 13-file staged diff was reviewed. A limited added-line scan found no credential/private-key/personal-path matches; its three IPv4 literals are reserved synthetic fixtures (not a comprehensive secret-scanner guarantee). No runtime artifacts or unrelated user changes were staged; nested clone remains untouched. Working tree was clean after the implementation push. This documentation-only follow-up records verified outcomes; obtain its own final hash/push through Git. PRs #3/#4/#5/#6 remain unmerged without new owner approval.

The documentation-only follow-up `e8bae6bbfa870eded27ea63b3fdefcf651ba9242` [failed its Windows rerun](https://github.com/ameenmahmood/network-diagnostics/actions/runs/47492611865): parallel replay fixtures collided on a PID/timestamp-only directory name, producing `AlreadyExists`. New storage and parser corpus cases passed in that run. Correction `d337236861d66fc160db1d27255835801ad547f5` — `test: avoid clock collisions in fixture directories` — was reviewed, committed and pushed to the same verified public branch; remote SHA matched. Its shared counter/exclusive-create allocator serves storage/export/replay/storage-CLI/native-CLI fixtures, with a deterministic identical-clock/concurrency/pre-existing-path/exhaustion regression. [Hosted Windows/Linux/advisory checks passed](https://github.com/ameenmahmood/network-diagnostics/actions/runs/47493402006), including native loopback/lifecycle, and [documentation checks passed](https://github.com/ameenmahmood/network-diagnostics/actions/runs/47493402021). Local checks pass with 75 ordinary Windows tests and two explicit native integrations, release, strict lint/format, inventory and 33 Markdown files. The corrective ten-file staged diff was reviewed with no runtime artifacts or unrelated changes; shipping behavior/dependencies remain unchanged. PR #6's description reflects the final scope/count and remains draft/unmerged. This final documentation-only update records the verified correction; use Git for its own final hash/push state.

Read-only validation implementation `6a87e23b40f92284dd3730f87557a71e5bcbf1fe` — `feat(storage): add bounded read-only validation diagnostics` — was pushed successfully to verified public `origin/codex/storage-validation`; remote SHA matched. [Draft PR #7](https://github.com/ameenmahmood/network-diagnostics/pull/7) is stacked on PR #6 and remains unmerged. Automatic [hosted Windows/Linux/advisory checks passed](https://github.com/ameenmahmood/network-diagnostics/actions/runs/47544526628), including native loopback/lifecycle, both recovery/mutation corpora and portable symlink validation; [documentation checks passed](https://github.com/ameenmahmood/network-diagnostics/actions/runs/47544526617). All corresponding local checks pass with 85 ordinary Windows tests, two explicit native integrations, release, strict lint/format, current audit, inventory and 34 Markdown files.

Meaningful files: portable validation reports/budgets, shared backup inspection/preflight, CLI command/exit handling, synthetic/unit/CLI regressions including pragma-name shadowing, internal version/lockfile/SBOM and affected guides. The exact eighteen-file staged diff was reviewed; a limited added-line credential/private-key/personal-path/IP scan found no matches (not a comprehensive secret-scanner guarantee). No runtime data or unrelated user changes were staged; nested clone remains untouched. Working tree was clean after the implementation push. This documentation-only update records verified outcomes; use Git for its own final hash/push. Review-required PRs remain unmerged without new owner approval. Check success remains limited to basic readability, not authenticity, full record validity, restoration or a hardware cause.

Final documentation commit `b290eebfe1bd1ecbfd22f51d0ddd5123b77251fb` [failed its Windows rerun](https://github.com/ameenmahmood/network-diagnostics/actions/runs/47544893446): the pre-existing panic fixture assumed that a 150 ms route-worker sleep let the coordinator observe a sibling panic before dispatching a probe. That ordering is not guaranteed. All new storage validation tests passed; Linux, advisory and documentation checks passed. The test-only correction explicitly starts prepared probe work before triggering the sibling panic, waits for the actual admission gate to close, and asserts no submission, cancelled observations, drained ownership and unknown coverage. Thirty consecutive focused runs, all 85 ordinary Windows tests, strict Clippy and formatting pass locally. Meaningful corrective files are the coordinator fixture, changelog, acceptance matrix and this status. Shipping code, dependencies and version are unchanged. Correction `2e6aebd147be10fa234c518eef6ad75bad67ae07` — `test: synchronize worker panic with admission closure` — was reviewed, committed and pushed to the same verified public branch; remote SHA matched and the working tree was clean. [Hosted Windows/Linux/advisory checks passed](https://github.com/ameenmahmood/network-diagnostics/actions/runs/47545401965), including both native integrations, and [documentation checks passed](https://github.com/ameenmahmood/network-diagnostics/actions/runs/47545401915). The exact four-file staged corrective diff was reviewed; it contains only the synthetic fixture and affected documentation. PR #7 reflects the final scope and remains draft/unmerged. This status-only follow-up records verified outcomes; obtain its own final hash/push through Git.

Synthetic resource work is based on verified parent `9fd2526` — `docs: record verified panic fixture correction` — whose final [Windows/Linux/advisory checks passed](https://github.com/ameenmahmood/network-diagnostics/actions/runs/47545645530) and [documentation passed](https://github.com/ameenmahmood/network-diagnostics/actions/runs/47545645684). Current meaningful files: bounded recording input reader/regression, explicit synthetic fixture example, Windows-only Python resource runner/helper tests, CI helper-test step, measurement guide and affected status/specification documents. The final size series checks 34 child results, preserved all generated input/copy hashes and reported no counter errors. It measures 1,024/16,384/131,072 observations, two copies per size, exact 64 MiB success and one-byte-overflow rejection. Raw data/reports stay outside Git/OneDrive; no real diagnostics, external probes or user backups were accessed. Local validation passes: 86 ordinary Rust tests, two explicit native loopback/lifecycle integrations, six Python helper tests, release CLI/example builds, strict Clippy/rustfmt, unchanged 56-entry/61-component inventory, current 1,617-advisory audit (zero matching vulnerabilities/no warnings; database 7720381ba9643c278c87f0a39c94c5e129d1522d), 35-file documentation and whitespace checks. An initial audit invocation lacked Cargo on its process PATH; the corrected process-local environment completed registry refresh and passed without warnings. No tool was installed and no global PATH changed. The exact fifteen-file staged implementation diff and file list were reviewed. A limited added-line credential/private-key/personal-path/IPv4 scan found zero matches; this is not a comprehensive secret-scanner guarantee. Only source, synthetic tools and aggregate documentation are staged; no runtime data, raw process samples, build output or unrelated files. The nested clone remains untouched. Implementation `e42989efd92b36a1c5f7ccbac64472f43a32cefe` — `fix(replay): cap input buffer growth at the byte limit` — was committed and pushed successfully to the verified public `origin/codex/synthetic-resource-measurements`; remote SHA matched and the working tree was clean. [Draft PR #8](https://github.com/ameenmahmood/network-diagnostics/pull/8) is open on PR #7 and remains unmerged. Automatic [Windows/Linux/advisory checks passed](https://github.com/ameenmahmood/network-diagnostics/actions/runs/47575070598), including the small Python helper suite and native Windows integrations; [documentation checks passed](https://github.com/ameenmahmood/network-diagnostics/actions/runs/47575070655). The full size experiment is explicit local evidence, not a CI performance threshold. This documentation-only follow-up records verified outcomes; obtain its own final hash/push state through Git. Review-required PRs remain unmerged without new owner approval.

Next: review coverage-guided parser fuzz targets/tooling, license and environment requirements before any installation. Consider deterministic input/size oracles and portable CI scope; no new toolchain, dependency, runner or installation is approved by this handoff alone. Native route/VPN/denial/cancellation/soak, real disk-full/power-loss and full restoration gates remain open. Persistent library import stays separately scoped. Obtain consent for external replacement/24-hour runs, installations or disruptive lab work. Do not start Phase 2, desktop, helpers, game tracing, stress or cloud work from this handoff alone.
