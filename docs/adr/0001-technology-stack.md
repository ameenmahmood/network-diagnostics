# ADR 0001: Rust core with a deferred TypeScript desktop

Status: Accepted as design direction by owner on 2026-12-02. Original proposal date: 2026-12-02. Implementation and validation are tracked separately.

Context: low observer overhead, Windows native APIs and a future Linux core favor a compiled, portable, memory-safe implementation. Exact performance must be measured; language choice cannot guarantee it.

Decision proposal: Rust stable MSVC for CLI/agent, model/rules/storage and native collectors. Add TypeScript/React only when the desktop phase begins. No Python/Go/C# production service in parallel. Exact dependencies/toolchain remain unpinned until review and installation approval.

Alternatives: C#/.NET + Avalonia offers strong interop/productivity and is the preferred fallback. C++ + Qt offers control with greater memory-safety/licensing burden. Go needs comparable native integration and a UI strategy. Python is useful for isolated analysis but adds runtime/packaging costs. Electron is plausible but adds runtime/update footprint.

Consequences: isolate and test unsafe FFI ownership/cancellation; budget time for Rust native integration. Microsoft publishes [Rust Windows bindings](https://github.com/microsoft/windows-rs). Prototype interface discovery and asynchronous probing before building UI. If integration effort or measured overhead fails Phase 1 gates, revisit with recorded evidence rather than introducing an unplanned hybrid.
