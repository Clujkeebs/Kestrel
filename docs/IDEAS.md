# 150 ideas to make Kestrel better

Rules for this list: every idea has to make Kestrel more useful, safer or more delightful **without adding clutter**.
Most features should be invisible until you need them. Where a great open-source project already solves the hard
part, it's named — we build the glue and the taste, not the wheel.

**Priority:** 🔥 do next · ⭐ high value · 🌱 later

---

## The 12 to do next

1. 🔥 **Autonomy dial** (#6): agents stop asking permission for safe, reversible things; hard limits live in Rust.
2. 🔥 **Real terminal** (#33): a true shell in the Terminal app via `xterm.js` + `portable-pty`.
3. 🔥 **Context Realms in SQLite + local embeddings** (#16, #17): Sprint 2, makes the AI actually remember.
4. 🔥 **Tauri auto-updater with signed releases** (#121): ship fixes daily without reinstalling.
5. 🔥 **Live Mutation Engine in a WASM sandbox** (#56, #57): Sprint 3, "add a widget" just works, safely.
6. 🔥 **Encrypted sync over `iroh` + Loro CRDTs** (#80, #81): desktop ⇄ phone ⇄ car without trusting a server.
7. 🔥 **Voice everywhere** (#101): `whisper.cpp` in, `Kokoro`/`Piper` out, push-to-talk on every surface.
8. ✅ **Spotlight file + content search** (#26): files by name, this realm's chats (FTS5) and memory. *(shipped)*
9. 🔥 **Car Mode on AI boxes** (#104): the Android app's Car Mode on wireless CarPlay/Android Auto boxes.
10. ✅ **Prompt-injection firewall** (#3) before Ghost-Tabs ever touch the open web. *(shipped: `kestrel-core::firewall` + taint tracking)*
11. ✅ **MCP host** (#19): plug in thousands of existing MCP servers on day one. *(shipped: Settings → Connections)*
12. 🔥 **Crash reporting you control** (#14): opt-in, scrubbed, self-hostable (GlitchTip/Sentry protocol).

---

## A. Bulletproof foundation & security (1–15)

1. ⭐ **Policy engine in Rust** using [Cedar](https://github.com/cedar-policy/cedar): every agent action is checked against readable policies ("never spend > $50/day in eBay Resell").
2. ✅ **Spend caps per realm** *(shipped as monthly token budgets, enforced in Rust before every paid request and between agent steps)*
3. 🔥 **Prompt-injection firewall**: strip and flag instruction-like content from web pages, emails and files before it reaches a model; quarantine suspicious content with a visible badge.
4. ✅ **Secret scanner on every outbound request** *(shipped: secret guard in the agent loop)*: block any payload that contains a vault key pattern (defence against exfiltration).
5. ⭐ **Signed, reproducible builds** with SLSA provenance and [Sigstore cosign](https://github.com/sigstore/cosign); installers verify signatures, not just checksums.
6. 🔥 **Autonomy dial** per realm: *Ask every time* · *Ask for risky* (default) · *Autopilot within limits*. Risky = spends money, sends as you, deletes, irreversible.
7. ⭐ **Undo for agent actions**: every action records an inverse when one exists; "Undo last 5 agent actions" in Spotlight.
8. ✅ **Audit log** (append-only, hash-chained) *(shipped: Settings → Activity)* of every tool call, readable in Mission Control and exportable.
9. 🌱 **Hardware-key unlock** for the vault with [age-plugin-yubikey](https://github.com/str4d/age-plugin-yubikey) or passkeys.
10. ⭐ **Network allow-list per realm** for agent traffic (Ghost-Tabs can only reach domains you've approved).
11. 🌱 **Panic mode**: Kill Switch + lock vault + pause sync + revoke cloud sessions in one hold.
12. ⭐ **Least-privilege Tauri capabilities per window** (generated apps get none by default).
13. ⭐ **Fuzz the parsers** (SSE, markdown, `.seed`) with `cargo-fuzz` in CI.
14. 🔥 **Crash reports you control**: opt-in, PII-scrubbed, self-hostable ([GlitchTip](https://glitchtip.com)).
15. ✅ **Boot health check** *(shipped)*: if three boots crash in a row, start in Safe Mode with widgets disabled automatically.

## B. Context Engine & models (16–32)

16. 🔥 **Realm memory in SQLite + [sqlite-vec](https://github.com/asg017/sqlite-vec)**: one file per realm, portable, encrypted at rest.
17. 🔥 **Local embeddings** with [fastembed-rs](https://github.com/Anush008/fastembed-rs) / `ort`: zero-cost memory search, works offline.
18. ⭐ **Brain + Hands routing**: cheap fast model for mechanical steps, frontier model for planning, chosen automatically.
19. 🔥 **MCP host** with the official Rust SDK [`rmcp`](https://github.com/modelcontextprotocol/rust-sdk): connect any MCP server in one click.
20. ⭐ **AST-aware code context** with [tree-sitter](https://tree-sitter.github.io): send diffs and symbols, not whole files.
21. ⭐ **DOM distillation** with Mozilla [Readability](https://github.com/mozilla/readability) + accessibility tree for Ghost-Tabs.
22. ⭐ **Memory you can see and edit**: a "What Kestrel knows" pane per realm; delete anything, pin anything.
23. ⭐ **Cache-hit coach**: the ROI meter explains *why* a request missed the cache and fixes it.
24. 🌱 **Per-task budgets**: "spend at most $0.40 on this" enforced by the gateway.
25. ⭐ **Model compare**: run one prompt on 2–3 models side by side, keep the winner as the realm default.
26. 🔥 **Spotlight content search** with [tantivy](https://github.com/quickwit-oss/tantivy) across docs, chats, files.
27. ⭐ **Attach anything**: drag files, screenshots or folders into the drawer; PDFs, images and code handled natively.
28. 🌱 **Local model manager**: pull and run [Ollama](https://ollama.com) / [llama.cpp](https://github.com/ggml-org/llama.cpp) models from Settings, with RAM/VRAM fit hints.
29. 🌱 **Personal fine-tunes** (LoRA) from your own corrections, opt-in, trained locally or on rented GPUs.
30. ⭐ **Conversation branches**: fork any message, compare branches, merge the good one back.
31. ✅ **Offline mode** *(shipped: falls back to your local Ollama model and says so)*: if the network drops, the drawer falls back to your local model automatically and says so.
32. 🌱 **Evals for your workflows** with [promptfoo](https://github.com/promptfoo/promptfoo): know a model upgrade didn't break your automations.

## C. Desktop shell & the little things (33–55)

33. 🔥 **Real terminal**: [xterm.js](https://xtermjs.org) + Rust `portable-pty`; Kestrel commands still work as built-ins.
34. ⭐ **Window tabs**: drop one window onto another to tab them.
35. ⭐ **Workspaces per realm**: switching realm swaps the window layout too.
36. ⭐ **Keyboard tiling**: ⌘⌥←/→ halves, thirds, quarters; remembers layouts per monitor.
37. ⭐ **Multi-monitor** support with per-display docks.
38. ⭐ **Notification center** with Do Not Disturb, grouped by realm and agent.
39. ⭐ **Clipboard history** (local only, secrets auto-skipped) in Spotlight.
40. ⭐ **Global hotkeys** via `tauri-plugin-global-shortcut`: summon Spotlight from any app.
41. ⭐ **Quick Look**: press Space on a file or link to preview it.
42. 🌱 **Light mode "Archival Bone"** and auto-switch at sunset.
43. ⭐ **Wallpaper studio**: generative contour wallpapers seeded from your realm name.
44. ⭐ **Dock badges** (unread, running agents, errors) and right-click dock menus.
45. ⭐ **Window snapping to edges of other windows**, not just the screen.
46. 🌱 **Focus Terminal Mode**: one hotkey collapses everything into a full-screen command line.
47. ⭐ **Command history across apps**: "re-run what I did yesterday at 3pm".
48. ⭐ **Text expansion / snippets** with variables, per realm.
49. 🌱 **Screen recorder + GIF export** for sharing setups (`xcap` crate).
50. ⭐ **OCR anything on screen** with [ocrs](https://github.com/robertknight/ocrs) and send it to the drawer.
51. ⭐ **Sounds**: subtle optional UI sounds for agent done/error.
52. ✅ **Onboarding in 5 minutes** *(shipped: Setup Assistant — model, dial, first task)*: seed picker, drop your files, short voice interview, first agent live.
53. ⭐ **Accessibility pass**: full keyboard navigation, screen-reader labels, reduced motion, high-contrast accent.
54. 🌱 **Widget gallery**: browse and add widgets without typing a prompt.
55. ⭐ **"What's new" card** after updates, in two lines, dismissible forever.

## D. Self-modification & App Forge (56–67)

56. 🔥 **Live Mutation Engine**: prompt → widget in `src/widgets/` → git snapshot → hot reload → 1-click revert (Sprint 3).
57. 🔥 **WASM sandbox for generated apps** with [Wasmtime](https://wasmtime.dev) / [Extism](https://extism.org): no file or network access unless granted.
58. ⭐ **Mutation preview**: see the widget in a sandbox before it touches your desktop.
59. ⭐ **Mutation diff viewer** with [difftastic](https://github.com/Wilfred/difftastic)-style structural diffs.
60. ⭐ **Time machine for the shell**: scrub through every mutation like a video timeline.
61. ⭐ **App Forge templates**: CRM, tracker, inventory, journal, dashboards built on one data layer.
62. ⭐ **Shared data layer for generated apps** (per-realm SQLite tables with schemas), so apps can talk to each other.
63. 🌱 **Rich docs** with [Tiptap](https://tiptap.dev)/ProseMirror and AI co-editing with tracked changes.
64. 🌱 **Whiteboard app** built on [tldraw](https://tldraw.dev) or [Excalidraw](https://excalidraw.com).
65. 🌱 **Code editor app** with [CodeMirror 6](https://codemirror.net) and AI inline edits.
66. ⭐ **Self-healing widgets**: a widget that crashes gets auto-repaired by the agent and offered as a diff.
67. ⭐ **Generated apps follow the design system**: the widget SDK ships primitives so AI output always looks native.

## E. Ghost-Tabs & automation (68–79)

68. 🔥 **Ghost-Tab recorder** on [Playwright](https://playwright.dev) + CDP, compiled into typed MCP tools.
69. ⭐ **Self-healing selectors**: DOM, accessibility role and visual fallback (learned from [Stagehand](https://github.com/browserbase/stagehand) / [browser-use](https://github.com/browser-use/browser-use) patterns).
70. ⭐ **Peek & Take Over**: watch any background tab live and grab the mouse when it gets stuck.
71. ⭐ **Scheduled automations** with a cron-style UI ("every weekday at 8am").
72. ⭐ **Triggers**: run when an email arrives, a file appears, a price drops.
73. ⭐ **Per-realm cookie jars**, encrypted, never shared across realms.
74. 🌱 **CAPTCHA and 2FA hand-off** to your phone instead of failing silently.
75. ⭐ **Dry-run mode**: an automation shows what it *would* click before it does.
76. ⭐ **Rate limiting and politeness** built in, so automations don't get you banned.
77. 🌱 **Recipe sharing** with automatic secret stripping.
78. ⭐ **Visual workflow canvas** in Mission Control ([React Flow](https://reactflow.dev)).
79. 🌱 **Desktop automation** for native apps through accessibility APIs.

## F. Sync, cloud & multi-device (80–91)

80. 🔥 **Peer-to-peer encrypted sync** with [iroh](https://github.com/n0-computer/iroh): devices talk directly, a relay only when needed.
81. 🔥 **Conflict-free sync** with [Loro](https://loro.dev) or [Automerge](https://automerge.org) CRDTs for docs, realms and settings.
82. ⭐ **End-to-end encryption** with [age](https://age-encryption.org): the cloud only ever stores ciphertext.
83. ⭐ **Cloud VM runner**: [Firecracker](https://firecracker-microvm.github.io) microVMs that sleep to disk and wake in under a second, which keeps costs at a few dollars a month.
84. ⭐ **Phone as remote**: approve actions, watch agents, kill switch, from the Android app or a PWA.
85. ⭐ **Sync to Metal**: open the laptop and the cloud session's state hydrates locally in seconds.
86. ⭐ **Selective sync per realm** (e.g. never sync Personal to a work laptop).
87. 🌱 **Self-host the relay** with one Docker command for people who want zero third parties.
88. ⭐ **Backups**: versioned, encrypted snapshots to any S3-compatible bucket ([Litestream](https://litestream.io) for SQLite).
89. 🌱 **Family sharing**: shared realms with separate vaults.
90. ⭐ **Device list**: see and revoke every device that can sync.
91. 🌱 **Mesh networking** via [Tailscale](https://tailscale.com)/[Headscale](https://github.com/juanfont/headscale) to reach home models from anywhere.

## G. Android, CarPlay & voice (92–105)

92. ⭐ **Android launcher** (Tier 1, in progress): home screen, app drawer, voice orb, Car Mode.
93. ⭐ **Elevated Android features without root** via [Shizuku](https://github.com/RikkaApps/Shizuku).
94. 🌱 **On-device Linux** with the Android Virtualization Framework, or Termux as a fallback, for local agents.
95. ⭐ **Notification intelligence**: summarize and triage Android notifications per realm.
96. ⭐ **Share sheet target**: share anything on the phone into a Kestrel realm.
97. ⭐ **Home screen widgets** (Jetpack Glance) for agents, ROI and approvals.
98. ⭐ **Wear OS tile** for approvals and the Kill Switch.
99. 🌱 **iOS companion** (SwiftUI) for approvals and voice; full CarPlay needs Apple's CarPlay entitlement, which we apply for.
100. ⭐ **PWA control panel** so any phone works today, no app store needed.
101. 🔥 **Voice everywhere**: [whisper.cpp](https://github.com/ggml-org/whisper.cpp) for speech-to-text, [Kokoro](https://huggingface.co/hexgrad/Kokoro-82M) or [Piper](https://github.com/rhasspy/piper) for speech, [Silero VAD](https://github.com/snakers4/silero-vad) for turn-taking.
102. 🌱 **Wake word** with [openWakeWord](https://github.com/dscripka/openWakeWord) ("Hey Kestrel"), on-device only.
103. ⭐ **Car Mode maps** with [MapLibre](https://maplibre.org) + OpenStreetMap/[Protomaps](https://protomaps.com) for an in-car map that's free and private.
104. 🔥 **Car Mode on AI boxes**: the APK runs on wireless CarPlay/Android Auto boxes and boots straight into Car Mode.
105. ⭐ **Speed-gated driving safety**: only voice and big targets above walking speed; no reading while moving.

## H. Install, update & distribution (106–121)

106. ✅ **One-line installers** with checksum verification (`install.sh`, `install.ps1`).
107. ⭐ **Homebrew cask**, **winget**, **Scoop**, **Flathub**, **AUR**: a package per OS.
108. ⭐ **Portable mode**: run from a USB stick with all data next to the app.
109. ⭐ **Apple notarization + Windows signing** so there are no scary warnings.
110. ⭐ **Delta updates** to keep downloads small.
111. ⭐ **Release channels**: stable, beta and nightly, switchable in Settings.
112. ⭐ **Rollback an update** from Settings if something breaks.
113. 🌱 **Bootable Kestrel ISO** (later) built on an immutable base ([OSTree](https://ostreedev.github.io/ostree/)).
114. ⭐ **Uninstaller that leaves nothing behind**, with an option to keep or export data.
115. ⭐ **Web demo** on kestrel.sh: the real shell running in the browser (no keys, honest about it).
116. ⭐ **Docs site** with [Starlight](https://starlight.astro.build).
117. ⭐ **Changelog generated from conventional commits**.
118. ⭐ **Status page** for the cloud runner.
119. ⭐ **Privacy-respecting site analytics** with [Plausible](https://plausible.io) or [Umami](https://umami.is).
120. 🌱 **F-Droid** listing for the Android app.
121. 🔥 **Auto-updater** with `tauri-plugin-updater` and signed update manifests.

## I. Business-in-a-box (122–131)

122. ⭐ **Business Command Center**: CRM, orders, support inbox and P&L on one local database.
123. ⭐ **Stripe / Shopify / eBay connectors** through MCP, read-only first, write behind the autonomy dial.
124. ⭐ **Morning briefing**: one screen of what happened overnight, with diffs to approve.
125. ⭐ **Shift Mode**: queue goals before bed, wake up to results.
126. ⭐ **Listing generator** for resellers: photos → title, description, price from sold comps.
127. 🌱 **Invoice and receipt capture** with OCR into the P&L.
128. ⭐ **Customer support triage** that drafts replies for one-tap approval.
129. 🌱 **Paper trading lab** with hard Rust risk limits before anything touches real money.
130. ⭐ **Content calendar** that drafts posts and schedules them.
131. ⭐ **0% revenue tax**, written into the license FAQ.

## J. Community, growth & marketplace (132–143)

132. ⭐ **`.seed` files**: share your whole setup (layout, realms, widgets, automations) with secrets stripped.
133. ⭐ **Seed cards**: a pretty image of your setup with a 1-click boot link.
134. ⭐ **The Hub**: a marketplace for seeds and automations, with an 85/15 creator split and a security pipeline that runs every submission in a sandbox.
135. ⭐ **Public benchmark site** for the Context Engine (cost and quality, reproducible).
136. ⭐ **"Watch the OS build itself"** devlog, generated from commits and recorded with the built-in recorder.
137. ⭐ **Good-first-issue bot** that labels and explains starter tasks.
138. ⭐ **Discord / Matrix community** with an agent that answers from the docs.
139. 🌱 **Creator bounties** for the first 50 great seeds.
140. ⭐ **Referral credits** for cloud hours, not cash.
141. ⭐ **Public roadmap** voted on by users, synced from GitHub issues.
142. 🌱 **Hackathons** with seed prizes.
143. ⭐ **Translations** (i18n) via community, starting with Spanish, Portuguese, German and Japanese.

## K. Privacy, family & trust (144–150)

144. ⭐ **Privacy dashboard**: every byte that left the machine, to which provider, from which realm.
145. ⭐ **Local-only realms**: a realm that can only use local models, enforced in Rust.
146. ⭐ **PII redaction** before cloud calls (names, emails, card numbers), reversible on the way back.
147. 🌱 **Guardian mode** for families: kid-safe realms, DNS filtering, paper trading only, remote kill switch.
148. ⭐ **Data export** of everything, in open formats, any time.
149. ⭐ **Zero telemetry by default**, and a page that proves it.
150. ⭐ **Plain-English permission prompts**: "This automation wants to send emails as you from eBay Resell. Allow once / always / never."

---

### How we'll avoid clutter

- **Spotlight is the front door.** New capabilities show up as Spotlight actions before they get UI.
- **One accent, one dock, one drawer.** No new permanent chrome without removing something.
- **Progressive disclosure.** Advanced settings live behind "More", defaults are good enough for most people.
- **Every feature ships with an off switch.**
