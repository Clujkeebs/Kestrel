# Kestrel OS

**Stop renting apps. Mutate your OS.**

An open-source, AI-native, self-modifying operating system shell. A Tauri v2 desktop with a deterministic Rust core.
Plug in any model and reshape any part of the OS on the fly.

> **Developer preview.** A real desktop: window manager, dock, Spotlight, a real terminal, Files, Docs, and an AI
> that can actually *do* things on your computer — read and write files, run commands — with Claude, GPT, Gemini,
> Grok or a free local Ollama model. You choose how much it may do on its own per realm (the autonomy dial);
> catastrophic actions are blocked by a deterministic Rust risk engine. Keys live in your OS keychain, never in the UI.

What's in it today:

- **Agents with tools** — files, shell, memory, web — behind a per-realm autonomy dial and a Rust risk engine.
- **Context Realms** — separate worlds (rules, chat, memory, browser logins) that never leak into each other.
- **Memory** — FTS5 recall, plus opt-in semantic recall (local Ollama embeddings, or OpenAI/Google).
- **Live Mutation Engine** — `/mutate` a widget onto your desktop; sandboxed, with diffs and one-click undo.
- **App Forge** — describe a tool, get a real windowed app with saved data, in the same locked sandbox.
- **Ghost-Tabs** — background browser tabs per realm: read pages, record a routine once, replay it.
- **Routines** — schedule recipes or agent tasks; unattended runs never auto-approve anything risky.
- **Sync + Metal** — end-to-end encrypted sync through any folder; [`kestrel-runner`](docs/METAL.md) keeps
  routines running 24/7 on a home server or VPS while your laptop sleeps.
- **`.seed` files** — share your whole setup (minus chats, memory, keys) as one scrubbed file.
- **Verified updates** — every installer is checked against the release's `SHA256SUMS` in Rust.

![Kestrel OS desktop](docs/screenshots/sprint-0-tauri.png)

## Install

```bash
curl -fsSL https://kestrel.sh/install.sh | sh          # macOS / Linux
```

```powershell
irm https://kestrel.sh/install.ps1 | iex               # Windows
```

Both installers verify every download against the release's `SHA256SUMS` and refuse to install on a mismatch.
Installers are published from tagged releases on [GitHub Releases](https://github.com/clujkeebs/kestrel/releases).

## No computer? Use it from an iPad or phone

Run Kestrel's engine on a small cloud server and open it in Safari. Railway takes about five taps, all in the
browser: see [`docs/CLOUD.md`](docs/CLOUD.md).

## Run it

```bash
pnpm install
pnpm tauri dev      # native desktop app (needs Rust; Linux also needs WebKitGTK, see CLAUDE.md)
pnpm dev            # browser preview → http://localhost:1420 (no keychain, honest about it)
pnpm web:dev        # kestrel.sh website
```

Connect a model: open **Vault & Settings → Providers**, paste a key (or point at Ollama), then press `⌘J` / `Ctrl+J`.

## Fly it

| Keys                       | Action                                        |
| -------------------------- | --------------------------------------------- |
| `⌘K` / `Ctrl+K`            | Spotlight: apps, realms, actions, `/mutate`   |
| `⌘J` / `Ctrl+J`            | AI Drawer (live streaming, Stop, model picker) |
| `F3`                       | Mission Control (every window at once)        |
| `⌘1–3`                     | Switch Context Realm                          |
| `⌘W` · `⌘M` · `⌘,`         | Close · minimize · settings                   |
| Drag to an edge or the top | Snap left/right · maximize                    |
| Right-click desktop        | Desktop menu                                  |
| Hold ◉ in the menu bar     | Kill Switch (stops every stream, agent, Ghost-Tab and routine in Rust) |

## Layout

```
apps/shell            Tauri v2 + React 19 + Tailwind 4 desktop shell
apps/shell/src-tauri  Tauri host (IPC wiring only)
apps/web              kestrel.sh homepage + installers
apps/android          Android launcher + Car Mode (CarPlay/Android Auto AI boxes)
crates/kestrel-core   Deterministic Rust core: vault, gateway, agent + risk engine, realms DB, PTY, files,
                      mutator, App Forge, Ghost-Tabs (CDP), routines, encrypted sync, seeds, updates
crates/kestrel-runner Metal: headless routine runner fed by encrypted sync (docs/METAL.md)
packages/protocols    IPC contract shared by Rust and TS
docs/IDEAS.md         150 ideas, prioritized, with the open-source projects to build on
```

## Quality bar

`pnpm tsc --noEmit && pnpm build && cargo check --workspace && pnpm test && pnpm e2e` — all green, enforced in CI.
Security model and how to report issues: [`SECURITY.md`](./SECURITY.md). Agent rules: [`CLAUDE.md`](./CLAUDE.md).

License: [Apache-2.0](./LICENSE). Fonts: SIL OFL 1.1 (see `apps/shell/src/assets/fonts`).
