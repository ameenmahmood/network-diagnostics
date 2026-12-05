# Development conventions

Read [AGENTS.md](AGENTS.md) and [PROJECT_STATUS.md](PROJECT_STATUS.md) before changes. Architecture/Phase 1 were approved on 2026-12-02; continue within that scope. Use the [development guide](docs/DEVELOPMENT.md) for pinned Rust commands and external build paths.

Use a focused `codex/<topic>` branch and Conventional Commits. A single stable main branch plus short-lived branches is sufficient. Fetch and inspect remote changes before pushing; reconcile safely and never force-push. The owner's 2026-12-05 standing authorization covers tested pushes and careful merges of ready PRs into main within approved scope. Review exact changes, resolve findings/conflicts, pass applicable local checks and current Windows/Linux/documentation/advisory CI, verify the tested head/merge tree and main's post-merge results, and honor repository protections without bypass. A reviewed and tested dependent stack may merge together with all included PRs recorded. Failed checks or unexplained changes stop merging; major-phase and security/privacy/expense/release boundaries still apply.

Use UTF-8, LF, descriptive names, typed boundaries, structured errors, and small modules. Document unsafe FFI safety contracts. Separate collector observations from rule conclusions. Dependency additions need purpose, exact version, maintenance/security/license review, and lockfile updates. No final project license has been selected.

For documentation changes run:

```powershell
python tools/check_docs.py
git diff --check
git diff --cached --check
git diff --cached --stat
git diff --cached
```

Stage an explicit file list. Inspect for sensitive material and accidental nested repositories. Update status and changelog. Commit after checks pass, push the branch, and verify the remote SHA. CI execution must be reported separately from local validation. The Rust workspace is implemented; use the current test/build/lint commands in [development](docs/DEVELOPMENT.md).

Use synthetic fixtures for known faults and negative controls. Live network probes are opt-in and low-rate. Hardware stress, active configuration changes, packet capture, elevated collection, and bandwidth tests need explicit approval. See [validation](docs/VALIDATION.md).

Source stays in OneDrive by owner choice. Use external cache/build/runtime directories and avoid concurrent builds or conflicting edits on multiple synchronized machines. An ignore rule prevents Git tracking, not OneDrive synchronization. Do not delete or move the nested clone during routine cleanup.
