# Sprint 3 — Live Mutation Engine (design)

Goal: "add a widget that shows my eBay profit today" → a widget appears on the desktop in seconds, in the
**installed** app (no Vite dev server), and one click reverts it. Generated code must never be able to touch keys,
IPC, files or other windows.

## Why the blueprint's version needs adjusting

The blueprint writes `.tsx` into `apps/shell/src/widgets/` and relies on Vite HMR. That only works in `pnpm tauri dev`.
Installed users have a compiled bundle, so generated widgets must be **compiled and loaded at runtime**.

## Design

| Piece | Decision |
| --- | --- |
| Storage | `widgets` + `mutation_snapshots` tables in `kestrel_realms.db` (migration v4). Every apply writes a full snapshot (source, prompt, timestamp). Revert = restore previous snapshot. Same guarantee as `git2`, no libgit2 build. |
| Generation | Agent tool `create_widget { name, source }` (Risk::Create → no approval on the default dial). Source is TSX that imports only `react` and `@kestrel/widget-sdk`. |
| Validation (Rust) | Reject imports other than the two allowed; reject `eval`, `Function(`, `import(`, `fetch`, `XMLHttpRequest`, `WebSocket`, `__TAURI`, `window.parent`, `top.`; size ≤ 64 KB. Static check first, sandbox second. |
| Compile | [Sucrase](https://github.com/alangpierce/sucrase) (TS + JSX → JS) inside the sandbox frame. Small, fast, no type checking needed. |
| Sandbox | Each widget renders in an `<iframe sandbox="allow-scripts">` (opaque origin: no cookies, storage, IPC or parent DOM) served from a bundled `widget-host.html` with its own strict CSP (`default-src 'none'; script-src 'self' blob:; style-src 'unsafe-inline'`). |
| SDK bridge | `widget-sdk` inside the frame is a postMessage client: the shell pushes `{ realm, accent, clock24, agentStats, roi }` snapshots; widgets can request only "open app X" and "ask Kestrel <text>", which the shell validates. |
| Crash/hang safety | Frame is size-capped and isolated; a watchdog reloads a frame that stops answering pings; a widget that throws on load is auto-reverted and the agent gets the error to fix. |
| UX | `/mutate <prompt>` in Spotlight + Drawer → tool card "Create widget …" → widget fades in → menu-bar "Revert last mutation" (1 click) + a Mutations history list in Settings. |

## Verification gate

- e2e: generate (fake IPC) → widget renders → revert removes it → history shows both snapshots.
- e2e: a widget that tries `window.parent`, `fetch`, `__TAURI_INTERNALS__` or `localStorage` gets nothing (sandbox).
- Rust: validator rejects every forbidden pattern; snapshots round-trip; revert of the first mutation deletes the widget.
- Real app under Xvfb: a generated widget appears without restarting.

## Must test on real hardware before shipping

WebKitGTK (Linux), WKWebView (macOS) and WebView2 (Windows) each treat sandboxed iframes + CSP slightly
differently. The frame must be verified on all three in CI release builds.
