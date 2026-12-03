# ADR 0003: Standard user first and separate advanced helper

Status: Accepted as design direction by owner on 2026-12-02. Original proposal date: 2026-12-02. Implementation and validation are tracked separately.

Context: many baseline measurements should work without admin, while some trace/channel/provider operations require privileges. A powerful renderer/helper interface creates escalation risk.

Decision proposal: Phase 1 CLI is standard-user and has no service. Later desktop/normal agent communicate over a restricted versioned user-only pipe. A separately consented helper exposes a fixed bounded list of advanced operations, authenticates callers and stops collection predictably. No generic shell or arbitrary provider interface.

Alternatives: elevate the whole app (too broad); always install an admin service (premature operational/security cost); omit all advanced collection forever (limits later diagnostic depth).

Consequences: permission-denied is a first-class capability state. Validate per-OS policies; do not silently add groups or elevate. Trace collection is deferred until justified. [Threat model](../../SECURITY.md), [ETW session rights and resource guidance](https://learn.microsoft.com/en-us/windows/win32/api/evntrace/nf-evntrace-starttracew).
