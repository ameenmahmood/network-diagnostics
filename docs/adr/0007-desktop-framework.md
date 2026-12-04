# ADR 0007: Defer the desktop until measurement and diagnosis work

Status: Accepted as design direction by owner on 2026-12-02. Original proposal date: 2026-12-02. Implementation and validation are tracked separately.

Context: polished graphs do not establish measurement or diagnostic validity. The UI must eventually support offline sessions, synchronized charts, keyboard/accessibility, tray and background-agent lifetime.

Decision proposal: no desktop scaffold in Phase 1. At Phase 5 prototype Tauri 2 + React/TypeScript + uPlot against bounded downsampled data, testing gaps, synchronized selection and memory/CPU. Compare ECharts if needed. User interface remains unprivileged and only exposes narrow commands.

Alternatives: Avalonia/.NET is a credible native desktop fallback; Electron offers mature web tooling but more bundled runtime; Qt is mature but requires module/license review. No framework benchmark has been performed, so size/overhead superiority is not established.

Consequences: retain UI-independent models/storage/rules now. WebView runtime/update/packaging and Linux desktop dependencies require later validation. If prototype fails overhead/accessibility gates, revise before full UI implementation. [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/), [capabilities](https://v2.tauri.app/security/capabilities/), [Avalonia](https://github.com/AvaloniaUI/Avalonia).
