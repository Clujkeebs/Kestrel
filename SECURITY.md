# Security

Kestrel OS runs AI agents with access to your keys, files and accounts. Security is the product, not a feature.

## Reporting a vulnerability

Please **do not** open a public issue. Use GitHub's private advisory form:
**Security → Report a vulnerability** on https://github.com/clujkeebs/kestrel. You'll get an acknowledgement
within 72 hours. We credit reporters in release notes unless you ask us not to.

## What we guarantee today

| Guarantee | How it's enforced | Tested by |
| --- | --- | --- |
| API keys never reach JavaScript, logs or `localStorage` | Keys go straight into the OS keychain via `kestrel-core::vault`; IPC only returns `{ hasKey, masked }` | `vault::tests`, e2e `vault saves a key…` |
| Provider errors never echo your key | Error bodies are truncated and the key is redacted in Rust before crossing IPC | `gateway::tests::http_error_body_is_redacted` |
| All model traffic goes through Rust | The WebView has no network access to model APIs (CSP `connect-src 'self' ipc:`) | Tauri CSP in `tauri.conf.json` |
| Kill Switch stops every in-flight stream | Deterministic `StreamRegistry::cancel_all` in Rust | `streams::tests`, e2e `Stop and the Kill Switch…` |
| Hostile input can't reach URLs or headers | Model ids, request ids and endpoints are validated before use | `gateway::tests::rejects_hostile_model_ids…` |
| A crashing app can't take down the desktop | Per-window error boundaries, root safe mode | e2e + manual |
| Corrupt saved state can't brick boot | Shape-validated rehydration of every persisted store; three failed starts in a row boot into Safe Mode (layout reset, widgets off) | e2e `corrupted saved state self-heals…` |
| Markdown can't inject script | Renderer emits React elements only; no raw HTML, only `http(s)`/`mailto` links | `lib.test.tsx` |
| Agent actions obey the autonomy dial | Deterministic `risk::decide` + hard-deny list in Rust, before any tool runs | `risk::tests`, `agent::tests`, e2e `agent.test.mjs` |
| Agents stay in your home folder and never overwrite | `files.rs` canonicalized paths, `create_new` writes | `agent::tests::agents_never_overwrite_and_stay_in_home` |
| Generated widgets can't reach the OS | Rust static validator, then `<iframe sandbox="allow-scripts">` on its own `kwidget://` origin with `default-src 'none'` | `mutator::tests`, e2e hostile widget, verified in the real WebKitGTK app |
| Forged apps are as locked down as widgets | Same Rust validator and `kwidget://` sandbox; their only storage is a Rust-brokered key/value store (JSON, 256 keys / 1 MB per app); seeds carry app code, never app data | `forge::tests`, e2e `forge.test.mjs` (parent DOM, storage and Tauri all blocked) |
| Ghost-Tabs can't reach your LAN or mix logins | Only public http(s) URLs (localhost, private, link-local and metadata IPs blocked); one browser profile per realm; web content is labelled untrusted for the model | `ghost::tests` (incl. a real Chrome run) |
| Web routines that act need approval | Recipes with click/type/press are High risk → ask on the default dial; read-only recipes run freely | `agent::tests::ghost_recipes_risk_follows_their_steps` |
| Shared `.seed` files leak nothing and can't take over | Export never includes chats, memory, keys or cookies, and redacts keys/emails/phones and typed recipe values. Import is validated in Rust (widget validator, Ghost-Tab URL policy), never overwrites and never arrives on Autopilot | `seed::tests`, e2e `seed.test.mjs` |
| Sync never exposes your data | Each device's snapshot is `age`-encrypted (scrypt passphrase) in Rust before it touches the sync folder; the passphrase lives only in the OS keychain; API keys and browser logins are never in a snapshot; merged items are re-validated as untrusted | `sync::tests` (incl. plaintext-never-on-disk + wrong passphrase), e2e `sync.test.mjs` |
| Memory only leaves the machine if you say so | Semantic recall is off by default; Ollama keeps embeddings local; OpenAI/Google are opt-in with the exact disclosure in the UI; every embedding request is made by Rust | `embed::tests`, `gateway::tests::embeddings_parse_for_each_provider`, e2e |
| Updates are verified | The app finds releases and downloads installers in Rust, only from this repo's GitHub releases, and deletes anything that doesn't match `SHA256SUMS`; the UI can't supply a URL | `update::tests` (tampered file deleted, off-site links refused) |
| Nobody-watching runs stay inside the dial | Routines (desktop or Metal) run with `unattended`: anything that would ask is declined and reported, never auto-approved; risky Ghost-Tab recipes need Autopilot; routines can't schedule routines; Kill Switch cancels them | `agent::tests::unattended_routines_decline_instead_of_waiting`, `routines::tests`, `kestrel-runner/tests/metal.rs` |
| MCP servers can't grab your keys or act unasked | Started with a cleared environment (only PATH/HOME/locale + the variables you configured, whose values live in the keychain); every tool is High risk unless you trust the server as read-only — tool annotations alone never lower risk; output is labelled untrusted | `mcp::tests` (env isolation with a real stdio server), `agent::tests::mcp_tools_go_through_the_risk_engine` |
| Prompt injection can't drive risky actions | `kestrel-core::firewall` strips invisible/bidi characters, defangs chat-template role tokens and flags instruction-like content from web pages, files and MCP tools; once a turn has read flagged content it is *tainted* and every Modify/High action needs the operator — even on Autopilot | `firewall::tests`, `agent::tests::flagged_content_taints_the_turn_even_on_autopilot` |
| Your keys never ride along or show up | Secret guard: a tool call whose input contains a stored API key is refused; tool output is scrubbed of stored keys, well-known key formats and PEM private keys before any model sees it; summaries in the UI and audit log are redacted too | `firewall::tests::secrets_are_redacted…`, `agent::tests::secret_guard_and_audit_log` |
| Every agent action is on the record | Hash-chained audit log in the realm DB (decision + outcome per tool call); "Verify log" recomputes the chain and names the first tampered entry | `audit::tests`, e2e Activity |
| Agents can't run up a bill | Per-realm monthly token budgets enforced in Rust before every paid request and between agent steps (routines report "needs you" instead of spending); local models never count | `budget::tests`, `agent::tests::budget_brake_stops_before_the_next_paid_step` |
| A shared Kestrel server keeps people apart | `kestrel-runner --serve`: accounts with argon2id passwords (no tokens to copy); each person adds their own model key, encrypted at rest with the server's age key; separate realm DB and file area per account; no shell tool; HttpOnly SameSite=Strict session cookie + required `X-Kestrel` header (CSRF); strict CSP; 16 KB headers / 64 KB bodies; one turn per account. The Android app keeps only the session, sealed with an Android Keystore key | `accounts::tests`, `kestrel-runner/tests/metal.rs::accounts_bring_their_own_key…`, `MetalClientTest` |
| Installers are verified | `install.sh` / `install.ps1` refuse to install anything not matching the release's `SHA256SUMS` | Manual tamper test |

## Design rules (from `CLAUDE.md`)

1. Secrets, network, permissions and money live in deterministic Rust (`crates/kestrel-core`), never in JS or in a prompt.
2. AI-generated UI is stored as data, validated in Rust, and only ever runs in an opaque-origin sandbox (`kwidget://`).
3. Tauri capabilities are least-privilege (`apps/shell/src-tauri/capabilities/default.json`).
4. Every dependency is audited in CI (`cargo-deny`, `pnpm audit`) and updated by Dependabot.

## Coming next

- Autonomy policy engine in Rust (allow-lists, "ask once per realm") — agents act without nagging, inside hard limits.
- Signed releases (Apple notarization, Windows Authenticode) and SLSA build provenance.
- WASM sandbox for generated apps; Firecracker microVMs for the cloud runner.
