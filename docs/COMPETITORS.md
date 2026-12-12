# Competitor research (Nov 30, 2026)

Two research passes over the consumer AI assistants (ChatGPT, Claude, Gemini, Meta AI, Copilot, Grok) and the agent
and automation products (Manus, Genspark, Perplexity Comet, OpenAI agent mode, Lindy, Zapier, Make, n8n, Relay,
Gumloop, Notion agents, Motion, Reclaim, Superhuman, Arc/Dia, Rabbit, Humane, Limitless, OpenClaw). Sources are news,
vendor forums, GitHub issues, Trustpilot/G2 and app stores; claims a source only repeated are marked there as unverified.

## What people hate (and what Kestrel does instead)

| They hate | Seen in | Kestrel |
| --- | --- | --- |
| Credits that burn unpredictably; paying for the agent's own mistakes and clarifying questions | Manus, Genspark, Lindy, Make, Gumloop, Notion | Free model to start, own keys any time; per-space token budgets with a hard brake; a usage meter; routines show a run's real per-step cost and ceiling before you save them. |
| Memory and chats that vanish; products shut down with 30 days' notice | ChatGPT memory wipes, Atlas, Relay, Humane, Limitless, Manus deletions | Everything in your own realm DB; one-zip export of all your data; a written 90-day notice promise; `.seed` export; open core you can self-host. |
| Agents that say "done" when a step failed | n8n, Zapier, Atlas | Self-reports come from the tool results in Rust; failed steps stay failed; agents are sent back when they stop midway. |
| Connectors that show "connected" while calls fail | Claude/ChatGPT MCP, Cursor, Gemini Workspace | Connector status is the live result of connecting; remote connectors re-authenticate (sign-in needed is shown, never "connected"). |
| Prompt injection from web pages and email | Perplexity Comet, OpenAI Atlas, Claude in Chrome | Web/email/tool output is untrusted and taints the turn; risky actions then need you; logins only fill on their own site. |
| Slow agents that need babysitting | OpenAI agent mode, Chrome auto browse | Plain to-dos in ~50 ms without a model; web_search without a browser; routines and the initiative engine run with the tab closed. |
| Caps on scheduled tasks (10) and paywalled agents | Gemini, ChatGPT Tasks, Spark (Ultra only) | Routines (schedule, weekdays, email, webhook) with no small cap; the initiative engine is on for free accounts. |
| Desktop-only agents | Cowork, Comet, Chrome auto browse, Perplexity PC | The whole OS runs in Safari on an iPad; work continues on the server. |
| Privacy surprises | Meta AI Discover feed | Nothing is public; connector tokens and keys stay in the vault, never in prompts. |

## What people love (and want more of)

- Not re-explaining themselves: Projects, Memory, Gems → Kestrel spaces, memory, Claude history import.
- Seeing every step the agent takes (Comet) → tool cards in chat, the activity log, the On its own report.
- Drafts written in the background, ready to send (Superhuman) → drafts in Kestrel/Drafts plus one-tap "Do it"; with email connected, On its own drafts replies to mail that needs you (read-only inbox search, never sends).
- Approve-before-send (Relay) → the autonomy dial and risk engine; approvals in chat.
- Agents that keep working after the laptop closes (Gemini Spark) → server routines and the initiative engine.
- Many connectors through one standard (Zapier MCP) → MCP, local and remote.

## "I wish it could…"

1. Message me first (opt-in proactive check-ins with quiet hours) → the On its own engine plus push notifications.
2. Search all my past chats and files reliably → Spotlight, `recall` and Claude chat import.
3. Edit memory precisely → Settings → Memory.
4. Work across apps on my iPad while I'm away → the server-hosted OS.
5. Know my shop (real listings and sales, not generic copy) → the setup guide loads order exports (Shopify, Etsy) into an Orders app and connects Stripe; connector reads (tools the server marks read-only, with read names) run without asking, writes always ask. Direct Shopify/Etsy connectors next.
6. Batch actions with one approval ("send these 8 replies?") → Allow all in chat and on Today.

## Recommendations, ranked

1. **Ownership and export** of memory, chats, apps and routines, plus a written promise that data is never deleted without notice. Shipped: "Download all my data" (one zip) in Settings → Account, and the promise on the homepage (#data) and in Settings.
2. **Remote connectors with OAuth** that refresh themselves and show their health honestly; Gmail, Calendar, Sheets, Shopify, Etsy and Stripe (read-only by default) first.
3. **One approval inbox on the phone** and **batch approval**. Shipped: "Waiting on your OK" on Today, kept across reloads, with Allow all.
4. **Predictable cost**: a usage meter, warnings before limits, and estimates before long runs. Shipped: all three (80% budget warning on Today plus a push).
5. **No small caps** on routines; the email trigger as a headline feature.
6. **Honest failures** everywhere: tools, connectors, agents.
7. **Undo and an activity log** for every action.
8. **Safe defaults** (OpenClaw's exposed admin panels are the warning).
