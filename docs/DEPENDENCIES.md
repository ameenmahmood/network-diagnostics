# Dependency and licensing inventory

Updated 2026-12-05. Phase 1 Rust dependencies are pinned in Cargo.toml/Cargo.lock; no frontend packages are installed. Internal workspace version is 0.1.5; structured storage validation adds no third-party dependency, feature or license changes. Lockfile/SBOM first-party versions advance together. The prior storage milestone enabled windows-sys `Win32_Storage_FileSystem` for caller-available volume space and rechecked its exact cached 0.101.0 manifest: `MIT OR Apache-2.0`. Existing rusqlite `backup`/`hooks` and serde_json `raw_value` features remain; validation and test callbacks reuse the existing hook API. Exact versions/licenses are in the generated [package inventory](dependency-inventory.json) and [CycloneDX source SBOM](sbom.cdx.json). These contain no runtime data or local paths.

Adopted direct dependencies: serde 1.0.229, serde_json 1.0.154, Tokio 1.54.1, rusqlite 0.43.0, clap 4.6.10, thiserror 2.0.21 and Microsoft windows-sys 0.101.0. windows-sys provides the small raw FFI surface needed here without a larger generated object layer; owned wrappers enforce buffer/handle lifetime. Tokio also resolves windows-sys 0.61.2 transitively. Bundled libsqlite3-sys 0.40.0 contains SQLite 3.54.1. Exact Cargo packages/checksums and target-specific dependencies are recorded; current source inventory includes 56 third-party package entries.

RustSec cargo-audit 0.23.0, downloaded from the official release and digest-verified, reported zero known matching vulnerabilities/no warnings against advisory DB commit `7720381ba9643c278c87f0a39c94c5e129d1522d` (1,617 advisories) on 2026-12-05. This is an advisory check, not a security guarantee. Audit-tool archives: Windows SHA256 `aafeb61206730029601a72e669a12231f8674427e6248d02f6cb382cb36d56b4`, Linux SHA256 `b77993532b253fcbf550996d7716465ec3d734d4e74e7f87bfb65a19add0fb59`. [Official RustSec release](https://github.com/RustSec/rustsec/releases/tag/cargo-audit/v0.23.0).

| Candidate | Purpose / alternative | Published upstream terms and review status | Adoption gate |
| --- | --- | --- | --- |
| Rust stable MSVC | Native core; alternative .NET | Generally MIT OR Apache-2.0; per-component terms apply | Approved tool installation, exact toolchain/components pinned |
| Microsoft windows crate | Win32 bindings; windows-sys if lower-level useful | MIT/Apache-2.0 upstream | Exact features/version, FFI coverage, handle ownership tests |
| Tokio | Bounded scheduler/concurrency; std workers for blocking APIs | License/version not reviewed in this foundation | Inspect official selected release, advisories, features, cancellation and overhead |
| serde / serde_json | Versioned session interchange | Exact release/license not reviewed yet | Strict input limits; schema/number/enum handling and dependencies |
| rusqlite + bundled SQLite | Single-writer embedded storage; sqlx considered but unnecessary async DB complexity | rusqlite upstream MIT; SQLite deliverable code public domain | Exact crate/SQLite revision, current advisories/build options and notices |
| Tauri 2 | Later desktop shell | Upstream MIT/Apache-2.0 | Exact core/plugins, runtime dependency terms and capability review |
| React / TypeScript / Vite | Later UI/tooling | Exact release licenses not reviewed here | Version pins, package scripts, full transitive license/security inventory |
| uPlot | Time-series UI | Upstream MIT | Exact release, gap handling, cursor sync/accessibility/performance proof |
| Apache ECharts (alternative) | Richer charts | Upstream Apache-2.0 | Only add if justified; notices, renderer footprint and interactions |
| PresentMon component | Later external frame telemetry | Core MIT; bundled SDK/vendor/third-party terms need separate audit | Select CLI versus service/library by capture/privilege needs; version/hash/source/notices and compatibility |
| GPU vendor SDKs | Optional sensors | Not reviewed or approved | Commercial redistribution and hardware support; not mandatory |

Primary sources: [Rust](https://rust-lang.org/policies/licenses/), [Windows bindings](https://github.com/microsoft/windows-rs), [rusqlite](https://github.com/rusqlite/rusqlite), [SQLite](https://sqlite.org/copyright.html), [Tauri](https://github.com/tauri-apps/tauri), [uPlot](https://github.com/leeoniya/uPlot), [ECharts](https://github.com/apache/echarts), [PresentMon license](https://github.com/GameTechDev/PresentMon/blob/main/LICENSE.txt).

## Foundation CI dependencies

`actions/checkout` v6 resolved through the official GitHub API to commit `d23441a48e516b6c34aea4fa41551a30e30af803` on 2026-12-02, used by immutable SHA; upstream [project](https://github.com/actions/checkout) publishes MIT terms. Hosted standard Ubuntu runner and preinstalled Python are CI environment dependencies; their image is mutable, so this docs-only workflow is not claimed hermetic. It uploads no artifacts/cache and uses read-only repository permissions. Pin other actions before introducing them.

## Review process

For every adopted package record exact version/hash, origin, license expression/text, purpose, direct/transitive status, maintained release evidence, latest security/advisory check date, required notices, binary components and redistribution constraints. Commit lockfiles and a machine-readable SBOM when product packages exist. Review install/build scripts, not just package names. Use minimal features and avoid abandoned network/hardware wrappers without a reviewed reason.

No HWiNFO/Afterburner/RTSS/Npcap/WinMTR/CapFrameX runtime integration is approved. GPL/composite/vendor licenses and commercial-use conditions may affect distribution; review exact artifacts before reuse. No paid SDK, license purchase or final project license is authorized. Public GitHub visibility alone does not choose an open-source license.
