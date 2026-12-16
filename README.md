# Network Diagnostic

A planned local-first Windows application that investigates internet reliability problems for individuals whose work or critical activities depend on a dependable connection. Professional esports players are a specialist target segment. It will use synchronized observations, explainable diagnostic rules, and repeatable follow-up tests.

**Status: architecture approved; Phase 1 Windows network CLI implemented as an internal prototype.** It supports native discovery, explicit low-rate IPv4/IPv6 ICMP sessions, timing/quality flags, statistics, local SQLite sessions and redacted JSON/CSV exports. Phase 1 acceptance/compatibility/soak gates remain open. There is no desktop app, installer, synchronized system/game telemetry or root-cause engine yet.

Start with the [feasibility and architecture report](docs/FEASIBILITY_REPORT.md), [architecture](ARCHITECTURE.md), and [Phase 1 implementation plan](docs/PHASE_1_PLAN.md). The report addresses all 26 requested initial review topics.

## Product objective

Owner-selected target market, 2026-12-10: individuals for whom connection interruptions, packet loss, or unstable latency have serious consequences, including professional esports players. Broad consumer gaming is not the primary market. See [audiences and requirements](docs/PRODUCT_REQUIREMENTS.md).

Product promise: understand connection reliability, investigate failures, and verify whether changes helped. Prioritize trustworthy recording, explicit collection gaps, incident evidence and redacted reports for an ISP or support provider. Planned longer-duration recording, alerts and before/after comparisons need their own implementation and validation; they are not current capabilities. Application-specific packet loss requires suitable direct evidence; ping timeouts alone do not establish it. The product cannot guarantee uninterrupted internet or zero packet loss.

Explain what happened, its likely fault domain, the evidence and counterevidence, uncertainty, and a targeted way to investigate or verify improvement. A latency graph alone is insufficient. Missing evidence must produce an inconclusive result where appropriate.

Core monitoring and diagnosis will work offline without accounts, subscriptions, cloud infrastructure, or AI. Active external probes naturally require connectivity; local collection and analysis must continue when it is absent.

## Platform and stack proposal

- Windows 11 x64 first; Windows 10 22H2 x64 compatibility subject to supported dependencies, security servicing, and separate testing.
- Rust monitoring core and CLI; native Windows collectors through Microsoft Rust bindings; SQLite storage.
- Later Tauri 2, React, TypeScript, and uPlot desktop interface, subject to review and measured feasibility.
- Future Linux collectors behind shared contracts. No macOS or mobile implementation.

The architecture is approved. The Rust/SQLite network slice is implemented; the desktop and later collectors remain planned. See [ADRs](docs/adr/README.md), [capabilities](docs/CAPABILITY_MATRIX.md) and [current implementation limits](docs/DEVELOPMENT.md).

## Development

The primary workspace is the current `Network Project` repository, explicitly selected by the owner on 2026-12-02. The pre-existing `network-diagnostics/` nested clone is excluded and left untouched. Do not create another clone inside this repository.

Development prerequisites: Git, Python 3.11+, pinned Rust 1.100.1 and Windows MSVC/SDK. The isolated setup on this PC keeps generated artifacts outside OneDrive. Build and test:

```powershell
python tools/check_docs.py
git diff --check
.\tools\dev.ps1 build --release --locked
.\tools\dev.ps1 test --workspace --locked
```

Optional [fuzz tooling and bounded smoke evidence](docs/FUZZING.md) records the isolated ASan/coverage setup and 20,000 synthetic executions with no observed findings. Stable helper tests run in CI; campaigns remain explicit and bounded. File preparation installs/runs no tools.

There is no installer yet. Run the built executable:

```powershell
$nd = Join-Path $env:LOCALAPPDATA 'NetworkDiagnosticDev\target\release\network-diagnostic.exe'
& $nd --help
& $nd discover
& $nd monitor --target 127.0.0.1 --target ::1 --duration 10
& $nd history
& $nd storage status
& $nd storage check
```

`discover` prints sensitive local configuration and sends no probes. Monitoring is opt-in; no default external target is contacted. Add your deliberately selected external `--target` arguments and `--gateway` to include their selected next hop. Maximum four targets, minimum one-second interval, maximum two-second timeout and 24-hour session duration; scoped link-local IPv6 CLI targets are currently rejected explicitly.

Data is stored in `%LOCALAPPDATA%\NetworkDiagnostic\data\sessions.sqlite`. Use `summary SESSION_ID` and `export SESSION_ID --output PATH --format json` (or `csv`). Export defaults to redacted data and refuses to overwrite existing files; JSON `--include-sensitive` is an explicit local-save opt-in. Review exports before sharing. See [development guide](docs/DEVELOPMENT.md), [acceptance evidence](docs/PHASE_1_VALIDATION.md) and [storage](docs/STORAGE.md).

`replay --input PATH` validates a bounded JSON export and recomputes statistics offline without creating runtime data or starting probes. The report includes the planned sampling settings and per-target exposure, including targets with no recorded observations. It preserves unknown redacted identities and labels source claims separately from replay results. See [recording replay and limits](docs/RECORDING_REPLAY.md).

Use `export SESSION_ID --output PATH --verify-replay` to publish a JSON export only after it passes the bounded replay loader. The current loader limits input to 64 MiB. Default JSON uses a file-local session label and omits raw endpoint identities. [Export verification and redaction](docs/RECORDING_REPLAY.md#accepted-format-and-limits).

Route lookups and probes run on bounded independent workers. Stop/error paths drain active work, and unavailable routes or pending-lookup gaps remain explicit. See [route/shutdown behavior and validation limits](docs/ROUTE_SHUTDOWN.md).

Storage defaults to seven days and 512 MiB. `storage configure --retention-days 7 --max-storage-mib 512` saves policy; `storage maintain --steps 16` performs bounded idle cleanup. Windows collection checks caller-available volume space. Legacy rebuilds require explicit `--compact` and backup/working space. `storage backups list` inspects safety copies; `storage backups prune` previews old excess copies and requires `--apply` to remove them. Backups count toward quota and can contain expired data; see the [storage guide](docs/STORAGE.md) for limits.

`storage check` reports bounded read-only SQLite/schema results with distinct unavailable, unsupported, inconsistent, corrupt and inconclusive states. Backup listing works even if the main database is unreadable or absent. See [check scope and limits](docs/STORAGE_CHECKS.md).

`storage check-session SESSION_ID` checks one stored session's observations and coverage locally and reports its state and counts. [Session validation](docs/STORAGE_CHECKS.md#check-one-stored-session).

The ordinary test suite includes [synthetic process-termination recovery and a bounded recording mutation corpus](docs/RECOVERY_CORPUS.md). These improve regression evidence; hardware power-loss behavior and wider fuzzing remain unverified.

An explicit [synthetic resource experiment](docs/RESOURCE_MEASUREMENTS.md) measures larger database/backup reads and offline replay, including the 64 MiB input boundary. It identified and reduced speculative replay-buffer growth; broad overhead/soak acceptance remains open.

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
