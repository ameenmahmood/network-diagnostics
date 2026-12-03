# Phase 1 implementation and acceptance evidence

Updated 2026-12-02. **Internal functional prototype; full Phase 1 acceptance is open.** No system/game diagnostic cause has been established. The owner's architecture approval is recorded separately from measured capability results.

## Checks performed

- Rust 1.100.1 MSVC compilation/linking and release build succeeded using existing C++/SDK tooling and isolated external caches.
- 18 ordinary Rust tests passed, covering configuration limits/missing values, statistics and gap jitter, baseline/route resets, clock jumps/gaps, no catch-up/rate budget, byte-order/scope conversion, status mapping, SQLite rollback/recovery, future schema/failed migration, simulated disk-full, integer overflow, export redaction/CSV safety, and the actual coordinator with independently delayed synthetic probes.
- Two explicit native integration tests passed: IPv4/IPv6 loopback and an isolated actual-CLI lifecycle/export/crash-recovery test. A three-second two-target CLI session saved three replies per target and exited cleanly. An earlier end-to-end shutdown panic was found and fixed; no failed run was reported as completed.
- rustfmt and strict Clippy passed. Documentation checks pass for 30 Markdown files. Hosted Windows/Linux/advisory CI passed for hardening commit `a2e5ee3`; the initial invalid job-level runner context was corrected before that successful run.
- Current locked dependency review: 56 third-party package entries, 61 total source components in the generated SBOM. RustSec cargo-audit 0.23.0 found zero matching vulnerabilities and no warnings against database commit `95ffa3a6ea9f8b8b614bc6c85eff2937f9cc758b` (1,596 advisories, updated 2026-12-02). No final product license was selected.
- The live-validation launcher used a non-elevated effective Windows token. This is local standard-user evidence, not a guarantee for all Windows policies/hardware.

## Approved 30-minute real-network run

In progress at the initial implementation checkpoint: gateway plus two approved public targets, one probe/second/target, two-second timeout, normal development workload. No bandwidth/load injection, captures, driver changes, VPN changes or security changes. Raw observations and process resource samples are outside OneDrive/Git.

The recorded validation executable SHA256 is `8d4d9c2ffb2d45d7de98393ee865dde809e77f3ed9a5aacb825f541d11e825d9`. This is an initial prototype snapshot; later hardening separates actual echo-API invocation from worker entry and tightens export defaults. Record the completed run's aggregate outcome and final-version smoke results before claiming a final-version 30-minute validation.

Do not publish raw addresses, interface identities, route snapshots, local DBs or captures in this file. Only aggregate/sanitized results belong in source control.

## Acceptance matrix

| Gate | Current evidence / remaining limit |
| --- | --- |
| N1 route corpus | Native destination selection delegates to Windows; adapter and route wrappers implemented. Full 12-case multi-adapter/VPN/policy fixture coverage not completed |
| N2 native routes | IPv4/IPv6 loopback and standard-user discovery/probing paths exercised; actual multi-adapter/split VPN/IPv6 external validation remains conditional |
| N3 independent probes | Actual coordinator test with a synthetic two-second timeout target and unaffected one-Hz fast target passed; no packets sent by this test |
| N4 bounds/no catch-up | Pure rate/burst/freeze tests pass; global/per-target worker caps implemented; long-runtime handle/queue behavior needs soak evidence |
| N5 outcomes | Explicit reply/timeout/unreachable/local error/skipped/cancelled/unavailable, null RTT and skipped-range records; raw/filtered summaries implemented; broader accounting/cancellation race corpus pending |
| N6 metrics | Golden vectors, empty/missing/zero RTT, adjacent jitter, baseline/zero-MAD/epoch reset tests pass; full episode/hysteresis replay corpus pending |
| N7 clocks | Synthetic UTC adjustments/collection gaps produce segments without changing elapsed time; real suspend/resume validation pending |
| N8 permissions/shutdown | Standard-user loopback and ordinary duration shutdown pass; denial handling/error mapping implemented, isolated actual-CLI shutdown/export/crash-recovery regression passes; broader native cancellation/handle-leak races pending |
| N9 storage | Transaction rollback, failed/future schema, simulated disk-full and crash-status recovery tests pass; quota/free-space/compaction/configuration and broader process-kill recovery matrix incomplete; isolated actual child termination/recovery passes |
| N10 export | JSON/CSV and consistent snapshot, default redaction tests pass; no importer yet; atomic no-overwrite/failed-output cleanup test passes; broader redaction/round-trip tests pending |
| N11 real comparison | Approved 30-minute run in progress; exact binary provenance recorded. Matched reference and final-version comparison still to be recorded |
| N12 performance/soak | Passive self-resource sampling during the approved run; no final resource guarantee or 24-hour soak result. No game-impact validation |

Phase 2 is not started. Do not treat a working latency CLI or this short validation as completion of the diagnostic product or all Phase 1 acceptance gates. Continue hardening the open Phase 1 gates; a 24-hour external run requires separate consent beyond the approved 30 minutes.
