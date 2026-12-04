# Network Diagnostic

A planned local-first Windows application that investigates network and gaming performance problems using synchronized observations, explainable diagnostic rules, and repeatable follow-up tests.

**Status: Phase 0 architecture proposal, awaiting review. No monitoring application, installer, collectors, or diagnostic engine has been implemented.** Documentation checks are the only executable functionality in this foundation.

Start with the [feasibility and architecture report](docs/FEASIBILITY_REPORT.md), [architecture](ARCHITECTURE.md), and [Phase 1 implementation plan](docs/PHASE_1_PLAN.md). The report addresses all 26 requested initial review topics.

## Product objective

Explain what happened, its likely fault domain, the evidence and counterevidence, uncertainty, and a targeted way to investigate or verify improvement. A latency graph alone is insufficient. Missing evidence must produce an inconclusive result where appropriate.

Core monitoring and diagnosis will work offline without accounts, subscriptions, cloud infrastructure, or AI. Active external probes naturally require connectivity; local collection and analysis must continue when it is absent.

## Platform and stack proposal

- Windows 11 x64 first; Windows 10 22H2 x64 compatibility subject to supported dependencies, security servicing, and separate testing.
- Rust monitoring core and CLI; native Windows collectors through Microsoft Rust bindings; SQLite storage.
- Later Tauri 2, React, TypeScript, and uPlot desktop interface, subject to review and measured feasibility.
- Future Linux collectors behind shared contracts. No macOS or mobile implementation.

These are proposals, not installed dependencies or verified product capabilities. See [ADRs](docs/adr/README.md) and the [capability matrix](docs/CAPABILITY_MATRIX.md).

## Development

The primary workspace is the current `Network Project` repository, explicitly selected by the owner on 2026-12-02. The pre-existing `network-diagnostics/` nested clone is excluded and left untouched. Do not create another clone inside this repository.

For this documentation foundation, use Git and Python 3.11 or newer, with no third-party packages:

```powershell
python tools/check_docs.py
git diff --check
```

There are currently **no application install, build, or run commands**. Rust/Cargo are not available in the inspected environment. The [environment inventory](docs/ENVIRONMENT.md) records detected tools and setup prerequisites. System-wide installations need approval; none were performed.

After architecture approval, Phase 1 will add a pinned Rust toolchain, Cargo manifests, collector tests, and documented build/run commands. Runtime data and build output must reside outside OneDrive; see [storage](docs/STORAGE.md).

## Documentation

- [Current handoff and blockers](PROJECT_STATUS.md)
- [Product requirements and authorization](docs/PRODUCT_REQUIREMENTS.md)
- [Roadmap and acceptance gates](ROADMAP.md)
- [Network/system capability and limitation matrix](docs/CAPABILITY_MATRIX.md)
- [Telemetry specification](docs/TELEMETRY_SPEC.md)
- [Diagnostic rules and confidence](docs/DIAGNOSTIC_RULES.md)
- [Competitive analysis](docs/COMPETITIVE_ANALYSIS.md)
- [Testing and validation](docs/VALIDATION.md)
- [Dependency and licensing inventory](docs/DEPENDENCIES.md)
- [Security and threat model](SECURITY.md)
- [Contribution workflow](CONTRIBUTING.md)
- [Change history](CHANGELOG.md)

## Repository and licensing

The owner explicitly accepted the existing public GitHub repository on 2026-12-02, superseding the original private-repository requirement. This does not authorize public software releases, deployments, or a final open-source license. No project license has been selected. Personal telemetry, credentials, captures, and identifying diagnostic fixtures must never be committed.
