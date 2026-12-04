# Proposed architecture

Status: architecture accepted by owner on 2026-12-02. The Phase 1 CLI/model/core/Windows/storage slice is implemented as an internal prototype. Desktop, advanced helper, Linux collectors and cross-domain rules remain planned. [Implementation guide](docs/DEVELOPMENT.md), [ADRs](docs/adr/README.md).

```mermaid
flowchart TD
    CLI[Phase 1 CLI session host] --> Session[Session coordinator and capability registry]
    UI[Later Tauri desktop] --> IPC[User-only versioned local IPC]
    IPC --> Session
    Session --> Win[Windows collectors]
    Session --> Linux[Future Linux collectors]
    Win --> Queue[Bounded observation queue]
    Linux --> Queue
    Queue --> Recorder[Bounded recorder and quality checks]
    Recorder --> Rules[Deterministic rules and replay]
    Recorder --> Writer[Single SQLite writer]
    Rules --> Writer
    Writer --> Views[Bounded queries and redacted export]
    Views --> IPC
    Session -. explicit approval .-> Helper[Optional future privileged helper]
    Helper --> Queue
```

## Component responsibilities

| Component | Responsibility | Exclusions |
| --- | --- | --- |
| Shared model | Versioned observations, units, clocks, capabilities and findings | OS handles, UI state, implicit missing values |
| Session coordinator | Start/stop, configuration, deadlines, route epochs, cancellation and health | Driver changes or system repairs |
| Collectors | Native facts with time windows/status/quality | Root-cause conclusions |
| Recorder | Bounded recent observations and anomaly retention | Reconstructing uncaptured history |
| Rules/replay | Deterministic evidence evaluation and follow-up advice | Executing arbitrary commands or changing OS settings |
| Storage | Batched durable sessions, migrations, quota and projections | Live DB in OneDrive or unbounded writes |
| Desktop | Explanations, synchronized charts, session control and privacy | Direct FFI, privileged collection, unrestricted shell |
| Advanced helper | Narrow opt-in privileged measurements, later | Always-elevated app or general command executor |

Phase 1 runs the coordinator/collectors/storage in a single CLI process. Libraries are modular, not independent services. Add process separation for UI/background lifetime only when needed; no message broker or cloud dependency.

## Contracts and clock boundary

Collectors expose capability discovery, start with immutable validated session config, stream typed observations through bounded channels, accept cancellation, and return final health/drop counters. Slow work stays outside timer/UI execution. Collector failure must not terminate independent collectors silently. Explicitly distinguish unsupported, disabled, denied, temporarily unavailable and failed.

Use one session-owned monotonic clock interface, mockable in deterministic tests. Each observation records source interval and ingestion time; delayed arrival does not change event time. Persist segment anchors and source clock mappings, not opaque runtime `Instant` values. [Telemetry details](docs/TELEMETRY_SPEC.md).

Session state: Created → Starting → Running → Stopping → Completed; failures end in Interrupted with reason. Capability failure may yield a degraded Running session. Stop prevents new probes, drains/marks outstanding work with deadlines, flushes the writer and records completion. A crash leaves an interrupted session, never a fabricated clean stop.

## IPC and UI boundary

Later user-agent IPC: Windows named pipe restricted to the current user/session, no remote clients. Versioned request IDs, bounded messages, explicit operations such as start/stop/mark/query, schema validation, rate limits and peer validation. Do not treat a pipe name alone as authentication. UI receives paginated results and time-bucket projections, with gaps/quality preserved. Agent retains its own limits even if a client requests more.

Tauri commands must independently validate arguments and caller scope; capabilities are an additional boundary. Load bundled UI only, apply a restrictive CSP, disable arbitrary shell/filesystem/network plugins and remote navigation. Export paths come from deliberate user selection. [Tauri capability model](https://v2.tauri.app/security/capabilities/).

Privileged helper IPC is separate, with caller authentication/authorization, operation/provider/duration/buffer allowlists and user-visible consent. No arbitrary executable, provider GUID, filesystem path or command from renderer/imported data. Avoid a permanently installed service until validated requirements justify it. See [threat model](SECURITY.md).

## Proposed source layout after approval

```text
apps/
  cli/                    # Phase 1 executable
  desktop/                # Phase 5 Tauri/React UI, created later
crates/
  diagnostic-model/       # clocks, observations, units, capabilities
  diagnostic-core/        # session scheduling, statistics, recorder
  collector-windows/      # narrowly contained unsafe Win32 wrappers
  diagnostic-rules/       # pure rules and replay; introduced in stages
  diagnostic-storage/     # SQLite writer, migration, export
tests/
  fixtures/               # synthetic labeled recordings only
  integration/            # permissions, route and native tests
docs/
  adr/
tools/
```

Start with only crates needed for Phase 1; avoid a crate per metric or speculative Linux stubs. Future Linux collectors implement the same data contracts and their own capability declarations. Core/tests must compile without Windows imports. No macOS feature gates or build jobs.

## Data flow and storage

Raw observations → quality checks → method/route-specific metrics → anomaly windows → rule findings with immutable evidence references. Store observations, metrics and findings in distinct tables. Preserve historical rule versions; reanalysis creates a new analysis run. The UI uses aggregates for drawing and original observations for evidence. [Storage design](docs/STORAGE.md), [rules](docs/DIAGNOSTIC_RULES.md).

Network probes operate concurrently with bounded outstanding work. Do not burst to catch up after a freeze. Route changes create new epochs. Offline sessions remain useful even with no reachable external target. Default external addresses must be user-visible and configurable; never infer availability from brand reputation.

## Platform policy

Initial target: Windows 11 x64 on a security-serviced release, exact build matrix set during validation. Candidate Windows 10 baseline: 22H2 build 19045 x64, conditional on servicing, dependency support and native validation; currently untested. Future Linux distro/kernel minimums and packaging are deferred. No claim of Windows ARM64/x86 or SteamOS support yet. Runtime feature detection is required even on nominally supported OS versions.
