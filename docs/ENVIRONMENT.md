# Initial environment and repository inspection

Follow-up, 2026-12-02: architecture/Phase 1 approved; official checksum-verified Rust/rustup installed in an isolated `%LOCALAPPDATA%\NetworkDiagnosticDev` home with no global PATH change. Rust/Cargo 1.100.1 plus rustfmt/Clippy successfully built and linked actual Windows tests and a release CLI using the existing C++/SDK installation. Project dependencies are pinned in Cargo.lock. The original inventory below remains the pre-installation record. See [development](DEVELOPMENT.md) and [current evidence](PHASE_1_VALIDATION.md).

Inspected 2026-12-02. This inventory contains development prerequisites only, not personal diagnostic logs or network addresses.

## Workspace and Git

- Original named folder `Network Diagnostic` was absent. Owner explicitly selected the current `Network Project` root.
- Root repository initially tracked only `README.md`, on `main` at `0b33b0a326b4bbfce8368f9c9e747dd7b252c883`.
- A pre-existing `network-diagnostics/` nested clone was clean on main at the same initial commit and same origin. It is now excluded by the root ignore file and otherwise left untouched.
- Origin was already configured as [ameenmahmood/network-diagnostics](https://github.com/ameenmahmood/network-diagnostics). Git commit identity was configured; no personal email is duplicated here.
- Authenticated GitHub API read succeeded with ADMIN repository permission; API reported PUBLIC visibility and unprotected main. Owner accepted the public repository. No visibility/protection settings were changed.
- Remote main initially matched the initial commit. Write/push verification is recorded in [project status](../PROJECT_STATUS.md), not inferred from API permission.
- No application source, manifest, dependencies, tests, or prior project guidance existed in the root before this foundation.

## Tools detected

| Tool | Observed state | Implication |
| --- | --- | --- |
| Git | 2.49.0.windows.1 | Available |
| GitHub CLI | 2.102.0 | Available; API authentication/read verified |
| Node | v24.14.0 | Available; UI compatibility recheck at Phase 5 |
| npm | 11.11.0 | Available via npm.cmd |
| pnpm | 10.32.0 | Available via pnpm.cmd |
| Python | 3.14.3 | Available; documentation check uses standard library |
| Rust / Cargo / rustup | Not found on PATH; typical user cargo binaries absent | Needed after approval; no installation performed |
| .NET SDK | Not found on PATH or common SDK binary location | Not needed for recommended stack; installation not performed |
| Visual Studio Build Tools | vswhere identified 2026 Build Tools 18.3.2 and x64/x86 C++ component | Installed, but compilation/linking not exercised |
| Windows SDK | Include directory present | Exact component/version usability not tested |
| Edge WebView2 | Runtime version directories present | Not a Tauri launch/packaging test |
| Winget | Command available | No package installation performed |

OS build inspection reported 26300, display version 26H2. The legacy registry product label says “Windows 10 Home,” which conflicts with the newer build identity; do not infer a trustworthy edition from that label. CIM OS identification was denied by the execution environment. No elevated diagnostic query was needed to resolve this for a documentation task. Exact OS edition/channel/support status remains to be confirmed during native validation.

## Execution constraints encountered

Normal sandbox network access to GitHub failed. Approved elevated shell execution enabled read-only remote/API inspection. `.git` was read-only in the normal sandbox; repository branch/config mutations required approved sandbox escalation. This concerns the development execution environment, not a requirement to run the future product as administrator.

Only repository-local Git settings were changed: LF checkout policy and fetch pruning. No system-wide tool, credential, OS, adapter, security, service, or network setting was changed. No network monitoring, game capture, load test or packet capture was performed.

## Original setup plan after review

Approve architecture first. Then request a concrete Rust installation step (system/user tool installation requires approval), verify stable MSVC compiler/linker/SDK with a minimal reviewed build, pin the working toolchain, and put generated target/cache output outside OneDrive. Do not install desktop packages until their phase needs them. [Tauri official prerequisites](https://v2.tauri.app/start/prerequisites/).
