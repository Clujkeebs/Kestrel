# Kestrel OS

**Stop renting apps. Mutate your OS.**

An open-source, AI-native, self-modifying operating system shell. A Tauri v2 desktop with a deterministic Rust core.
Plug in any model and reshape any part of the OS on the fly.

> Status: **Sprint 0: the desktop.** Obsidian window manager, dock, Spotlight, AI drawer, Terminal, Docs,
> Vault & Settings. The model gateway lands in Sprint 1.

## Run it

```bash
pnpm install
pnpm tauri dev      # native desktop app
pnpm dev            # browser preview → http://localhost:1420
```

Linux needs WebKitGTK: `libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev librsvg2-dev`.

## Fly it

| Keys                    | Action                                   |
| ----------------------- | ---------------------------------------- |
| `⌘K` / `Ctrl+K`         | Spotlight: apps, realms, actions, `/mutate` |
| `⌘J` / `Ctrl+J`         | AI Drawer                                |
| `F3`                    | Mission Control (every window at once)   |
| `⌘1–3`                  | Switch Context Realm                     |
| `⌘W` · `⌘M`             | Close · minimize window                  |
| Drag to an edge or the top | Snap left/right · maximize            |
| Right-click desktop     | Desktop menu                             |
| Hold ◉ in the menu bar  | Kill Switch                              |

## Layout

```
apps/shell            Tauri v2 + React 19 + Tailwind 4 desktop shell
apps/shell/src-tauri  Tauri host (IPC wiring only)
crates/kestrel-core   Deterministic Rust core: vault, gateway, realms, mutator, risk engine
services/ghost-tab    Virtual-MCP browser worker (Sprint 4)
packages/protocols    IPC contract shared by Rust and TS
```

Agent rules and verification gates: [`CLAUDE.md`](./CLAUDE.md).

License: Apache-2.0. Fonts: SIL OFL 1.1 (see `apps/shell/src/assets/fonts`).
