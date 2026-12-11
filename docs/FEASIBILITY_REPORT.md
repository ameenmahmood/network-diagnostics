# Technical feasibility and architecture review

Prepared 2026-12-02. **Historical design baseline, subsequently approved by owner on 2026-12-02.** At report preparation no application code or live collection existed; current implementation/evidence is tracked in PROJECT_STATUS.md and docs/PHASE_1_VALIDATION.md. Current-source documentation review verifies published API/product capabilities, not behavior on this PC. Detailed designs below are engineering recommendations.

Positioning update, 2026-12-10: the owner selected individuals whose work or critical activities depend on extremely reliable internet, including professional esports players as a specialist segment. This supersedes the original broad gamer-first emphasis. The [product requirements](PRODUCT_REQUIREMENTS.md) and [roadmap](../ROADMAP.md) govern current audience priorities; this update adds no technical validation or implementation approval.

Evidence labels used throughout the foundation:

| Label | Meaning |
| --- | --- |
| Documented | Supported by a cited primary source; no local product validation implied |
| Prototype required | Plausible integration whose permissions, accuracy, or cost must be measured |
| Experimental | Research path with significant uncertainty; not a promised feature |
| Unavailable/conditional | Cannot be measured reliably in some environments; show why |
| Assumption/target | Planning hypothesis or acceptance threshold, not an observed result |
| Implemented | Repository artifact actually present; currently documentation/checking only |

## 1. Is the product achievable?

**Yes as an evidence-based investigator with explicit limits; not as a universal automatic root-cause oracle.** Windows exposes adapter, route, probing, counter and event interfaces; Microsoft maintains Rust Windows bindings. That makes a local native collector credible. Published interfaces do not establish reliable event coverage across every driver, game or anti-cheat. [Windows bindings](https://github.com/microsoft/windows-rs), [IP Helper discovery](https://learn.microsoft.com/en-us/windows/win32/api/iphlpapi/nf-iphlpapi-getadaptersaddresses).

The original MVP combines several difficult products: network monitoring, OS performance analysis, gaming capture, explainable diagnosis and desktop UX. Split it into internal releases. Prove measurement integrity, then useful cross-domain diagnoses, before a polished commercial release. The owner's current issue is an unresolved validation case, not evidence of a known cause.

## 2. Realistically achievable capabilities

Documented: route/interface discovery, independent ICMP requests, common CPU/memory/disk observations, OS event consumption, and externally observed presentation timing using established tooling. Prototype required: asynchronous Rust wrappers, exact privilege behavior, route-specific source selection, sleep/resume handling, GPU engine aggregation, robust process attribution and frame capture integration. [Async ICMP](https://learn.microsoft.com/en-us/windows/win32/api/icmpapi/nf-icmpapi-icmpsendecho2ex), [system counters](https://learn.microsoft.com/en-us/windows/win32/perfctrs/about-performance-counters), [PresentMon](https://github.com/GameTechDev/PresentMon).

Useful early findings include measured reply outages, local-versus-upstream symptom patterns, measurement scheduling impairment, observed link interruptions, and resource pressure coincident with stuttering. Each finding needs quality gates, competing explanations and a next test.

## 3. What one computer cannot reliably determine

A local gateway RTT spike cannot uniquely identify a faulty PC, access link, router queue, or router ICMP handling. Normal gateway replies do not exclude forwarding problems. External failures cannot uniquely identify ISP versus remote transit/server. Probes need not follow game paths or treatment. Encrypted traffic and absent server cooperation prevent universal game loss/latency attribution. A CPU/disk spike coincident with lag is not proof of cause. Low Wi-Fi signal does not prove RF interference. No response does not prove physical packet loss.

Controlled repeat tests, an independent consenting LAN observer, router counters or server-side evidence may improve localization later. Never invent that evidence. Unsupported temperature, power-limit, game timing, or trace data stays unavailable.

## 4. Current competitors

See [competitive analysis](COMPETITIVE_ANALYSIS.md) for dated product/pricing/license sources. PingPlotter already offers troubleshooting assistance; LatencyMon identifies kernel latency contributors; PresentMon and CapFrameX analyze frames; WPA supports deep OS investigations; Latence markets network/FPS checks and before/after measurements. Wireshark, WinMTR, HWiNFO and Afterburner cover important portions. No uniqueness claim is justified by this desk research. None was benchmarked locally.

## 5. Commercial differentiation

Test the value of dependable local recording and a single timeline that connects network reliability symptoms with system evidence and, for supported professional esports workflows, frame symptoms. Explain contradictory evidence, refuse unsupported diagnoses, and guide a repeatable verification test without changing the PC automatically. Prioritize readable redacted incident reports for ISP/support escalation, explicit observation coverage and useful follow-up comparisons. Offer novice explanations with inspectable technical evidence. Offline use and no mandatory account reduce friction. This is a product hypothesis, not a defensible moat yet. It does not promise uninterrupted internet or zero packet loss.

Validation proposal: recruit 5–10 consenting users after the internal diagnostic preview, covering individuals with demanding internet reliability needs and professional esports players, with results separated by segment. Measure useful next investigations, time saved against their usual tools, missed incidents, false accusations/alerts, report clarity, workload impact, support effort, use frequency and willingness to pay. This is customer discovery, not representative diagnostic-accuracy evidence. Do not choose subscriptions before evidence of recurring value. Never claim to improve FPS merely by installing a monitor or infer application packet loss from ICMP timeouts.

## 6. Detectable causes and limitations

The [capability matrix](CAPABILITY_MATRIX.md) pairs each candidate cause with required evidence, counterevidence and privilege/platform limits. Direct observations such as a link transition can be confirmed as events; the ultimate failing component normally remains a hypothesis. Route patterns alone support fault-domain assessment, not definitive blame. Storage/CPU/network/frame correlation must remain distinct from causality.

## 7. Proposed architecture

Use a Rust CLI and per-user agent with bounded asynchronous collectors, shared typed models, a deterministic rule/replay library and a single SQLite writer. Add the desktop shell later; it queries bounded projections rather than raw high-frequency streams. An optional explicitly enabled privileged helper is a separate security boundary. No cloud, service installation or localhost web server is needed for Phase 1. See [architecture](../ARCHITECTURE.md).

Keep UI lifetime independent from a later background agent, but do not build a general distributed service framework prematurely. In Phase 1, the CLI hosts these modules in one process. Normal agent-to-UI IPC can be added with a versioned user-only named pipe; privileged IPC gets a separate ACL and operation allowlist.

## 8. Technology comparison

| Candidate | Benefits for this product | Costs/risks | Assessment |
| --- | --- | --- | --- |
| Rust + Tauri + TS | Native core, no GC pauses in collector logic, shared core for CLI/UI, OS WebView | FFI/async ownership complexity; Rust expertise; WebView memory must be measured | Recommended conditionally |
| C#/.NET + Avalonia | Strong Windows interop, rapid diagnostics UI development, common language across app | Runtime/GC and deployment footprint require measurement; Linux collector work still needed | Strong fallback |
| C++ + Qt | Deep native integration and mature desktop toolkit | Memory-safety burden; module-specific LGPL/GPL/commercial obligations | Technically viable, larger maintenance/legal burden |
| Go + web/native UI | Straightforward concurrency, native binaries | GC and native API/UI bindings; another frontend boundary | No decisive advantage here |
| Python + Qt | Fast experimentation, extensive analysis ecosystem | Packaging/runtime, polling mistakes, native collector dependencies | Offline analysis/lab only if justified |
| Electron + native agent | Mature web UI tooling and predictable Chromium runtime | Ships Chromium/Node; more update/security surface and likely larger footprint | Possible, weaker fit for initial overhead goals |

These are engineering tradeoffs, **not comparative benchmarks**. Avalonia's core is MIT licensed; Qt licensing varies by selected module and distribution. Electron's own security guidance stresses dependency/runtime updates. [Avalonia](https://github.com/AvaloniaUI/Avalonia), [Qt licensing](https://www.qt.io/development/qt-framework/qt-licensing), [Electron security](https://www.electronjs.org/docs/latest/tutorial/security).

## 9. Recommended stack

Propose Rust stable MSVC x64, Microsoft `windows` bindings (evaluate `windows-sys` only if useful), Tokio for scheduling, serde for versioned interchange, and rusqlite/SQLite for transactional local storage. Pin exact releases after approval and dependency review; this foundation installs none. Rust and Windows bindings offer permissive upstream licensing, but each dependency and transitive dependency still needs review. [Rust licenses](https://rust-lang.org/policies/licenses/), [rusqlite](https://github.com/rusqlite/rusqlite).

For Phase 5, propose Tauri 2, React/TypeScript, Vite and uPlot; compare ECharts if richer interactions justify it. No third production language is needed. Use an existing PresentMon component later through a controlled adapter rather than rewriting frame analysis. Tauri development requires Rust, C++ build tools and WebView2 on Windows. [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/), [uPlot](https://github.com/leeoniya/uPlot), [ECharts](https://github.com/apache/echarts).

Approval covers a reversible direction, not proof that memory/CPU targets are met. If Phase 1 native interop or Phase 5 WebView overhead fails gates, record evidence and revisit the ADR before a major stack change.

## 10. Repository structure

Current foundation: root conventions/status, `docs/` designs and ADRs, `tests/` validation guidance, `tools/` documentation checker, `.github/workflows/` documentation CI. Proposed application directories are enumerated in [architecture](../ARCHITECTURE.md). Do not create empty faux implementations, nested repositories or a desktop scaffold before review. The owner chose the existing workspace root; the old nested clone remains ignored and untouched.

## 11. Windows and Linux APIs

Windows: IP Helper/NetIO for route-aware discovery and counters; ICMP APIs; direct system APIs/PDH; Event Log; Native Wi-Fi with permission handling; optional narrowly scoped ETW/PresentMon later. Linux: rtnetlink, interface statistics, `/proc`, `/sys`, PSI, journal permissions and vendor-dependent GPU APIs. Neither platform promises equivalent telemetry. [Linux statistics](https://docs.kernel.org/networking/statistics.html), [PSI](https://docs.kernel.org/accounting/psi.html).

See [capability matrix](CAPABILITY_MATRIX.md) for per-capability privilege and uncertainty. Windows 11 x64 is the initial target. Windows 10 22H2 x64 is a conditional compatibility target, not a security-support promise: normal Windows 10 support ended October 14, 2025. Recheck edition-specific servicing/ESU and dependency support before release. Linux distro/kernel/desktop minimums remain unselected until Phase 8. [Windows lifecycle](https://learn.microsoft.com/en-us/windows/release-health/release-information).

## 12. Telemetry model

Versioned envelope: session/observation/source IDs, platform and collector version, monotonic clock segment and timestamps, UTC anchor, sequence, entity, value/unit, collection interval/duration, status and uncertainty. Dedicated probe observations include due/dispatch/API completion, API RTT, method, target, source/interface/route generation and reason. Values may be null; zero is not missing. Raw observations, calculations and findings are separate. See [telemetry specification](TELEMETRY_SPEC.md).

QPC supports Windows interval measurement, while UTC uses a separate wall clock. Clock mapping and source uncertainty must be retained. [Microsoft timestamp guidance](https://learn.microsoft.com/en-us/windows/win32/sysinfo/acquiring-high-resolution-time-stamps).

## 13. Storage

SQLite with a single writer, bounded batching, WAL/checkpoint limits, schema migrations, local access controls and deletion/retention. Keep runtime data under user-local application data outside OneDrive; never open a live diagnostic DB in the source tree. Proposed defaults: 7-day raw retention and a 512 MiB quota, subject to measured footprint. DuckDB is a later analytical option, not a second mandatory database. [SQLite WAL](https://sqlite.org/wal.html), [DuckDB design goals](https://duckdb.org/why_duckdb). Details and disk-full behavior: [storage](STORAGE.md).

## 14. Rule architecture

Versioned rules declare required/optional telemetry, applicability, quality gates, trigger, supporting/contradictory evidence, alternatives, severity/confidence logic, action/risk/privilege/reversal and verification. Evaluate pure deterministic rules on immutable windows, with evidence IDs and replayable outputs. An absent collector cannot satisfy a negative predicate. Start with fault-domain rules; add cross-domain causes in Phase 4. [Rule specification](DIAGNOSTIC_RULES.md).

## 15. Anomaly detection

Use documented baseline-relative thresholds plus explicit absolute symptom limits. Initial tunable defaults: one sample/second/target, two-second timeout, 120 valid-response warm-up; spike > max(50 ms, median + max(20 ms, 6 scaled MAD)) based on preceding valid observations, excluding current candidate. Treat timeouts separately; mark late-dispatch data as measurement-impaired. These are testable heuristics, not physiological/gaming boundaries or calibrated diagnostic cutoffs.

Detect clock gaps, collector loss, cancellation and route changes independently. Reset/segment baselines on route or sleep changes. Preserve isolated events; use hysteresis to avoid event floods. Definitions, denominators and test vectors: [telemetry](TELEMETRY_SPEC.md) and [Phase 1 plan](PHASE_1_PLAN.md).

## 16. Event correlation

Use collection windows and uncertainty, not just rounded wall-clock points. Compare within the same session/clock segment/route generation. Start with ±2 seconds for 1 Hz system data, expanding only with an explicit reason; a broad window increases coincidental matches. Preserve 60 seconds before and 30 seconds after anomalies in a bounded recorder, with overlap coalescing and truncation flags.

Require temporal order where a rule claims a precursor. Check healthy control windows, unrelated high-load negatives and missing-data cases. Present correlations as correlations; independent repeated interventions can strengthen evidence later. Record rule and baseline versions so replay does not silently change historical results.

## 17. Permissions

Phase 1 should use a standard user account; validate that on the target OS. Access failures are capability results. Some event channels, process details, Wi-Fi current-connection data and trace providers require additional rights or privacy consent. Affected Wi-Fi APIs may require location consent; do not silently scan or trigger prompts at startup. [Wi-Fi access changes](https://learn.microsoft.com/en-us/windows/win32/nativewifi/wi-fi-access-location-changes).

Optional advanced tracing uses an explicitly enabled helper with narrow commands, time/provider/buffer limits, authenticated local IPC and shutdown cleanup. Never elevate the whole app, add users to privileged groups, or silently enable system-wide tracing. ETW session rights depend on trace type and security configuration. [StartTrace requirements](https://learn.microsoft.com/en-us/windows/win32/api/evntrace/nf-evntrace-starttracew).

## 18. Anti-cheat risks

No injection, memory reading, process modification, hooks, overlays, bypass or game traffic manipulation. External frame telemetry lowers invasiveness but cannot guarantee compatibility. An upstream PresentMon issue recorded EA AntiCheat denying trace-session creation; the issue was closed following an upstream change, not evidence that all versions/games work. [PresentMon issue 573](https://github.com/GameTechDev/PresentMon/issues/573).

Test specific game/anti-cheat/OS/PresentMon versions with consent in Phase 3. On denial, show frame telemetry unavailable and continue ordinary metrics. Never alter trace startup timing or privileges as a covert workaround. No universal “anti-cheat safe” claim.

## 19. Prioritized MVP

Internal N1: trustworthy route-aware network observations, clocks, quality, bounded sessions and export. N2: synchronized CPU/memory/storage/process/events plus measured overhead. D1: manual markers, recorder, deterministic cross-domain rules and useful inconclusive reports. G1: safe gaming/frame capability prototype. Desktop preview: session history, synchronized bounded charts, beginner/advanced explanations, retention/redaction/comparison. Public Windows MVP follows safety, compatibility, accuracy and release review.

This staging supports the owner's internet reliability objective while keeping professional esports as a specialist workflow. General reliability recording, diagnosis and reports must be useful without game/frame data. Frame timing remains conditional by supported game; unsupported GPU/thermal data must never be a hidden release dependency. The current Phase 1 scope and later-phase approval boundaries remain unchanged.

## 20. Measurable acceptance

Phase 1 gates include independent timeouts, route/source correctness across multi-interface fixtures, explicit unavailable data, deterministic statistics, resume/clock segmentation, bounded queues/storage and reproducible export. Exact scenarios and thresholds are in [Phase 1 plan](PHASE_1_PLAN.md).

Later diagnostic preview targets: held-out labeled fault fixtures, healthy/confounded negatives, evidence-complete findings and no false Confirmed causes; initial ≥90% precision for asserted fault-domain findings and ≤5% healthy-window false alarms, with coverage/inconclusive rates and sample counts reported. These are proposed release gates requiring a defined corpus, not achieved accuracy. Agent performance goals: mean <1% total CPU capacity, private memory <100 MiB in baseline mode; 24-hour soak; game A/B impact measured separately with noise intervals. See [validation](VALIDATION.md).

## 21. Roadmap and testing

[ROADMAP.md](../ROADMAP.md) covers Phases 0–10 with dependencies, deliverables, acceptance, tests and risks. [Validation](VALIDATION.md) defines synthetic replay, native integration, controlled lab faults, negative controls, crash/disk-full/permissions and overhead testing. No disruptive test has been run on the owner's PC. Synthetic tests cannot validate hardware behavior.

## 22. Infrastructure costs

Required application backend cost for the offline MVP: **$0/month**, as an architectural target. No hosting, domain, paid API, subscription, signing certificate or service is purchased. Standard public GitHub-hosted Actions runners are currently free; larger runners and some storage usage can be billed. Keep CI short, cancel superseded runs, avoid artifact/cache uploads now, and recheck billing before changing runner/storage policy. [GitHub Actions billing](https://docs.github.com/en/billing/concepts/product-billing/github-actions).

Keep any optional future infrastructure within the owner's $0–25/month budget and seek approval before expenses. Signing, domains, distribution and legal work are separate future estimates needing current quotes; do not invent prices or assume signing is free. Cloud/AI unit economics remain undecided.

## 23. Dependencies and licensing

No product packages are installed in this foundation. [Inventory](DEPENDENCIES.md) records proposed dependencies and source licenses. SQLite deliverable code is public domain; upstream framework licenses do not grant blanket rights to all transitive/vendor components. [SQLite rights](https://sqlite.org/copyright.html).

Review exact versions, maintenance, advisories, redistribution, attribution and build scripts before adoption. Do not bundle HWiNFO, Afterburner, RTSS, capture drivers, CapFrameX code or GPU SDK binaries based on freeware branding. PresentMon's MIT core still needs review of its shipped third-party components. No final project license is chosen.

## 24. Git/GitHub workflow

Existing origin and Git identity were discovered, not guessed. Both local repositories shared initial commit `0b33b0a`; the owner selected the root and accepted the existing public remote. Use `codex/architecture-foundation`, review explicit staged files, commit the tested foundation, push and verify remote SHA. Preserve main and the old nested clone. No develop branch or nested repository is needed. [Conventions](../CONTRIBUTING.md).

API authentication and remote read access succeeded; push success is recorded separately in [status](../PROJECT_STATUS.md). No visibility change, final license, deployment or public software release is authorized by the visibility exception.

## 25. Significant risks

| Risk | Mitigation / stop condition |
| --- | --- |
| False blame from correlated events | Quality gates, counterevidence, negative controls, inconclusive outcomes; never force a cause |
| API dispatch mistaken for wire timing | Separate clocks/API RTT; unknown transmit state; advanced capture only by consent |
| Permissions/provider/driver variability | Capability records with reasons; per-version native validation |
| Anti-cheat conflicts | Optional external capture only, versioned compatibility matrix, stop on denial |
| Observer effects | Separate agent/UI budgets, batched I/O, no high-frequency PDH, measured A/B |
| FFI lifetime bugs | Small reviewed wrappers, cancellation tests, handle/buffer lifetime contracts |
| OneDrive locking and generated-file churn | External runtime/cache/build paths; source-only sync; no live DB synchronization |
| Runtime data disclosure or hostile import | Local ACLs, redaction, bounded strict parsers, no payload defaults |
| Overbroad MVP and toolchain gaps | Phased gates; no GUI until measurements work; approved tool installation later |
| Commercial novelty/licensing assumptions | User validation, exact-version inventory and release review |

## 26. Concrete Phase 1 plan and approval

The [Phase 1 plan](PHASE_1_PLAN.md) specifies a sequence of small commits: toolchain/safe abstractions; deterministic model and test clock; Windows route discovery; cancellable bounded ICMP wrappers; scheduler/statistics/anomalies; SQLite/session/export; native/soak evidence and handoff. It excludes system tracing, game telemetry, GUI/cloud and automatic repair.

**Review requested:** approve the Rust-first architecture, proposed SQLite storage and staged MVP, and the bounded Phase 1 network CLI scope. Rust installation or changes to system build tools require separate explicit approval when a concrete setup step is needed. Approval of the architecture does not authorize stress tests, system elevation, purchases or releases.
