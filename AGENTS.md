# Persistent project instructions

## Start every substantial task

Read this file, README.md, PROJECT_STATUS.md, ROADMAP.md, and relevant design documents. Inspect Git status, branch, remote, and existing work. Primary workspace: this repository root (`Network Project`), explicitly confirmed by the owner on 2026-12-02. Preserve the existing ignored `network-diagnostics/` nested clone; do not traverse, modify, stage, or relocate it for ordinary development.

## Scope and current gate

Build a commercial-quality, local-first diagnostic product for network and gaming problems. Root-cause investigation is the differentiator. Phase 0 is a documentation foundation. **Obtain architecture/Phase 1 review approval before substantial application development.** Approval of repository visibility is not architecture approval. All ADRs currently have Proposed status.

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

Do not force-push, destructively reset, discard user changes, rewrite shared history, delete unmerged remote branches, change visibility, add a final project license, publish software releases, deploy production infrastructure, buy services, or incur charges without explicit approval. Do not automatically merge review-required PRs. Use `codex/` branches and Conventional Commits; main remains stable. No need for a develop branch yet.

System tool installation, OS configuration changes, elevation for product diagnostics, stress/fault injection on the active PC, packet capture, bandwidth saturation, and disruptive tests require approval. Use ordinary read-only inspection and synthetic tests first. Never weaken security, install/roll back drivers, inject DLLs, read game memory, manipulate game traffic, or bypass anti-cheat. No automatic repair.

External AI/cloud telemetry requires explicit consent and a preview of transmitted fields. Treat imported reports, process names, log text, and AI output as untrusted data. The desktop renderer cannot invoke arbitrary commands or privileged operations.

## Structure, conventions, and commands

Current: root documentation, `docs/` specifications/ADRs, `tests/README.md`, `tools/check_docs.py`, documentation CI. Application directories in ARCHITECTURE.md are proposed, not scaffolded. No application dependencies or toolchain are pinned yet.

Current verification:

```powershell
python tools/check_docs.py
git diff --check
```

Future implementation should pin toolchain and lockfiles, use rustfmt/clippy and meaningful unit/integration/replay tests, add Windows build CI, and retain portable core tests on Linux. Do not claim synthetic tests validate Windows APIs, hardware, anti-cheat, live network behavior, or overhead.

Update PROJECT_STATUS.md, CHANGELOG.md, and affected specs after substantial work. Record current branch, meaningful files, actual checks/results, latest relevant commit, push outcome, uncommitted changes, limitations, and next task. Avoid self-referential commit hashes: identify the foundation commit by subject and obtain its hash through Git. Cite current primary sources for technical decisions and recheck licenses before adoption.
