# ADR 0006: Capability-driven platform collectors

Status: Accepted as design direction by owner on 2026-12-02. Original proposal date: 2026-12-02. Implementation and validation are tracked separately.

Context: Windows is first, Linux later; telemetry sources and permissions differ substantially. A lowest-common-denominator model would lose useful diagnostics, while Windows types in shared logic would obstruct portability.

Decision proposal: portable typed observations, units, clocks, capability states and rule prerequisites; platform-only collectors own native types and APIs. Keep unavailable/denied/unsupported distinct. Add Linux implementations when real validation is possible, rather than empty success-returning stubs. No macOS implementation or maintenance.

Alternatives: scatter OS checks throughout UI/rules (fragile); force metric parity (false promises); duplicate the entire app per OS (maintenance divergence).

Consequences: capability-specific rules may vary by platform/hardware. Shared semantics must define counter windows and pressure, not just reuse metric names. Linux PSI is not interchangeable with a Windows utilization percentage. [Linux PSI](https://docs.kernel.org/accounting/psi.html), [capability matrix](../CAPABILITY_MATRIX.md).
