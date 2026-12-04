# Phase 1 implementation and acceptance evidence

Updated 2026-12-03. **Internal functional prototype; full Phase 1 acceptance is open.** No system/game diagnostic cause has been established. The owner's architecture approval is recorded separately from measured capability results.

## Checks performed

- Rust 1.100.1 MSVC compilation/linking and release build succeeded using existing C++/SDK tooling and isolated external caches.
- 41 ordinary Rust tests passed, covering configuration/measurement/scheduling/storage invariants and bounded offline replay. Six parser tests cover strict/duplicate schemas, byte/event/depth/group limits, coverage/timing/outcome contradictions, redaction and legacy/partial windows. Three portable integration tests round-trip actual synthetic SQLite exports through redacted/sensitive replay, compare deterministic golden metrics/path filtering and verify hostile text does not reach output or create runtime data. Prior storage tests cover policy, migration, restartable retention, quota, reader contention and rebuild cancellation. All database fixtures are synthetic and temporary.
- Two explicit native integration tests passed: IPv4/IPv6 loopback and an isolated actual-CLI lifecycle/export/crash-recovery test. A three-second two-target CLI session saved three replies per target and exited cleanly. An earlier end-to-end shutdown panic was found and fixed; no failed run was reported as completed.

The current native CLI lifecycle test also validates/replays its actual one-second loopback export. Local release build, strict Clippy, rustfmt, source inventory and current audit pass for 0.1.2. [Hosted Windows/Linux/advisory checks passed for replay code 9867075](https://github.com/ameenmahmood/network-diagnostics/actions/runs/47238785542), including both Windows native integrations; [documentation passed](https://github.com/ameenmahmood/network-diagnostics/actions/runs/47238808155). Existing workflows were manually dispatched after automatic runs did not appear. No real diagnostic DB or external target was used for replay development. Broader parser fuzzing and large-file performance remain open.
- Documentation checks pass for 31 Markdown files. Prior CI configuration failures were corrected and rerun; earlier storage implementation results remain in Git history. Current Git handoff is in PROJECT_STATUS.md.
- Current locked dependency review: 56 third-party package entries, 61 total source components in the generated SBOM. RustSec cargo-audit 0.23.0 found zero matching vulnerabilities and no warnings against database commit `7a3b44c6877a878e00632e8177af5636e07403ee` (1,597 advisories, checked 2026-12-03). Existing rusqlite backup/hooks features add no dependencies; pinned MIT terms were rechecked. No final product license was selected.
- The live-validation launcher used a non-elevated effective Windows token. This is local standard-user evidence, not a guarantee for all Windows policies/hardware.

## Approved 30-minute real-network run

The approved run started on 2026-12-02 and ended after a long collection pause. It retained 1,678 observations per target (5,034 total), leaving 122 unobserved trailing due slots per target in the planned 1,800-second window. This is partial coverage, not a successful uninterrupted 30-minute validation. The pause cause is not independently established. Gateway plus two approved public targets were sampled at one probe/second/target with a two-second timeout under normal development workload. No bandwidth/load injection, captures, driver changes, VPN changes or security changes. Raw observations and process resource samples are outside OneDrive/Git.

The recorded validation executable SHA256 is `8d4d9c2ffb2d45d7de98393ee865dde809e77f3ed9a5aacb825f541d11e825d9`. This is an initial prototype snapshot; later hardening separates actual echo-API invocation from worker entry and tightens export defaults. The initial snapshot incorrectly stored a completed state despite the uncovered tail. Its raw DB was preserved unchanged; detailed network/resource measurements and explicit partial-coverage analysis were saved only in user-local validation storage, not committed. The current code records terminal skipped ranges and session-end metadata, marks missing-slot sessions interrupted, checks the deadline again in queued workers and labels legacy coverage unknown. Pure scheduling and actual-coordinator synthetic regressions reproduce the terminal-gap case. No additional external run was started. Final-version three-second IPv4/IPv6 loopback saved three replies per target with zero missing due slots. Final-version atomic redacted JSON export of all 5,034 legacy observations was verified locally for omitted raw target/route identities and reasons.

Do not publish raw addresses, interface identities, route snapshots, local DBs or captures in this file. Only aggregate/sanitized results belong in source control.

## Acceptance matrix

| Gate | Current evidence / remaining limit |
| --- | --- |
| N1 route corpus | Native destination selection delegates to Windows; adapter and route wrappers implemented. Full 12-case multi-adapter/VPN/policy fixture coverage not completed |
| N2 native routes | IPv4/IPv6 loopback and standard-user discovery/probing paths exercised; actual multi-adapter/split VPN/IPv6 external validation remains conditional |
| N3 independent probes | Actual coordinator test with a synthetic two-second timeout target and unaffected one-Hz fast target passed; no packets sent by this test |
| N4 bounds/no catch-up | Pure rate/burst/freeze tests pass; global/per-target worker caps implemented; long-runtime handle/queue behavior needs soak evidence |
| N5 outcomes | Explicit reply/timeout/unreachable/local error/skipped/cancelled/unavailable, null RTT and skipped-range records; raw/filtered summaries implemented; terminal unobserved tail now explicitly recorded/tested; broader accounting/cancellation race corpus pending |
| N6 metrics | Golden vectors, empty/missing/zero RTT, adjacent jitter, baseline/zero-MAD/epoch reset tests pass; full episode/hysteresis replay corpus pending |
| N7 clocks | Synthetic UTC adjustments/collection gaps produce segments without changing elapsed time; real suspend/resume validation pending |
| N8 permissions/shutdown | Standard-user loopback and ordinary duration shutdown pass; denial handling/error mapping implemented, isolated actual-CLI shutdown/export/crash-recovery regression passes; broader native cancellation/handle-leak races pending |
| N9 storage | Persisted retention/quota, quota-aware migration backups, bounded restartable expiry, incremental reclaim, explicit legacy rebuild/rollback and writer/reader contention tests pass. Isolated actual child termination/recovery passes. Free-volume forecasting, backup lifecycle, corruption/power-loss and broader process-kill recovery matrix remain open; no hard filesystem quota guarantee |
| N10 export | Actual synthetic redacted/sensitive JSON exports load through bounded strict replay; golden metrics, path/quality separation, hostile input and no-runtime-write tests pass. Duplicate/schema/size/depth/record/group and coverage checks implemented; atomic export tests pass. Persistent catalog import, checksummed manifests/archives, broad fuzzing and wider compatibility/redaction corpus remain open |
| N11 real comparison | Approved run ended with partial coverage after a long pause; binary provenance retained and uncovered tail documented. Matched reference and uninterrupted final-version comparison remain open |
| N12 performance/soak | 159 passive self-resource samples over approximately 26 minutes were saved locally. Results are preliminary for one uncontrolled development workload; no final resource guarantee, 24-hour soak or game-impact validation |

Phase 2 is not started. Do not treat a working latency CLI or this short validation as completion of the diagnostic product or all Phase 1 acceptance gates. Continue hardening the open Phase 1 gates; a 24-hour external run requires separate consent beyond the approved 30 minutes.
