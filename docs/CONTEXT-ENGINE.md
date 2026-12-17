# The Context Engine

Kestrel's promise is that a mid-size model does better inside Kestrel than on its own: fewer
tokens, fewer wrong moves, steadier answers. This page is how that's done and how it's measured.

## What it does (`crates/kestrel-core/src/context.rs`, `agent::run`)

1. **Tool routing.** Every model call used to carry all 27 tool descriptions (~4,700 tokens).
   Now the base agent gets 8 everyday tools (tasks, memory, files) plus only the groups the
   request is about — build, look, schedule, rules, web, folders, team, accounts, email,
   calendar, message, payments, shell — matched by plain words in the latest two messages. The
   model can load any other group itself with `more_tools`. Fewer tools is also fewer wrong
   choices for a weaker model. `message` carries `draft_message` and `send_email` ("send ",
   "email", "chase"…); `send_email` is only offered when a sending account is saved (Settings →
   Connections → Email sending), so without one the model drafts instead. `payments` carries
   `create_payment_link` ("payment link", "invoice", "deposit", "get paid", "stripe"…).
2. **History compaction.** The last 8 messages go in word for word. Older ones are folded into
   one digest marked "already handled — don't act on it again", each trimmed, capped at
   6,000 characters. (Without that mark, trimmed history made a model redo earlier requests.)
3. **Self-reporting actions.** When every action in a step speaks for itself (add a task,
   remember, write a file, change the look, schedule, draft a rule, build an app/widget) and all
   succeeded, Kestrel writes the confirmation from what actually happened instead of calling the
   model again. One model call instead of two: half the tokens, half the wait, and the report
   can't be wrong. Questions ("…and what's on my list?") still go back to the model.
4. **Dates in code.** `add_task` takes words ("friday", "tomorrow", "in 3 days") and Rust
   works out the date from the operator's device date; if the operator named one day and the
   model's date disagrees, the operator's day wins.
5. **Cut-off recovery.** If the connection breaks after actions already ran, the reply lists what
   was done instead of showing an error.
6. **A short system prompt.** The same rules in 362 tokens instead of 717, including "earlier
   requests are already handled; act only on the latest message".
7. **Reliability around the model** (earlier work, same goal): free-tier agent turns start on a
   model that calls tools; busy/failing models hand over to the next free one; promises with no
   action ("Adding both now.") and claims with no tool call are caught and retried; code the
   model writes is parsed before it's saved and errors go back to it with the line.

`KESTREL_CONTEXT_ENGINE=off` turns 1–3 off for comparisons.

## How it's measured (`crates/kestrel-core/examples/eval.rs`)

Twelve everyday tasks in one conversation, through the real agent loop, against a real model
(Kilo's free tier, no key). Each is checked against what Kestrel actually stored or answered —
never the model's own claim: a task with Friday's date, two tasks from one sentence, a memory,
recalling it, writing a file with exactly three lines, quoting its second line, ticking a task
off, arithmetic, building an app, changing the accent, a daily 9am routine, a rule card.

```bash
cargo run --release -p kestrel-core --example eval -- kilo-auto/free 3
```

```bash
KESTREL_CONTEXT_ENGINE=off cargo run --release -p kestrel-core --example eval -- kilo-auto/free 3
```

`cargo run -p kestrel-core --example budget` prints where a call's tokens go.

## Results (Nov 29 2026, Kilo free tier, no key)

Main model: `kilo-auto/free` (agent turns run on nvidia/nemotron-3.5-super-vl:free).

| Build | Pass | Prompt tokens per task | Time per task |
|---|---|---|---|
| Before (all 27 tools, full history, long prompt) | 24/24 | 11,928 | 4.4 s |
| Routing + compaction | 23/24 | 6,414 | 4.4 s |
| + digest marked "already handled", short prompt | 36/36 | 5,181 | 4.0 s |
| + self-reporting actions, dates in code, cut-off recovery | **24/24** | **3,130 (−74%)** | **2.9 s** |

A smaller, weaker free model (`nvidia/nemotron-3.5-lightning:free`) on the same 12 tasks:

| Build | Pass | Prompt tokens per task |
|---|---|---|
| Context Engine, before dates-in-code and the multi-part check | 10/12 | 3,663 |
| Now | **24/24** | 3,405 |

Its two misses were date arithmetic ("Friday" filed as Saturday) and doing one of two things
asked. Both are now handled in code: due dates can be words ("friday", "in 3 days") that Rust
resolves against the operator's own date, and if the operator named exactly one day, their
day wins over the model's arithmetic; a multi-part task request handled with one call gets
another step instead of Kestrel's short confirmation.

The rate limit is per call, not per token, and Kilo's keyless allowance is about 200 calls an
hour per IP address, shared by every account on a server. Self-reporting actions halve the
calls for everyday actions, which stretches it.

## The app kit (Nov 29 2026)

Apps used to be hand-written markup: long, often broken, plain-looking. The sandbox now ships a
kit (`apps/shell/src/widget-host/kit.tsx`): `Tracker` (a whole tracker from a field list) plus
App/Section/Row/Field/Input/Select/Button/Tabs/Stats/Badge/Empty and `useList`. The app
instructions lead with it and include one complete example. "Build me an app called Price Log…"
on the free model, 3 runs each:

| | Time | Output tokens | Prompt tokens | Failed attempts |
|---|---|---|---|---|
| Before the kit | 11–32 s | 2,000–5,100 | 8,000–17,000 | up to 3 |
| With the kit | 2.3–3.7 s | 260–450 | 3,400 | 0 |

Plain fields and buttons in any app now look like fields and buttons even when unstyled.

## What's next

- Count model calls per task in the eval (rate limits are per call, not per token).
- A cheaper path for code the model gets wrong: failed `create_app` attempts resend everything.
- Run the same suite on more models (smaller free ones, paid ones with a key) and publish the table.
