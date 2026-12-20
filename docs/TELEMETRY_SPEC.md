# Proposed telemetry contract v0

Status: accepted contract, partially implemented by the Phase 1 network model. The typed probe/session subset is in diagnostic-model; the general metric envelope and later collector contracts remain planned. Current timing uses session-relative nanoseconds plus segment IDs and UTC anchors; no opaque Instant is persisted. See DEVELOPMENT.md and PHASE_1_VALIDATION.md for actual scope.

Internal 0.1.2 loads the current exported schema v1 through [bounded offline replay](RECORDING_REPLAY.md). Replay provenance is separate from untrusted reported source provenance/state. Redacted headers retain target count/timing without invented addresses. End windows and explicit gaps are reconciled before summaries; absent legacy end metadata stays unknown. The complete manifest/metric envelope below remains design direction.

## Common observation envelope

| Field | Representation / purpose |
| --- | --- |
| schema_version, session_id, observation_id | Versioned contract and unique immutable evidence references |
| collector_id, collector_version, source_api, platform | Provenance and replay compatibility |
| sequence, entity_id | Per-collector ordering and session-local identity |
| clock_segment_id | Clock mapping valid only within this segment |
| observed_start_ns, observed_end_ns | Integer nanoseconds relative to segment origin; interval semantics |
| ingested_ns | Same clock domain after mapping; delayed ingestion remains visible |
| utc_anchor_id | Reference to wall-clock mapping; UTC is for display, not RTT ordering |
| metric_id, value, unit | Typed numeric/event value or null; no NaN/Infinity in interchange |
| status, reason_code | ok, unavailable, denied, unsupported, error, skipped, cancelled |
| quality_flags, uncertainty_ns | Clock mapping uncertainty, late scheduling, stale, incomplete, overflow, estimated |
| expected_interval_ns, collection_duration_ns | Sampling policy and observer timing |
| provenance | live, replay, synthetic; never relabel imported data as live |

Entity identity is session-local. Processes use PID plus creation time, not PID alone; adapter snapshots carry a local identifier/LUID/index and epoch rather than assuming stable indexes. Addresses, device names and process names are sensitive optional dimensions, separately redacted at export.

## Clock mapping

Use a session-owned monotonic clock for due times, intervals and ordering. Windows native integrations align to QPC. Persist frequency and original source timestamps where conversion is needed. UTC anchors contain paired monotonic and UTC observations with pairing uncertainty. Phase 1 refreshes the anchor every 60 seconds. It starts a new segment if the UTC mapping deviates by more than 100 ms since the previous sample or since the current anchor. It also starts a new segment after a detected collection gap or monotonic discontinuity. Past monotonic samples keep their elapsed times when wall time changes. [Windows timing guidance](https://learn.microsoft.com/en-us/windows/win32/sysinfo/acquiring-high-resolution-time-stamps).

The monitor schedules a wake at the nearest probe due time, one-second health boundary or stop deadline. Each scheduled wake checks the clock, with the health boundary keeping samples active during longer probe intervals. Probe due times stay anchored to the session start. Scheduler wakeups can arrive late and retain their existing gap and impairment accounting. [Tokio timer behavior](https://docs.rs/tokio/latest/tokio/time/fn.sleep_until.html).

A synthetic UTC source drives a backward jump during three scheduled coordinator probes. The stored anchor marks a new segment while the due times and API RTT values stay intact. The recording passes strict replay with complete coverage.

Create a new clock segment after suspend/resume or discontinuity; record explicit gaps. Do not assume every platform monotonic clock includes suspend time. Compare only within a valid mapped domain. ETW or wall-clock-only events retain original times and mapping uncertainty; ambiguous events cannot support fine timing claims. One-second counters represent intervals, not instantaneous spikes. First counter samples may be warm-up/unavailable.

## Probe observation

Store probe_id/sequence, target_id/role, destination/address family, selected source, interface/route_epoch, protocol, interval/timeout/payload size, scheduled_due_ns, dispatched_ns, api_completed_ns, response_status, optional api_rtt_ms, optional application_elapsed_ms, send_state, late_reply_observability, and raw native error code.

`dispatched_ns` means the collector invoked the API. It does **not** prove transmission. `send_state` is not_attempted, api_submitted, submission_failed, or transmit_observed (the last requires independent instrumentation that Phase 1 does not collect). Native asynchronous pending is not failure. Retain request/reply buffers and handles through completion/cancellation cleanup. [ICMP contract](https://learn.microsoft.com/en-us/windows/win32/api/icmpapi/nf-icmpapi-icmpsendecho2ex).

Terminal outcomes:

- reply: response reported by the API before its deadline.
- timeout: API accepted the request and reported no timely reply; physical transmission/loss remains unverified.
- unreachable: native unreachable result, distinct from timeout.
- local_error: invalid/denied/failed submission or collector error.
- skipped: no API call because budget/deadline/configuration prevented it.
- cancelled: session stopped before a conclusive response.
- target_unavailable: no route/resolution/usable capability; do not fill a gap with failures.

`late_reply_observability` is unsupported in Phase 1 unless the selected API demonstrably reports it. A callback received late is a late completion, not proof the response arrived late on the network. Never claim universal classification of unsent versus on-wire lost packets from the ICMP API.

## Method-specific statistics

Group by session, segment, route epoch, target, family and probe method. Do not pool external providers, ICMP and TCP, Wi-Fi/Ethernet, or old/new paths into one baseline.

- RTT summaries use valid successful API RTTs only: count, min, max, arithmetic mean, median and nearest-rank p95/p99 (`ceil(p*n)`, one-based). Empty set → unavailable. Display successful count/coverage; report p99 as descriptive/low-sample when n <100.
- Report `timeout_count / (reply_count + timeout_count)` as **ICMP probe timeout rate**, with numerator/denominator and quality warning. Unreachable, local_error, skipped, cancelled and target_unavailable are separate. Where transmission is unverified, do not call this measured packet loss. Any later “estimated probe loss” wording must state its denominator and limitations.
- Marked late-dispatch probes remain in raw observations; exclude them from a separate quality-filtered series, with excluded count. Never silently improve the headline by discarding failures.
- Jitter proxy: mean of `abs(RTT[i] - RTT[i-1])` over adjacent scheduled probes where both are valid replies in the same epoch, no skipped/timeout/error gap. Zero pairs → unavailable. This is successive RTT variation, not one-way RTP jitter. Store pair count.
- Throughput/counter rates use counter delta / measured interval, handle counter reset/wrap and per-core/process normalization explicitly. Phase 2 adds tested definitions.

Synthetic golden example: replies `[10, 20, timeout, 40, 50]` ms have mean/median 30 ms, nearest-rank p95 50 ms, timeout rate 1/5 =20%, and two valid adjacent jitter pairs of 10 ms each. A skipped slot is not a timeout. All replies absent → RTT/jitter unavailable, not zero.

## Initial anomaly policy

Proposed network defaults: 1 Hz per target, two-second timeout, up to two in flight per target and eight globally, initially maximum four configured targets. Token bucket ≤4 launches/second, burst ≤4; 32-byte payload. No catch-up burst. IPv4/IPv6 targets each consume a slot. These defaults are engineering starting points.

Warm up on 120 valid preceding replies from the same path; bound history to 300 samples and ten minutes. Baseline uses median and `scaled_MAD = 1.4826 * median(abs(x - median))`. Spike if RTT > max(50 ms, median + max(20 ms, 6 * scaled_MAD)). During warm-up annotate provisional events only when RTT >250 ms; neither threshold implies a game-quality guarantee. Exclude current candidate from baseline and avoid adapting immediately to a sustained incident; freeze baseline while event open.

The detector selects the middle order statistics exactly. It uses one scratch buffer of up to 300 RTTs for the median and reuses it for absolute deviations. The threshold calculation leaves the chronological history intact.

The detector retains a computed threshold across identical-value replacements in the full baseline and during recovery while the RTT values remain the same. Sample expiry, changed RTT values and a new path or clock segment invalidate it.

After the live detector observes a newer clock segment or route epoch, a late completion from an older group keeps its outcome and scheduling evidence. It has no effect on the current latency baseline or recovery state. Offline analysis can still examine its original group using recorded completion times.

Late dispatch threshold initially 100 ms: emit measurement scheduling impairment and quality-flag the associated probe. A timeout can co-occur; the cause stays ambiguous. Open a spike event on a valid threshold crossing, merge crossings separated by ≤3 seconds, close after three valid below-threshold samples. Persistent absence keeps an event open with periodic bounded updates. Timeouts produce their own events; do not turn every timeout into connectivity outage. Reset baseline after route/segment changes. Store thresholds and baseline state/version in analysis metadata.

## Manual markers, frames, and extension

Later manual markers contain time/category/user note and preserve recorder windows; use a registered hotkey without collecting other keys. Frames carry source kind (presented/displayed), swapchain/process identity, timing quality and dropped/missing frames. FPS and lows must name the calculation and frame population; do not substitute presentation for input-to-photon latency. Until integration is validated, frame metrics remain unavailable.

Future metric additions must retain stable units, support status, collection windows, quality and provenance. Derived metrics and findings reference raw IDs and analysis versions, rather than overwriting observations.
