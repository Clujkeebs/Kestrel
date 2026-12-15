# Kestrel OS — Agent Rules

The self-modifying, AI-native operating system. This file is the contract for every coding agent.
Deep specs live in the Master Blueprint (chapters 17–20). Keep this file short and falsifiable.

## Current state

- **Shipped:** desktop shell + window manager · Rust keychain vault · streaming gateway (Anthropic, OpenAI, Google,
  xAI, Ollama) · Context Realms in SQLite (realm-scoped history built in Rust) · **agents with tools** (files + shell + **MCP servers** via `kestrel-core::mcp`)
  behind the per-realm **autonomy dial** and a deterministic risk engine · long-term realm memory (FTS5 + opt-in semantic recall: embeddings fused by RRF) ·
  **Live Mutation Engine** (agent-built widgets in a `kwidget://` sandbox, 1-click revert, history with diffs + undo any change) ·
  **Ghost-Tabs** (Rust CDP client, per-realm profiles, recipes, Peek, sign-in windows, record mode) ·
  **Context Engine** (`kestrel-core::context`: tool routing + `more_tools`, history digest, self-reporting actions; benchmark `examples/eval.rs`, `docs/CONTEXT-ENGINE.md`) · **Today + Tasks** (`kestrel-core::tasks`; home screen list, agent `add_task`/`complete_task`, device date in every prompt) · real terminal (PTY) · Files app · **Meetings** (live transcript via device dictation → `~/Meetings` → agent notes + tasks) · Spotlight search (files, realm chats + memory) · **encrypted folder sync** (`kestrel-core::sync`: age-encrypted per-device snapshots, LWW + tombstone merge) ·
  **Routines** (scheduled recipes/prompts, or triggered: `on:email` via read-only IMAP in `kestrel-core::mail`, `on:webhook` at `/v1/hooks/<token>`; event data is untrusted and taints the run; unattended runs decline anything that asks) + **Metal** (`crates/kestrel-runner`, `docs/METAL.md`, phone bridge → Android) · **Kestrel OS in any browser** (`kestrel-runner --serve` embeds the shell; `host.ts` → `/v1/ipc/<cmd>` + SSE `/v1/events`; per-account OS in `kestrel-runner::webos`, owner-only terminal; `docs/CLOUD.md`) · **App Forge** (`kestrel-core::forge`: prompted mini-apps in sandboxed windows + brokered storage; agents read/change app data, `import_into_app` CSVs; widgets read it via `useAppData`) ·
  **Initiative engine** (`kestrel-core::initiative`: works on your goals every 3 h in the daytime; Done for you / Needs you on Today) ·
  **web_search** (`kestrel-core::websearch`, keyless) · **Calendars** (`kestrel-core::calendar`: private iCal links in the vault, read-only, public-https-only fetch; on Today + agent `calendar_events`) · **Claude history import** (`kestrel-core::chats_import`) + Claude connector (`kestrel-core::connector`) ·
  **Auto model switching** (`kestrel-core::router`: per-step job → best connected model; `turn::convert_messages` crosses Anthropic/OpenAI formats mid-reply; usage counted per model) ·
  per-account time zones (`kestrel-core::clock`) · instant plain to-dos (`tasks::quick_task`, no model call) · **`.seed` export/import** (`kestrel-core::seed`: scrubbed export, validated import) ·
  **Passwords & cards** (`kestrel-core::wallet`: encrypted, masked to UI/agents, Rust types them into the Browser — logins only on their own site, cards only after a yes) · **Passkeys** (`kestrel-runner::passkey`: WebAuthn sign-in, public keys only, signatures checked in Rust) ·
  **Browser app** (real Chromium; live on iPad via the server) · **onboarding** (built-in setup guide agent `kestrel-setup` interviews, reads `~/Context` uploads, builds the setup) ·
  persistent server computer (`deploy/railway-boot.py`: Node/npm/git/apt survive restarts) ·
  crash isolation · CI + release pipeline · verified installers · **verified updates** (`kestrel-core::update`: GitHub Releases + SHA256SUMS) · kestrel.sh · Android launcher + Car Mode.
- **Next:** Sync transport without a shared folder (P2P via iroh), signed in-place updates (needs a signing key from
  the owner; verified-download updates already ship). Backlog: `docs/IDEAS.md`. Mutation design: `docs/SPRINT3-MUTATION.md`.
- Company blueprint (open-core boundary, rule cards, devices, payments roadmap, legal): `docs/BLUEPRINT.md`.
- Data: `kestrel_realms.db` in the OS app-data dir. Keys: OS keychain only. Agent file access: home folder only.

## Monorepo boundaries

| Path                   | Owns                                                                | Language                  |
| ---------------------- | ------------------------------------------------------------------- | ------------------------- |
| `apps/shell`           | Desktop HUD: windows, dock, menu bar, Spotlight, drawer, apps        | React 19 + TS + Tailwind 4 |
| `apps/shell/src-tauri` | Tauri v2 host. **Wiring only** — IPC commands/events → kestrel-core | Rust                      |
| `crates/kestrel-core`  | Vault, gateway, realms, context engine, mutator, risk engine        | Rust (deterministic)      |
| `crates/kestrel-runner`| Metal: headless routine runner fed by encrypted sync (no UI)        | Rust                      |
| `services/ghost-tab`   | Reserved. Ghost-Tabs shipped in Rust instead (`kestrel-core::{cdp,ghost}`) — no Node needed | — |
| `apps/web`             | kestrel.sh homepage + `install.sh`/`install.ps1` (static, prerendered) | React 19 + Tailwind 4   |
| `apps/android`         | Tier-1 launcher + Car Mode for CarPlay/Android Auto AI boxes        | Kotlin + Compose          |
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

1. **Gated tracks.** The core track (`kestrel-core` + shell) runs sprints in blueprint order; independent tracks
   (web, android, infra) may run in parallel. Nothing merges unless every verification command below is green.
   Commits: `feat(sprint-N): …` for core sprints, `feat(<track>): …` otherwise.
2. **Generated UI is data, never shell code.** The Live Mutation Engine stores agent-built widgets in the realm DB
   (`kestrel-core::mutator`: static validator + snapshots) and renders each in `<iframe sandbox="allow-scripts">`
   served from the Rust `kwidget://` origin (`public/widget-host.html` + `src/widget-host/`). Generated widgets may
   import only `react` and `@kestrel/widget-sdk`. Built-in seed widgets live in `apps/shell/src/widgets/` and
   import only `react` and `../widget-sdk`. Nothing generated is ever written into the shell's source tree.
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
pnpm test                  # vitest unit tests + cargo test --workspace
pnpm e2e                   # Playwright e2e against the built shell (fakes Tauri IPC faithfully)
```

Also before committing: `pnpm format`, `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
`pnpm web:build`. CI (`.github/workflows/ci.yml`) runs all of these. Releases: push a `v*` tag
(`.github/workflows/release.yml` builds installers + `SHA256SUMS`).
Linux needs `libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev libjavascriptcoregtk-4.1-dev librsvg2-dev`
for any cargo command that touches `apps/shell/src-tauri`.

Run the app: `pnpm tauri dev` (desktop) or `pnpm dev` (browser preview at http://localhost:1420).

## Design system — "Tactile Obsidian & Living Ink"

- Tokens live in `apps/shell/src/styles/obsidian.css` (`@theme`). Use them (`bg-surface`, `text-ink`, `text-mute`,
  `text-faint`, `border-line`, `text-accent`), not ad-hoc hex values.
- One accent only: `--k-accent` (user-tunable, default Signal Orange `#FF5500`), text on accent uses
  `text-accent-ink`. Active realm color is `--k-realm` (wallpaper glow + realm dots only).
- Fonts: **Geist** (interface) and **Geist Mono** (labels, code), vendored in `assets/fonts` (OFL) and embedded in the widget runtime; Settings → Appearance "System" switches to the device font. `Kestrel Mono` stays vendored for the terminal only.
- Looks are dark (obsidian …) or light (`paper`, `daylight`): `data-theme="light"` flips `--k-hi` and Tailwind white/black overlays. Use tokens and `--k-panel`/`--k-bar`/`--k-side`, never hard-coded dark hex.
- Surfaces are solid (no `backdrop-filter`: it re-renders everything behind it every frame and made iPads lag). `.k-glass`, `.k-glass-strong`; shadows: `.k-shadow-window`, `.k-shadow-pop`; inputs `.k-input`, buttons `.k-btn`.
- It is an OS, not a dashboard: no page scroll, no default scrollbars, no purple/blue AI gradients, no lorem ipsum,
  no fake data. Unbuilt features say honestly which sprint ships them.
- **No generic AI wording.** Banned in UI text and agent output: forge, unleash, seamless, supercharge, magic,
  AI-powered/AI-native, empower, elevate, cutting-edge, next-gen, delve, effortless, leverage, robust, world-class,
  sparkle/rocket emoji. `src/__tests__/no-generic.test.ts` fails the build on any of them; the persona bans them for
  agents. Add words to the list; never add exceptions. Name things with plain nouns ("My Apps", "Browser").

## How Kestrel's agents behave (persona lives in `crates/kestrel-core/src/persona.rs`)

- Solution-first: "that's tricky — here's how we set it up", never a bare "I can't".
- Don't nag: safe, reversible steps just happen. Ask only for money, sending-as-you, deleting, or irreversible.
  Those limits are enforced by deterministic Rust (risk engine / autonomy dial), not by the prompt.
- Never invent results. Unbuilt features say which sprint ships them.

## Gotchas learned the hard way

- zustand v5: selectors must return stable references. Use `useShallow` for arrays/objects, never `s => ({…})`.
- A `/g` regex shared across recursive calls loops forever (`lastIndex` reset). Create one per call.
- CSS animations with `fill-mode: both` override inline `transform`. Window entrance uses `backwards`.
- Window content is clipped by a rounded `overflow-hidden` frame; resize handles must live outside that frame.
- New `AppId`? Add it to `apps/types.ts`, `apps/registry.tsx` and `KNOWN` in `windowStore` (tsc enforces the last).
- e2e starts "already onboarded"; pass `openPage(browser, { onboarding: true })` to test first run.
- Don't initialize input state in an effect after open — it races the user's first keystrokes. Mount fresh instead.
- e2e: spawn servers in their own process group and kill the group; `npx` leaves orphans that hang the runner.
- Tauri IPC args are camelCase on the JS side (`providerId`) and snake_case in Rust (`provider_id`).
- Opaque-origin (sandboxed) iframes can't load module scripts (CORS) and can't use `tauri://` subresources in
  WebKitGTK. The widget runtime is a classic IIFE (`vite.widget-host.config.ts`) served from `kwidget://`.
- Playwright `addInitScript` runs in every frame — guard fakes with `if (window.top !== window) return`.
- A focused sandbox iframe swallows keystrokes: frames forward modifier combos (`type: "key"`), and the shell
  honours them only while that frame has focus (`lib/frameKeys.ts`).
- rustfmt reflows code between edits: re-read before scripted replacements, or anchors silently miss.
