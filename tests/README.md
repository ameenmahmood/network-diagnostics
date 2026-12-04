# Test evidence policy

Application tests now live next to the Rust model/core/collector/storage/coordinator code. Run `.\tools\dev.ps1 test --workspace --locked`; explicit native loopback tests are ignored by default and run separately. `python tools/check_docs.py` checks documentation only. See [development commands](../docs/DEVELOPMENT.md) and [actual evidence](../docs/PHASE_1_VALIDATION.md).

After approval, add synthetic fixtures and core tests for the [Phase 1 acceptance criteria](../docs/PHASE_1_PLAN.md) and follow the [validation strategy](../docs/VALIDATION.md). Clearly label live, replayed, synthetic and sanitized data. No personal logs, raw captures, local telemetry databases or real device/network identifiers in Git.

Native integration results must record the tested OS/toolchain and distinguish unavailable hardware/capabilities. Never infer Windows, Linux, game, anti-cheat or diagnostic accuracy validation from mock tests.
