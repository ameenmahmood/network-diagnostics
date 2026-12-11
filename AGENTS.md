# Persistent project instructions

## Start every substantial task

Read this file, README.md, PROJECT_STATUS.md, ROADMAP.md, and relevant design documents. Inspect Git status, branch, remote, and existing work. Primary workspace: this repository root (`Network Project`), explicitly confirmed by the owner on 2026-12-02. Preserve the existing ignored `network-diagnostics/` nested clone; do not traverse, modify, stage, or relocate it for ordinary development.

## Scope and current gate

Build a commercial-quality, local-first internet reliability diagnostic product for individuals whose work or other critical activities depend on an extremely reliable connection. Professional esports players are a specialist target segment; broad consumer gaming is not the primary market. The owner selected this positioning on 2026-12-10. Root-cause investigation is the differentiator. **The owner approved the architecture and Phase 1 scope on 2026-12-02 (“approved and continue”).** Proceed autonomously within Phase 1; do not request architecture approval again. ADRs are Accepted as design direction, not proof of implementation. Later major phases and changes still follow the review boundaries below.

Implement incrementally after approval; do not start multiple major phases without justification. Rust CLI before desktop polish; Windows 11 first; future Linux abstractions; no macOS/mobile work. Keep account, cloud, AI, licensing services, subscriptions, invasive overlays, custom drivers, and automatic system changes deferred.

## Engineering invariants

- Facts, derived metrics, hypotheses, AI suggestions, and verified causes are distinct.
- Missing or denied telemetry is explicit, never zero. Correlation is not causation; inconclusive is a valid result. No uncalibrated confidence percentages.
- Use monotonic ordering plus UTC anchors, collection windows, quality flags, clock segments, and collector versions. Never claim API submission proves wire transmission.
- Use destination-specific routes and IPv4/IPv6 capabilities, not the first adapter. Preserve VPN/route changes and ICMP interpretation limits.
- Bounded queues/buffers/storage, asynchronous independent probes, cancellation, and observable backpressure are mandatory. Measure observer effects.
- Isolate unsafe native calls in Windows collectors; document pointer/buffer/handle ownership and cancellation lifetime. Shared models, rules, replay, and storage must not import Windows APIs.
- Use structured errors and privacy-filtered logs; synthetic fixtures only in Git. Name mocks, replay, experiments, unsupported collectors, and unverified claims explicitly.
- Keep runtime DBs, captures, exports, dependency caches, and build artifacts outside OneDrive. Do not relocate the source workspace without approval.

## Security and authorization

Normal local Git commits, branches, safe pulls/fetches, and pushes of completed tested work are explicitly authorized. Owner accepted the existing **public** `ameenmahmood/network-diagnostics` repository on 2026-12-02, overriding the original private-repository requirement. Recheck destination before pushing. Never publish secrets, local telemetry, addresses/device identifiers from real diagnostics, personal logs, packet captures, or unrelated files. Inspect the exact staged diff and file list.

On 2026-12-05 the owner granted standing authorization to push completed tested work and merge ready PRs into main without asking again. Review the exact scope/diff and destination, resolve review findings/conflicts, run applicable local tests/checks and require successful current Windows/Linux/documentation/advisory CI before merging. Verify the tested head and merge-result tree, preserve history, honor repository protections without bypass, and verify main's post-merge checks. For a dependent PR stack, a reviewed and tested combined tree may be integrated together; record every included PR. Stop merging on a failed check or unexplained change. This authorization stays within approved scope and does not waive later major-phase/security/privacy/expense/release approval boundaries.

Do not force-push, destructively reset, discard user changes, rewrite shared history, delete unmerged remote branches, change visibility, add a final project license, publish software releases, deploy production infrastructure, buy services, or incur charges without explicit approval. Use `codex/` branches and Conventional Commits; main remains stable. No need for a develop branch yet.

System tool installation, OS configuration changes, elevation for product diagnostics, stress/fault injection on the active PC, packet capture, bandwidth saturation, and disruptive tests require approval. Use ordinary read-only inspection and synthetic tests first. Never weaken security, install/roll back drivers, inject DLLs, read game memory, manipulate game traffic, or bypass anti-cheat. No automatic repair.

External AI/cloud telemetry requires explicit consent and a preview of transmitted fields. Treat imported reports, process names, log text, and AI output as untrusted data. The desktop renderer cannot invoke arbitrary commands or privileged operations.

## Structure, conventions, and commands

Current: Rust workspace with `apps/cli`, `crates/diagnostic-model`, `diagnostic-core`, `collector-windows`, `diagnostic-storage`; documentation in `docs/`. Rust 1.100.1 and direct dependencies are pinned; Cargo.lock and a generated source SBOM are committed. The isolated Windows toolchain/cache/build output lives under `%LOCALAPPDATA%\NetworkDiagnosticDev`, with no global PATH modification. Use `tools/dev.ps1`; do not generate target output in OneDrive. See docs/DEVELOPMENT.md. Optional development-only fuzz tooling is isolated under that directory’s `fuzz/` subtree: dated nightly-2026-12-08, cargo-fuzz 0.13.2 with a reviewed tool-only dependency lock, and libfuzzer-sys 0.4.13. The owner directed the proposed setup and two bounded synthetic smoke runs on 2026-12-10; both are complete. This does not authorize continuous/extended campaigns or changes to product dependencies/default toolchains. See docs/FUZZING.md.

Current verification:

```powershell
python tools/check_docs.py
git diff --check
.\tools\dev.ps1 test --workspace --locked
.\tools\dev.ps1 -CargoArgs @('fmt','--all','--','--check')
.\tools\dev.ps1 -CargoArgs @('clippy','--workspace','--all-targets','--locked','--','-D','warnings')
```

Windows CI builds/lints/tests the workspace and separately runs opt-in loopback tests; Linux CI tests portable code and explicitly does not validate Linux collectors. Do not claim synthetic tests validate hardware, anti-cheat, live network behavior, or overhead. Live targets require explicit consent. A 30-minute gateway + two-public-target validation run was approved on 2026-12-02; this does not authorize continuous or 24-hour external probing automatically.

Update PROJECT_STATUS.md, CHANGELOG.md, and affected specs after substantial work. Record current branch, meaningful files, actual checks/results, latest relevant commit, push outcome, uncommitted changes, limitations, and next task. Avoid self-referential commit hashes: identify the foundation commit by subject and obtain its hash through Git. Cite current primary sources for technical decisions and recheck licenses before adoption.
