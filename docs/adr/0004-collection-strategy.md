# ADR 0004: Bounded native collection and explicit timing quality

Status: Accepted as design direction by owner on 2026-12-02. Original proposal date: 2026-12-02. Implementation and validation are tracked separately.

Context: system freezes can delay monitoring itself, producing apparent network symptoms. Serial probes, high-frequency command polling and unlimited tracing can distort the workload.

Decision proposal: destination-specific discovery, independent asynchronous rate-limited probes, event-driven updates where available, 1 Hz initial system sampling, bounded buffers and batched storage. Preserve due/dispatch/API timing, method/path epochs, missing outcomes and uncertainty. API submission is not wire-send evidence. [Telemetry contract](../TELEMETRY_SPEC.md).

Alternatives: shell ping subprocesses every sample (fragile attribution/cancellation/parsing); continuous packet capture (privacy/privilege/overhead); one global sequential probe loop (timeout coupling); universal ETW capture (unnecessary observer cost).

Consequences: advanced wire timing/trace data remains unavailable unless separately collected. Sampling cannot reveal every short stall. Record gaps/resume and baseline resets. [IP Helper](https://learn.microsoft.com/en-us/windows/win32/api/iphlpapi/nf-iphlpapi-getadaptersaddresses), [performance-counter limits](https://learn.microsoft.com/en-us/windows/win32/perfctrs/about-performance-counters).
