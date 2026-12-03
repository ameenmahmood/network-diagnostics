# ADR 0005: Deterministic rules and evidence classifications

Status: Accepted as design direction by owner on 2026-12-02. Original proposal date: 2026-12-02. Implementation and validation are tracked separately.

Context: useful diagnoses must be reproducible, inspectable and honest when telemetry is absent. Coincidence and ICMP policy can produce false blame.

Decision proposal: pure versioned rules evaluate immutable interval windows and emit supporting/counterevidence IDs, alternatives, severity and categorical confidence. Missing prerequisite → insufficient_data. Preserve multiple hypotheses and inconclusive. Confirm observed events narrowly; causal confirmation requires direct or controlled verification. No uncalibrated numerical confidence.

Alternatives: AI-first diagnosis (cost/privacy/reproducibility and fabrication risk); static utilization thresholds as causal proof (poor specificity); opaque learned scoring before labeled data (unvalidated calibration).

Consequences: invest in healthy/confounded negative fixtures, held-out replay and evidence completeness. AI may later explain findings through a provider interface but cannot fabricate observations, execute commands or silently upgrade confidence. [Rule definitions](../DIAGNOSTIC_RULES.md), [validation gates](../VALIDATION.md).
