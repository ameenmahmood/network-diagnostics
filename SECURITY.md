# Security and privacy model

Status: initial internal Rust network CLI implemented; threat-model controls below remain partly planned and are not a security certification. No privileged helper/desktop/cloud/updater exists. No private vulnerability-reporting channel is configured; do not publish secrets or personal diagnostics in public issues. Establish a private contact before external user testing. See [implementation limits](docs/DEVELOPMENT.md) and [validation](docs/PHASE_1_VALIDATION.md).

## Assets and trust boundaries

Protect local telemetry (addresses, endpoints, process/device/user identities, configurations), session integrity, imported files, future signing/update keys and any privileged helper. Trust boundaries: OS → collector; raw data → rule engine; agent → desktop; user process → privileged helper; imported bundle → parser; repository/dependencies → build; updater → executable; optional future AI/cloud → local evidence.

| Threat | Proposed controls | Validation / residual risk |
| --- | --- | --- |
| Renderer compromise triggers OS commands | Bundled UI, restrictive CSP, narrow Tauri commands/capabilities, no shell plugin or remote navigation | Validate every command server-side; capabilities do not make unsafe commands safe |
| Unprivileged client abuses helper | Separate ACL-restricted IPC, peer authorization, bounded allowlisted operations and parameters, explicit consent/time limits | Test unauthorized users, replay/oversized requests and helper shutdown; same-user compromise remains material |
| Hostile import/path traversal/zip bomb | Strict schemas/types/sizes, bounded decompression/entry counts, canonical relative paths, no external resolution/scripts/SQL | Fuzz parsers and archive limits before importing untrusted bundles |
| Telemetry exfiltration or identifying export | Local-only default, minimum fields, OS ACLs, export preview and per-export redaction | Seed sensitive fields in tests; metadata may still identify users; share deliberately |
| Sensitive logging/crash dump | Structured bounded logs with privacy filter, no raw payloads/credentials/command lines, dumps opt-in | Logs remain local; inspect staged files, never commit real telemetry |
| Native FFI corruption or late callbacks | Minimal unsafe surface, documented ownership, validated sizes, owned buffers/handles, cancellation cleanup | Race/error testing on Windows; Rust does not make FFI automatically safe |
| Dependency/build compromise | Minimal trusted packages, locked reviewed versions, action SHA pins, no unreviewed install scripts | Advisory/license checks; pinning does not establish absence of vulnerabilities |
| Update/signing compromise | Defer updater; later signed manifests/packages, protected keys, downgrade/rollback policy and verification | Code signing is not proof of benign software; release review needed |
| Resource exhaustion/observer effects | Bounded queues, probes, recorder/storage, single writer, parser and helper caps | Backpressure/drop health is visible; a monitor can still affect workload |
| AI/prompt injection later | External text treated as data; evidence-linked explanations; fixed capability interface, consent for transmission | AI cannot invent measurements, elevate, execute arbitrary commands or alter settings |

## Operational policy

Implemented Phase 1 boundary: [offline replay](docs/RECORDING_REPLAY.md) accepts bounded regular JSON files only, with strict fields/events, depth/count/byte limits, sanitized parser errors and schedule/coverage reconciliation. It never resolves embedded addresses/paths, writes imports to runtime storage or executes data. Its report omits imported identity/free-text fields. Archives, manifests and persistent catalog import are deferred; broad fuzzing remains open. Synthetic hostile-input tests are not a security certification.

Standard-user application by default. Elevation only for a specifically needed approved advanced operation, never the whole UI. Do not automatically add group memberships, install services/drivers, change firewall/antivirus/network settings, roll drivers back, disable updates, or modify games. No game memory, hooks, DLL injection, anti-cheat bypass, keyboard history or unauthorized interception. A manual lag shortcut records activation only.

No routine packet payload capture. Pktmon/ETW/advanced trace research is deferred, scoped and consent-based; collect the narrowest data for the shortest duration with measured overhead. Denial is a supported state, not a reason to bypass protections.

No external telemetry, crash uploads, AI API or cloud sync by default. Future integrations require consent, field preview/redaction, encrypted transport, retention/deletion policy and cost approval. Public repository authorization does not authorize publishing private diagnostic data. Runtime storage remains outside OneDrive; local SQLite is not app-encrypted by default and deletion cannot guarantee forensic erasure. See [storage](docs/STORAGE.md).

## Release gates

Before external user testing: review IPC/input/export boundaries, establish private reporting, assess dependency/SDK rights, measure standard-user behavior and observer effects. Before distribution: define supported OS/hardware/game matrix, review update/signing threat model, ship notices/SBOM and verify installer permissions. No purchase, final license, production deployment or public software release without explicit approval.
