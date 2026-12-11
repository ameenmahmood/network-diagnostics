# Phase 1 implementation plan for review

**Approved and in progress, 2026-12-02.** Scope: a Windows standard-user CLI that collects route-aware, independently scheduled network observations and exports trustworthy sessions. The first functional slice is implemented. [Actual acceptance evidence and remaining gates](PHASE_1_VALIDATION.md) distinguish completion from unverified work. This is an internal proof of concept, not the final internet reliability diagnostic MVP.

Owner positioning update, 2026-12-10: the primary audience is individuals whose work or critical activities require extremely reliable internet, with professional esports players as a specialist segment. Phase 1's measurement integrity, explicit gaps and reproducible reports support that direction. Its approved implementation scope, sampling limits and open acceptance gates remain unchanged; this update implements no alerts, continuous monitoring, application packet-loss measurement or reliability guarantee. See [current requirements](PRODUCT_REQUIREMENTS.md).

## Deliverable and scope

The internal executable supports discover, explicit-target monitor, stop/Ctrl-C, summary/export, bounded offline replay and storage settings/maintenance. See [development](DEVELOPMENT.md) for actual commands and limits. Output distinguishes live/replay/synthetic provenance, unavailable collectors, method-specific timeouts and measurement impairment. No account, cloud, GUI, FPS, automatic game detection, system tracing, packet capture, bandwidth test or OS modification.

Use the [model](TELEMETRY_SPEC.md), [storage policy](STORAGE.md) and Windows [capabilities](CAPABILITY_MATRIX.md). Phase 1 provides provisional fault-domain observations only; synchronized system evidence and causal investigations require later phases.

## Work sequence and focused commits

| Step | Concrete work | Tests and completion gate |
| --- | --- | --- |
| P1.0 toolchain | With explicit installation approval, install/verify Rust stable MSVC; confirm existing linker/SDK; pin exact toolchain, lockfile and dependency licenses; set external build output | Minimal executable build on actual Windows; no compiler success assumed from installed directories |
| P1.1 model/core | Minimal Cargo workspace, typed status/quality/time/entity model, clock interface, validated probe/session limits, bounded channels | Test clocks, missing/null values, malformed config, schema round-trip, interval units and overflow handling |
| P1.2 discovery | Windows wrappers for interfaces/route/source and route-change notifications, IPv4/IPv6 address scopes; immutable route epochs | Synthetic route fixtures plus read-only native smoke test after approval of implementation scope; absent route/gateway, multiple adapters, VPN and changed indexes |
| P1.3 probes | Event-based asynchronous IPv4 ICMP; separate IPv6 wrapper; source selection, distinct outcome/error mapping, buffer/handle lifetime and stop cleanup | Native loopback/controlled target tests, delayed/failed fake completions, timeout while other target succeeds, cancellation race and callback after stop |
| P1.4 scheduler/metrics | Absolute due times, per-target/global rate and outstanding limits, no catch-up, RTT summaries/jitter/timeout denominators, baseline/anomalies and scheduling-health events | Deterministic golden vectors, virtual time/freeze/clock jump/resume, all-loss, all-missing, sparse replies, route reset and disabled target |
| P1.5 sessions/storage | SQLite schema/migration, single batched writer, Interrupted recovery, retention/quota/health, JSON and CSV export with explicit local save/redaction | Transaction rollback, process crash, disk full, queue pressure, fresh/old/new schema handling, export round-trip and hostile input limits |
| P1.6 validation/handoff | Native smoke evidence, optional low-rate gateway + two external targets, same-path annotations, 30-minute initial run and later 24-hour soak | Actual command/version/results recorded outside repo for personal data; sanitized summaries only; no controlled fault injection on active PC without approval |

Each commit runs formatting, linting and meaningful applicable tests, updates status/docs, and is pushed normally. Windows-only integrations and portable core tests run separately in CI. Do not add several speculative crates or frontend dependencies merely to fill the proposed architecture tree.

## Destination and route rules

Discover candidate gateways from interfaces, but choose a route/source **per destination**, not the first returned adapter. Consult route table and destination-specific selection, account for IPv6 scope IDs and effective interface/route metrics, preserve VPN/compartment context, and annotate when source binding cannot prove the final path. Validate the exact GetBestRoute2/interface-constraint call pattern in prototype. [Microsoft route API](https://learn.microsoft.com/en-us/windows/win32/api/netioapi/nf-netioapi-getbestroute2).

Track configuration changes and refresh inventory with debounce, not once per probe. A tunnel may have no meaningful ICMP gateway; mark it unavailable rather than substituting an unrelated physical router. Default-route changes and disconnected targets produce new epochs/gaps and reset path baselines. Do not scan the LAN.

External targets: at least two user-approved addresses/services on independent operators where possible, selected visibly and configurable. No provider is guaranteed to reply or permit indefinite probing. First-run monitoring is explicit; don't start traffic during install. ICMP-only failure can trigger an explanation and an optional approved TCP/application check, not hidden scanning or traffic escalation. UDP tests need a cooperating endpoint; arbitrary game UDP is not a valid generic echo target.

## Proposed acceptance criteria

These are **unmet gates**, not current results. Freeze exact fixture versions and machine profile before evaluation.

| ID | Required evidence |
| --- | --- |
| N1 discovery | 100% expected interface/source/next-hop/epoch outcomes in a reviewed corpus of at least 12 synthetic cases: dual family, no route, no gateway, Ethernet+Wi-Fi, unequal metrics, link-local scope, tunnel, split VPN, route change, adapter index reuse, disabled interface and policy denial |
| N2 native route validation | Actual Windows standard-user discovery and source-route smoke tests recorded for available interfaces; untested VPN/IPv6 paths explicitly remain conditional, not silently passed |
| N3 concurrency | Fake one target times out repeatedly for two seconds while another responds; fast-target launches remain on independent due times within 10 ms under deterministic virtual time; no serial wait coupling |
| N4 bounds | Four-target default consumes ≤4 starts/sec sustained and ≤8 outstanding globally /2 per target; ≥100 ms late wake emits impairment; simulated 60-second freeze creates no catch-up burst; counts reconcile |
| N5 outcome integrity | Every due slot is accounted for as dispatched outcome or explicit skipped/cancelled/unavailable; no zero-filled RTTs; timeout rate denominators and raw/quality-filtered counts reconcile for all fixture vectors |
| N6 metrics/anomalies | Exact expected nearest-rank percentiles, jitter pairs, baseline warm-up/zero-MAD and boundary/hysteresis outputs; golden replay results stable over repeated runs |
| N7 clocks | Backward/forward UTC jumps do not alter RTT or monotonic order; suspend/resume creates a gap/segment, no cross-gap jitter and no silent baseline carryover |
| N8 permissions/shutdown | Denied capability gives a specific reason without elevation prompt; stopping completes within five seconds plus documented native cleanup needs, no leaked handles, runaway callbacks or new probes after stop |
| N9 durability/quotas | Kill during batch leaves committed rows valid and prior session Interrupted; migration failure rolls back; simulated full disk and exhausted quota visibly degrade/pause; queues/recorder respect configured caps |
| N10 export/privacy | JSON round-trip preserves status, units, clocks/path/provenance and evidence relationships; CSV is safe from spreadsheet formula interpretation; default redaction removes seeded sensitive fields; malformed/oversized bundles rejected |
| N11 live comparison | Consenting low-rate manual gateway + two external-target run, ≥30 minutes initially, compare matching target/method/times with a trusted reference; record scheduling/API resolution differences rather than demand identical RTTs |
| N12 performance/soak | On a recorded Windows reference machine, 24-hour baseline run: agent mean CPU <1% total capacity, private memory <100 MiB after warm-up, stable handles/queues and <10 MiB unexplained memory growth between hours 1 and 24; violations investigated, not hidden |

Separate optional advanced collector overhead from baseline. A live healthy run or ping graph does not validate the user's intermittent cause, Windows 10 compatibility, Linux, gaming/anti-cheat, or exact wire-level loss.

## Validation safety and unknowns

Use virtual clocks and synthetic fixtures first. Controlled loss/delay/link toggles belong in an isolated VM/lab with approval. Do not use stress traffic, disable adapters, change VPNs, alter router settings or run captures on the active PC without explicit approval. Low-rate ordinary probing after architecture approval must still be explicit to the application user; high-bandwidth tests are a separate consent path.

Native cancellation behavior, exact event/IPv6 wrapper semantics, API RTT precision, source-interface correctness under VPNs, quotas and sustained write footprint remain prototype questions. Refine the specification with measured evidence and an ADR if an architectural change becomes material.

0.1.3 implements [bounded route workers and cooperative draining](ROUTE_SHUTDOWN.md). IPv4 uses event completion; IPv6 uses an independent synchronous worker because the documented asynchronous IPv6 call ignores its timeout argument. Synthetic supplied-result processing and stop/error tests improve the evidence but do not close the real multi-interface/native race/soak gates above.
