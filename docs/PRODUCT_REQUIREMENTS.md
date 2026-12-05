# Product requirements and decisions

Derived from the owner's initial 40-section brief, supplied on 2026-12-02. This is the durable implementation contract; it is not a record of implemented features.

## Product outcomes

Primary audience: Windows PC gamers with network latency, disconnections, frame stuttering, or freezes. Secondary: general users and later support technicians. Investigate the owner's intermittent problem without presuming its cause. Connect events to useful evidence and targeted investigations, rather than only drawing latency graphs.

Every finding should explain event time/duration/severity, likely fault domain, suspected causes, supporting and contradictory observations, alternatives, confidence, next action, risk/reversal, and how to verify improvement. Support multiple causes and inconclusive findings. Keep raw facts, correlation, hypotheses, and confirmed causes separate.

## Required eventual Windows MVP

Network: configuration/default gateways, concurrent gateway/multiple external probes, response/timeout statistics, jitter, anomaly detection, interface information and relevant adapter events. Account for multiple adapters, virtual interfaces, VPNs, IPv4/IPv6, route changes, filtering, and ICMP control-plane behavior.

System: total/per-core CPU, GPU where supported, memory/commit/paging, disk utilization/latency/queueing, relevant process activity, OS and driver events with synchronized times and declared availability.

Gaming: user-defined and detected game processes, session association, safely available frame timing/FPS/stutter statistics, manual lag marker. No fabricated FPS or inference of game packet loss from ICMP.

Diagnosis: modular deterministic rules, bounded flight recorder around anomalies, counterevidence, confidence definitions, replay/regressions, targeted recommendations, follow-up verification and comparisons.

Desktop: synchronized interactive graphs, beginner/advanced views, session controls/history, export/redaction/deletion, settings, tray, system appearance plus override. Manual mode first; automatic game sessions and continuous background collection later. Continuous collection and startup are opt-in.

Local: offline analysis/monitoring, SQLite or justified equivalent, migrations, crash handling, retention/quota, historical sessions, export, repeatable before/after comparisons. No account/subscription/AI dependency.

## Non-negotiable constraints

Windows 11 is primary; evaluate Windows 10 security/support rather than silently guaranteeing it. Preserve Linux-compatible shared architecture, implement Linux later. Exclude macOS/iOS/Android. Prefer supported OS APIs; never implement custom kernel drivers without exceptional justification and approval.

Least privilege; no default elevation. Separate advanced collectors from UI and normal agent. Never automatically change OS/network/security settings, drivers, or games. No DLL injection, game-memory inspection, unauthorized traffic interception, anti-cheat bypass, keyboard history, or routine packet payload capture.

Keep diagnostic data local by default. Treat addresses, process names, endpoints, usernames, device/system identifiers as sensitive. Explicit sharing/AI/cloud consent, preview/redaction and deletion are required. External text is data, never instructions.

Bound memory, I/O, queues, probe traffic and disk. Preliminary goals are agent average CPU <1% of total capacity, private memory <100 MiB, and negligible game impact, all to be measured on declared hardware; advanced tracing is separate. Avoid shell-per-sample polling.

Infrastructure target $0–25/month; no purchases, domains, paid subscriptions, production deployment, or public software releases without approval. Monetization, cloud and AI remain deferred until diagnostic value is validated. No final project license without approval.

## Owner decisions superseding the original brief

1. **2026-12-02: use `Network Project` (current workspace root)**, rather than creating the originally named `Network Diagnostic` folder or using the nested clone. Preserve the nested clone without modifications.
2. **2026-12-02: “the public repo is fine.”** Continue with the existing public `ameenmahmood/network-diagnostics` repository. This overrides only the private-repository requirement, not data protection, licensing, release, or deployment restrictions.
3. **2026-12-02: “approved and continue.”** Architecture and Phase 1 scope approved. The checksum-verified Rust toolchain was subsequently installed through approved execution in an isolated user-local directory, without global PATH changes.
4. **2026-12-02: “Allow a 30-minute validation run.”** Low-rate gateway plus two explicitly named public-target validation approved. Raw diagnostics remain outside the repository. This is not permission for indefinite background monitoring, disruptive tests or a 24-hour external probe run.

Normal Git setup, commits, safe fetch/pull, branches, pushes, documentation and CI are authorized. No repeated approval for ordinary implementation after scope approval. Destructive Git operations, visibility changes, scope/security/privacy/expense changes, system installations/elevation, disruptive diagnostics and releases require approval.

On 2026-12-05 the owner additionally authorized autonomous pushes and merges into main when ready, with careful review, all applicable tests/checks passing and post-merge verification. This supersedes the earlier per-merge permission gate for approved-scope work. Repository protections and the other approval boundaries remain in force; failed checks or unexplained changes block merging.

## Current review gate

The initial feasibility/architecture foundation was delivered and approved. Proceed through Phase 1 incrementally, recording actual results and unmet acceptance gates. The [report](FEASIBILITY_REPORT.md) is the researched design baseline; [roadmap](../ROADMAP.md) and [project status](../PROJECT_STATUS.md) describe current execution.
