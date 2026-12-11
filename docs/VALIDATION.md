# Validation strategy

Status: strategy accepted; first network model/core/storage/coordinator tests and explicit native loopback checks now pass. A 30-minute live run was approved; current results and unmet gates are tracked in PHASE_1_VALIDATION.md. No cross-domain diagnostic accuracy, game or long-duration performance guarantee is claimed.

## Audience-specific acceptance

Owner-selected audience, 2026-12-10: individuals whose work or critical activities depend on extremely reliable internet, with professional esports players as a specialist segment. The following are planned validation requirements, not completed tests or expanded Phase 1 collection authorization.

For reliability workflows, test important-work sessions with brief/intermittent symptoms, differing destination behavior, route changes, collector pauses and missing observations. Reports must declare targets, methods, sampling resolution, exposure windows and coverage; distinguish a timeout from application packet loss and a collection gap from a connection outage. Do not extrapolate observed coverage to unobserved time or promise zero loss, service availability or a confirmed failing provider without supporting evidence. Any application-specific loss/availability claim needs a suitable direct source or separately reviewed controlled endpoint test.

Before planned local alerts or longer-duration modes ship, validate detection delay, missed eligible incidents, false alerts per declared observation window, collector-health warnings, bounded retention and shutdown/recovery. Shorter incidents than the collection resolution may be unobserved. Task-specific thresholds need explicit units/denominators and validation; no universal professional-grade threshold is assumed. Compare critical-workload behavior with agent-only and agent-plus-UI monitoring, and report conditions and uncertainty.

For professional esports, separately validate supported game/OS/anti-cheat/frame-source combinations and workload impact. Unavailable frame collection must leave general internet reliability workflows usable. A successful local test does not establish permission or compatibility for a tournament environment.

After the diagnostic preview, a proposed 5–10-person consenting discovery pilot should include both segments and report results separately: useful next investigations, time saved, missed incidents, false accusations/alerts, report clarity, workload impact, support effort and willingness to pay. This is not a representative accuracy study. Follow-up comparisons must preserve measurement method and comparable exposure rather than treating absence of a rare event in a short recording as proof of repair. See [product requirements](PRODUCT_REQUIREMENTS.md).

## Test layers and evidence

| Layer | Examples | What it can establish |
| --- | --- | --- |
| Deterministic unit | Percentiles/jitter, due times, clock jumps, quotas, quality/confidence predicates | Algorithm behavior on specified inputs |
| Synthetic replay | Healthy, loss, delayed scheduling, shared/independent faults, contradictory/missing evidence | Stable rule behavior and regression detection; not native validity |
| Storage/import integration | Migrations, crash, disk-full, bounds, redaction, archive traversal, hostile types/sizes | Data integrity and parser/privacy boundaries |
| Windows native integration | Interface/source selection, API outcomes, event subscription/permissions, sleep and cleanup | Behavior on the tested OS/configuration only |
| Controlled lab | Approved delay/loss/DNS/link/load scenarios in isolated devices/VMs | Known introduced fault under declared conditions |
| Real-world manual sessions | Owner's normal usage, manual lag markers, no assumed cause | Observations and hypotheses, not ground-truth causality |
| Performance/game compatibility | Baseline/agent/UI A/B, specific games and anti-cheat versions | Measured overhead and compatibility for the tested matrix |

## Diagnostic corpus

Use versioned synthetic/sanitized fixtures with manifest: provenance, schema/rule versions, injected or independently established fault, exposure window, expected permissible findings/confidence ceiling, contradictory/absent evidence and forbidden claims. Keep authoring/training fixtures separate from held-out evaluation to avoid tuning and grading on the same examples.

Include at least: healthy path; gateway filters echo but forwarding works; external target filters echo; one versus multiple external failures; delayed dispatch with normal API RTT; delayed completion without wire timing; host pressure plus independent upstream fault; unrelated CPU/disk activity coinciding with network event; adapter change/route/VPN epoch; sleep/clock jump; lost collector; missing GPU/frame capability; multiple simultaneous causes; rare short spike; long incident; manual symptom without measured anomaly.

Before diagnostic preview, target ≥200 labeled event windows across ≥20 independent scenarios, including ≥50 healthy/confounded windows. Report counts by fault class and split, not only a pooled score. Proposed gates: ≥90% precision among asserted fault-domain findings, ≤5% healthy-window false alarms, zero falsely Confirmed root causes. Also report recall, inconclusive rate, coverage, confidence stratification and interval estimates; reaching precision by saying nothing is not success. No claim of calibrated real-world accuracy from synthetic data alone.

Precision = correct asserted domain findings / all asserted domain findings. Recall = known fault windows correctly detected/localized / eligible known fault windows; report detected-only and localized separately. Healthy false alarm rate = healthy windows with unsupported alarm / healthy windows. Count multiple hypotheses transparently and predefine acceptable domain ambiguity per case. Never score an inconclusive result as a correct causal diagnosis.

## Overhead protocol

Record OS/build, CPU/GPU/RAM/storage, power mode, collector settings, agent/UI versions and baseline workload, without committing real identifiers. Measure agent and UI separately: CPU time delta divided by wall time × logical processor capacity, private bytes/working set, I/O rates and commit latency, handles/threads, queues/drops, database growth and actual network traffic.

Baseline targets are mean agent CPU <1% of total machine capacity and private memory <100 MiB; report p95 and peaks too. Start with 30-minute smoke, then 24-hour soak. Document tools, warm-up and confidence intervals. Regressions/new collector changes justify reruns; no unbounded repetitive tests.

For game impact, use ≥10 paired runs in randomized AB/BA order with a repeatable scene, same settings and capped/uncapped policy, frame-source definition and recorded thermal state. Proposed gate: upper uncertainty bound ≤2% mean-FPS degradation and ≤5% p99 frame-time degradation; if noise prevents inference, result is inconclusive and test design must improve. Test agent-only and agent+UI separately. These are provisional engineering thresholds, not achieved guarantees or universal gamer perceptibility limits.

## Safety and permissions

No fault injection, saturation, adapter disablement, router/VPN reconfiguration, aggressive tracing, hardware stress or packet capture on the owner's active PC without approval. Prefer deterministic virtual-time and lab replay. Obtain consent for any elevated integration test or specific anti-cheat/game session. No security disabling or bypass. Denied capability tests should verify graceful degradation rather than automatically retrying as administrator.

## CI staging

Foundation: local Markdown link/style validation and whitespace checks only, read-only permissions, one short Linux job, no cache/artifact uploads or schedules. This does not validate product portability.

Phase 1: locked Windows build, rustfmt, clippy with warnings reviewed, core unit/replay/storage tests, optional portable core Linux job, exact dependency checks and license inventory. Mock tests in ordinary CI; permission-specific native/lab checks are explicit, separately reported. No live third-party probing or paid infrastructure in CI.

Later: importer fuzzing, API cancellation stress in a controlled harness, UI accessibility/interaction tests, long-duration manual/lab runs and release-security verification. Public software release remains a separate approval gate.
