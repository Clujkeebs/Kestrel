# Kestrel OS — Agent Rules

The self-modifying, AI-native operating system. This file is the contract for every coding agent.
Deep specs live in the Master Blueprint (chapters 17–20). Keep this file short and falsifiable.

## Current sprint

**Sprint 0 — done.** Obsidian desktop shell + window manager.
**Next: Sprint 1** — Rust vault (`keyring`) + multi-model streaming gateway (`reqwest` SSE).
Do not start a sprint until the previous sprint's verification gate is green.

## Monorepo boundaries

| Path                   | Owns                                                                | Language                  |
| ---------------------- | ------------------------------------------------------------------- | ------------------------- |
| `apps/shell`           | Desktop HUD: windows, dock, menu bar, Spotlight, drawer, apps        | React 19 + TS + Tailwind 4 |
| `apps/shell/src-tauri` | Tauri v2 host. **Wiring only** — IPC commands/events → kestrel-core | Rust                      |
| `crates/kestrel-core`  | Vault, gateway, realms, context engine, mutator, risk engine        | Rust (deterministic)      |
| `services/ghost-tab`   | Playwright/CDP Virtual-MCP worker (Sprint 4)                        | TS                        |
| `packages/protocols`   | Every IPC command/event name + payload type. Single source of truth | TS                        |

Inside `apps/shell/src`:

- `components/` — immutable OS chrome (`MenuBar`, `WindowManager`, `OSWindow`, `Dock`, `SpotlightPalette`, `AiDrawer`, …)
- `windows/` — built-in apps (Terminal, Docs, Vault & Settings). Register new apps in `apps/registry.tsx`.
- `stores/` — zustand stores. `windowStore` is the window manager's source of truth.
- `lib/actions.ts` — the ONE code path for OS actions (open app, switch realm, kill switch). Dock, Spotlight,
  Terminal, menus and shortcuts all call it. Don't duplicate behaviour.
- `widget-sdk/` — the only API surface widgets may import.
- `widgets/` — **mutation zone** (see rule 2).

## The 4 hard rules

1. **Strict sequential sprints.** One sprint at a time, in blueprint order. Each sprint ends with its gate green
   and a single commit `feat(sprint-N): …`. No speculative work on future sprints.
2. **Mutable UI lives ONLY in `apps/shell/src/widgets/`.** The Live Mutation Engine (Sprint 3) may write nowhere
   else. Widgets import only from `react` and `../widget-sdk` — never stores, IPC, `@tauri-apps/*` or `lib/`.
   Every widget is registered in `widgets/registry.ts`.
3. **Vault, network and security logic live in deterministic Rust (`crates/kestrel-core`).** Never in JS, never in
   `localStorage`, never inside an LLM prompt. The UI may only see `{ hasKey, masked }`. All provider HTTP
   (including Ollama on `localhost:11434`) goes through Rust `reqwest` — no `fetch` to model APIs from the WebView.
4. **Tauri v2 streaming + build hygiene.**
   - Stream LLM output with `app.emit("kestrel:token", chunk)`. Never buffer a full response in an `invoke` return.
   - Rust proxies all network calls (no WebView CORS surprises in production).
   - `vite.config.ts` keeps `server.watch.ignored: ["**/src-tauri/**", "**/.git/**"]` so Rust builds and
     mutation git snapshots never cause reload loops.

## IPC contract

Add a command/event to `packages/protocols/src/index.ts` **first**, then implement it in `kestrel-core`,
wire it in `src-tauri/src/lib.rs`, and call it from the shell through `apps/shell/src/lib/host.ts`.
Host code must degrade honestly in the browser preview (`inTauri()` false) — never fake data.

## Verification commands (run from repo root, all must pass)

```bash
pnpm tsc --noEmit          # type-check shell + protocols
pnpm build                 # tsc + vite production build of apps/shell
cargo check --workspace    # kestrel-core + Tauri host
```

Also: `cargo test -p kestrel-core`, `pnpm format`, `cargo fmt --all`.
Linux needs `libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev libjavascriptcoregtk-4.1-dev librsvg2-dev`
for any cargo command that touches `apps/shell/src-tauri`.

Run the app: `pnpm tauri dev` (desktop) or `pnpm dev` (browser preview at http://localhost:1420).

## Design system — "Tactile Obsidian & Living Ink"

- Tokens live in `apps/shell/src/styles/obsidian.css` (`@theme`). Use them (`bg-surface`, `text-ink`, `text-mute`,
  `text-faint`, `border-line`, `text-accent`), not ad-hoc hex values.
- One accent only: `--k-accent` (user-tunable, default Signal Orange `#FF5500`), text on accent uses
  `text-accent-ink`. Active realm color is `--k-realm` (wallpaper glow + realm dots only).
- Fonts: `Kestrel Sans` (Inter fork) / `Kestrel Mono` (JetBrains Mono fork), vendored in `src/assets/fonts`.
- Glass: `.k-glass`, `.k-glass-strong`; shadows: `.k-shadow-window`, `.k-shadow-pop`; inputs `.k-input`, buttons `.k-btn`.
- It is an OS, not a dashboard: no page scroll, no default scrollbars, no purple/blue AI gradients, no lorem ipsum,
  no fake data. Unbuilt features say honestly which sprint ships them.

## Gotchas learned the hard way

- zustand v5: selectors must return stable references. Use `useShallow` for arrays/objects, never `s => ({…})`.
- A `/g` regex shared across recursive calls loops forever (`lastIndex` reset). Create one per call.
- CSS animations with `fill-mode: both` override inline `transform`. Window entrance uses `backwards`.
- Window content is clipped by a rounded `overflow-hidden` frame; resize handles must live outside that frame.
