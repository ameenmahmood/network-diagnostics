# Test evidence policy

No application tests exist yet because substantial application implementation awaits architecture review. `python tools/check_docs.py` validates documentation links/style only; it is not a diagnostic test suite.

After approval, add synthetic fixtures and core tests for the [Phase 1 acceptance criteria](../docs/PHASE_1_PLAN.md) and follow the [validation strategy](../docs/VALIDATION.md). Clearly label live, replayed, synthetic and sanitized data. No personal logs, raw captures, local telemetry databases or real device/network identifiers in Git.

Native integration results must record the tested OS/toolchain and distinguish unavailable hardware/capabilities. Never infer Windows, Linux, game, anti-cheat or diagnostic accuracy validation from mock tests.
