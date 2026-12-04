# Proposed diagnostic rules and evidence model

Status: design; no rules are implemented. Pure deterministic evaluation is the primary diagnostic path. AI, if introduced later, cannot create observations or upgrade confidence on its own.

## Rule contract

Each rule defines ID/version, supported platform/hardware/capabilities, required and optional observations, schema versions, quality/coverage prerequisites, trigger/window, precursor ordering, supporting predicates, contradictory predicates, alternative causes, severity and confidence criteria, references and verification. Output includes status (applicable, insufficient_data, no_finding, finding), evidence IDs, missing sources, explanation and bounded recommendations.

Rules consume immutable data windows and produce structured outputs; they do not call OS APIs, network, shell, cloud or system-changing functions. Threshold/configuration/engine/rule versions and deterministic evaluation order are recorded in an analysis run. Reanalysis appends results, never overwrites the original diagnosis. Required-source failure produces insufficient_data, not no_finding.

Recommendations name why they may help, exact user steps, risk, privilege, reversal and verification. Prefer low-effort reversible observation/comparison before changes. Never recommend security disabling as a routine solution; no automatic driver, registry, service or network repair. Stop unsafe recommendations at the capability boundary.

## Confidence definitions

| Classification | Minimum proposed evidence | Restrictions |
| --- | --- | --- |
| Confirmed | Direct validated observation of the narrowly named event, or well-controlled reproducible causal intervention with independent verification | “Link went down” can be confirmed; “driver bug caused lag” cannot be confirmed by the same link event alone |
| Strong evidence | Repeated temporal pattern with at least two substantively independent evidence types and direct mechanism evidence; material alternatives addressed | Sources deriving from the same counter/provider are not independent; still a suspected cause |
| Moderate evidence | Plausible timing/mechanism with supporting observations and adequate coverage; alternatives remain | Resource-use correlation usually capped here; no causality claim |
| Weak evidence | Limited pattern or incomplete mechanism/coverage | State missing observations and a useful follow-up test |
| Inconclusive | Conflicting observations, absent prerequisites, poor timing/coverage or indistinguishable domains | Do not rank a cause as certain just to fill UI space |

No numerical probability/confidence score until empirically calibrated. Confidence describes evidence, severity describes observed impact; neither substitutes for the other. Multiple simultaneous hypotheses are permitted. No healthy declaration based on a failed collector.

## Initial rules and counterexamples

| Rule | Trigger/support | Contradictions and ceiling | Follow-up |
| --- | --- | --- | --- |
| NET.LOCAL_PATH.v1 | Gateway plus external symptoms, correct matching route, low dispatch delay | Gateway echo-only filtering, route mismatch or poor timing → weak/inconclusive | Compare another consenting LAN device or link type |
| NET.UPSTREAM_PATH.v1 | Gateway usable and two independent external targets abnormal | Correlated provider/path, filtering, router forwarding difference → no exact ISP/server blame | Different approved protocol/target and router context |
| QUALITY.SCHEDULER.v1 | Repeated dispatch delay >100 ms or collection gap | Does not exclude real network outage | Report impaired measurements; Phase 2 system correlation |
| SYS.STORAGE_ASSOCIATION.v1 (Phase 4) | Storage service delay precedes frame/responsiveness anomaly with process evidence | High disk activity without delays, good frame times, or missing timing → withhold | User pauses workload, repeats matched session |
| ADAPTER.EVENT.v1 (Phase 4) | Validated adapter event and correlated link transition | Provider coverage/timing/identity ambiguity → withhold reset claim | Inspect specific event and repeat non-disruptively |

Phase 1 may output provisional domain observations and scheduling quality only. They do not satisfy the final cross-domain diagnostic objective. Cross-domain rules wait for synchronized telemetry and labeled validation.

## Correlation and recorder

Join on session/segment/path/entity and interval overlap. Initial system correlation window ±2 seconds at 1 Hz; account for source collection duration and measured uncertainty. Do not interpolate across missing intervals or suspend/route boundaries. Keep original source event times and ingestion delay. Require precursor direction where claimed and test lag-window sensitivity.

Recorder proposal: keep 60 seconds before, full anomaly and 30 seconds after, bounded to 16 MiB and storage quota. Coalesce overlap; cap long incidents with rolling chunks and truncation/coverage metadata. If an advanced collector was enabled after the event, earlier data is absent. Manual markers preserve the same windows and are subjective symptoms, not diagnoses.

## Before/after verification

Match game/workload, path/interface/VPN, target/method, OS/driver/settings context and duration. Compare rates per monitored minute, percentiles with valid counts and quality coverage, not totals from unequal sessions. Report confidence intervals and occurrence opportunity for rare events. A short clean follow-up is insufficient to claim a fix.

Proposed categories: meaningful improvement, possible improvement, no meaningful change, deterioration, insufficient data. Phase 6 must define metric-specific minimum exposure, effect-size and uncertainty thresholds using baseline variability and held-out tests. Until that is implemented, present descriptive comparisons without automated “fixed” claims. Track the user-declared intervention separately from inferred effects.
