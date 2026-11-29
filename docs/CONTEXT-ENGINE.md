# The Context Engine

Kestrel's promise is that a mid-size model does better inside Kestrel than on its own: fewer
tokens, fewer wrong moves, steadier answers. This page is how that's done and how it's measured.

## What it does (`crates/kestrel-core/src/context.rs`, `agent::run`)

1. **Tool routing.** Every model call used to carry all 27 tool descriptions (~4,700 tokens).
   Now the base agent gets 8 everyday tools (tasks, memory, files) plus only the groups the
   request is about — build, look, schedule, rules, web, folders, team, accounts, shell —
   matched by plain words in the latest two messages. The model can load any other group
   itself with `more_tools`. Fewer tools is also fewer wrong choices for a weaker model.
2. **History compaction.** The last 8 messages go in word for word. Older ones are folded into
   one digest marked "already handled — don't act on it again", each trimmed, capped at
   6,000 characters. (Without that mark, trimmed history made a model redo earlier requests.)
3. **Self-reporting actions.** When every action in a step speaks for itself (add a task,
   remember, write a file, change the look, schedule, draft a rule, build an app/widget) and all
   succeeded, Kestrel writes the confirmation from what actually happened instead of calling the
   model again. One model call instead of two: half the tokens, half the wait, and the report
   can't be wrong. Questions ("…and what's on my list?") still go back to the model.
4. **A short system prompt.** The same rules in 362 tokens instead of 717, including "earlier
   requests are already handled; act only on the latest message".
5. **Reliability around the model** (earlier work, same goal): free-tier agent turns start on a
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

## Results (Nov 29 2026, Kilo free tier → nvidia/nemotron-3.5-super-vl:free)

| Build | Pass | Prompt tokens per task |
|---|---|---|
| Before (all tools, full history, long prompt) | 24/24 | 11,928 |
| Routing + compaction | 23/24 | 6,414 |
| + digest marked "already handled", short prompt | 36/36 | 5,181 |
| + self-reporting actions | 12/12 | ~3,900 (simple actions 1,700–2,300) |

The last row is one run; later runs were cut off by Kilo's keyless rate limit (about 200
requests an hour per IP address), so it will be re-measured.

## What's next

- Count model calls per task in the eval (rate limits are per call, not per token).
- A cheaper path for code the model gets wrong: failed `create_app` attempts resend everything.
- Run the same suite on more models (smaller free ones, paid ones with a key) and publish the table.
