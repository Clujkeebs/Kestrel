# Kestrel — Company Blueprint v1

**Status:** working draft, written for the founder and for Kestrel's own agents to build from.
**Not legal, tax or financial advice.** Every legal item here is a checklist to take to a licensed attorney
once there is revenue. Items marked ⚖️ need a lawyer before launch; items marked 🔨 the team (or Kestrel's
agents) can do now.

Kestrel is an AI-native operating system that **you shape by asking**. It runs locally on a computer for free,
and in the cloud for 24/7 agents and access from an iPad, phone or car. Every built-in piece is replaceable.
Anything that can't be replaced plugs in, and Kestrel orchestrates it.

**Who it's for (in order):**
1. The founder, as a daily driver: eBay/TCG reselling, crypto, SaaS, personal life.
2. Creative builders who make money: resellers, indie founders, traders, creators.
3. Later, through shared setups: teachers, developers, small teams, schools.

**Why the giants won't build it:** their assistants must be safe for a billion strangers, so they're locked
down and generic. Kestrel's answer is to let *the owner* set the limits. A deterministic engine enforces them,
and every change can be undone. Power with a seatbelt the user designs.

---

## Part 1 · Open-core boundary and anti-abuse economics

### 1.1 The principle

> **Local is free forever. The cloud is a service, and services cost money.**

Self-hosters don't cost us compute: they pay for their own machine and model. So the open-source edition can
be generous with no risk to the business. Only what *we* run is metered: servers, browsers, phone numbers,
model credits, storage, verified integrations and payments.

### 1.2 What lives where

| Layer | License | Includes | Why |
|---|---|---|---|
| **Kestrel OS (desktop app + shell)** | Apache-2.0 (open) | Windows, dock, Spotlight, Files, Terminal, Docs, widget SDK, App Forge runtime, themes | Adoption, trust, community apps. |
| **kestrel-core (engine)** | Apache-2.0 (open) | Vault, gateway, risk engine, autonomy dial, rule compiler, realms, memory, routines, Ghost-Tabs, MCP, sync | Security code must be inspectable. Users only trust a deterministic safety layer they can audit. |
| **kestrel-runner (self-host server)** | Apache-2.0 (open) | Run your own Kestrel server for you and your family | Self-hosting costs us nothing. |
| **Kestrel Cloud control plane** | Proprietary (closed) | Multi-tenant orchestration, per-user micro-VM fleet, scale-to-zero, billing, quotas, abuse detection, backups | This is the business: running it well at scale is hard and costly. |
| **Context Engine Cloud** | Proprietary service | Cross-device memory compaction, shared prompt cache, summarization, routing to the cheapest model that can do the job | Cuts token bills for paid users, so it's the margin. |
| **Verified Integrations** | Proprietary service | Kestrel-owned OAuth apps verified with Google, Microsoft, eBay, Shopify, Coinbase and others, with webhooks | Verification takes months and costs money; self-hosters bring their own app credentials. |
| **Marketplace** | Proprietary service | Publishing, payments to creators, reviews, malware scanning, signing | Network effects. |
| **Kestrel Payments** | Proprietary + regulated | See Part 4 | Regulated, so it can't be "open". |
| **Name, logo, "Made with Kestrel"** | Trademark | | The code is open; the brand is ours. |

**About the current license** 🔨⚖️: the whole repo is Apache-2.0 today. Anything already published under
Apache stays Apache forever for whoever copied it, and that's fine. The boundary above is reached by *adding*
closed services in a **separate private repository**, not by re-licensing the existing code. If the closed
cloud code ever becomes public, use **FSL-1.1-Apache-2.0** (the Functional Source License: it blocks competing
commercial resale for two years, then turns into Apache-2.0).

### 1.3 Why free-riding doesn't hurt us

| Abuse | Defense |
|---|---|
| "I'll self-host and never pay." | Welcome. That costs us $0 and grows the ecosystem. We earn from their marketplace sales, payments and later upgrades. |
| Unlimited free cloud accounts used as free servers | The free cloud tier has **no always-on compute**. Agents run only while you're active, plus 10 scheduled runs a day. Anything 24/7 needs a card on file. |
| Free model abuse through our IP | No keyless shared model on cloud. Free tier = BYOK, local models through your own computer, or a small daily free allowance tied to a **verified phone number**. |
| Crypto mining, proxies, scraping farms | CPU/GPU caps per VM, egress caps, outbound port policy, process allowlist on free tier, and anomaly detection (sustained CPU, mass requests, many accounts per device or card). |
| Multi-accounting to stack free credits | One free allowance per verified phone, card fingerprint and device. Allowances are small enough that stacking isn't worth the effort. |
| Mass email/SMS/spam from agents | No outbound email or SMS on free tier. Paid tiers get sending limits plus reputation scoring. Bulk sending requires a verified domain. |
| Reselling our cloud as their own | Terms of Service ban it; the FSL protects any published cloud code; the control plane stays closed. |
| Chargeback fraud for credits | Credits are prepaid, with velocity limits on new accounts and 3-D Secure on first purchase. |

### 1.4 Plans (launch draft; tune with real cost data)

| | **Local** | **Cloud Free** | **Pro** | **Max** | **Business** |
|---|---|---|---|---|---|
| Price | $0 forever | $0 | **$20/mo** | **$60/mo** | $30/seat/mo |
| Where it runs | Your computer | Shared, while you're active | Your own scale-to-zero micro-VM | Bigger VM, always warm | Per seat + admin |
| 24/7 agents and routines | While your computer is on | 10 runs/day | Unlimited (fair use) | Unlimited + agent teams | Unlimited |
| Server browser (Ghost-Tabs) | Your Chrome | — | ✓ | ✓ multiple | ✓ |
| Terminal / dev tools | ✓ | — | ✓ in your VM | ✓ | ✓ |
| Included AI credits | BYOK / local | Small daily allowance (verified phone) | $5/mo | $25/mo | $10/seat |
| Phone number and voice line | — | — | ✓ (minutes metered) | ✓ more minutes | ✓ |
| Meeting agent | — | — | 5 hrs/mo | 30 hrs/mo | Pooled |
| Hosting for apps you build | — | 1 hobby app | 3 apps | 10 apps | Pooled |
| Storage | Your disk | 1 GB | 50 GB | 250 GB | 100 GB/seat |
| Sync and backup | Encrypted folder sync | ✓ | ✓ + 30-day history | ✓ + 1-year history | ✓ |
| Admin, SSO, audit export, guardian policies | — | — | — | — | ✓ |

**Unit economics target:** at least **70% gross margin** on Pro.
- Scale-to-zero VMs mean a typical Pro user costs only cents of compute per active hour, not a full-time server.
- Credits carry a 15–20% margin over provider cost.
- The Context Engine aims to cut each user's raw token use by 40% or more, through caching, compaction and
  routing to cheaper models. That saving is the profit.

### 1.5 Model access

1. **Bring your own key (BYOK)** for Anthropic, OpenAI, Google, xAI, Kilo or any OpenAI-compatible service.
   Free and unlimited. Keys stay encrypted, per account.
2. **Kestrel credits:** prepaid, with the margin above. One balance across every model.
3. **Local models:** Ollama or LM Studio on your own computer, or on your Kestrel "node" (Part 3).
4. **Sign in with your existing AI account:** only through *official* channels a provider offers to third-party
   apps, where its terms allow it (for example, OAuth programs designed for this). Never reuse a consumer
   subscription's session or cookies: that breaks the provider's terms and can get the user's account banned.
   ⚖️ Check each provider's current terms before shipping this.

---

## Part 2 · Base agent, rule cards and global sliders

### 2.1 The Base Agent ("Kestrel")

Every account boots with **one base agent**. It's the user's chief of staff: it builds things, spawns
specialist agents, changes the OS and enforces the rules. Its design is **zero trust in the model**:

- The language model only **proposes** actions as structured tool calls. It never executes anything itself.
- Every proposal passes through the **Policy Engine** (deterministic Rust in kestrel-core: today's risk engine,
  extended) before anything runs.
- Tools run in **isolated workers**: a separate process per tool family, with no access to the vault. Secrets
  are injected by the gateway at the network edge, never shown to the model.
- Content from the web, email or files is **tainted**. After reading tainted content, risky actions always ask
  (this is already enforced through `AgentCtx.tainted`).
- **Heartbeats:** a scheduler wakes the agent on schedules and events (new email, price alert, webhook) to
  check what's due. This extends the existing Routines feature.
- **Dream mode (offline optimization):** in quiet hours the agent reviews its logs and does four jobs:
  - compacts memory into better summaries;
  - finds repeated manual work and drafts automations, shown as proposals;
  - re-ranks which model handles which task, to cut cost;
  - prepares a morning brief.

  Dream mode can **never** take external actions. It only writes proposals for the user to approve.

**Agent teams:** the base agent creates specialists, such as a Lister, a Researcher, a Builder or a Bookkeeper.
Each specialist is a record:

```
Agent {
  name, role, model,
  realm,
  tools,
  rule cards,
  budget ($ per day/month, tokens),
  schedule
}
```

A specialist can never have more permission than the user who created it, and never more than its realm
allows. The **effective policy** is the intersection of four layers: global sliders ∩ realm ∩ team ∩ agent.

### 2.2 Global sliders

Under Settings → Autonomy, and on the menu bar:

| Slider | Stops | Meaning |
|---|---|---|
| **Autonomy** | Ask everything · Ask risky (default) · Mostly auto · Full autopilot | How much happens without asking. Even full autopilot keeps hard limits (2.5). |
| **Spending** | $0 · $5 · $25 · $100 · custom per day | Money any agent may spend without asking. |
| **Reach** | This device · My accounts · Messages as me · Public posting | What agents may touch outside the OS. |
| **Plan visibility** | Always show · Only for risky · Results only | Whether you see the plan before the work. |
| **Explain** | Quiet · Summary · Every step | How much narration you get. |

Sliders are per realm: eBay can be on Mostly auto while Crypto stays on Ask everything.

### 2.3 Rule cards: the UX flow

1. **You write a rule** in any language. For example: *"For crypto, never trade more than $200 a day, nothing on
   leverage, and only Coinbase."*
2. **The base agent asks clarifying questions** (two at most, as tappable choices):
   - "Does the $200 a day include fees?" `[Yes] [No]`
   - "Should this apply to every realm, or only Crypto?" `[All] [Crypto only]`
3. **It compiles the rule** into a deterministic policy and shows it back in plain words, with the strict
   version underneath:

   ```yaml
   rule: crypto-daily-cap
   scope: { realm: crypto }
   when: { action: trade.* }
   require:
     - venue in [coinbase]
     - leverage == 0
     - sum(amount_usd, window: 24h) + amount_usd <= 200
   else: deny
   on_deny: notify
   ```

4. **It tests the rule** by running three or more sample actions against it and showing the result:
   *"$150 buy on Coinbase → allowed. $90 more the same day → blocked. 2× leverage → blocked."*
5. **You approve.** The card becomes active, signed into the policy store, versioned and undoable.
6. **It's enforced everywhere.** Every agent, routine, Ghost-Tab, MCP tool and app on every device checks the
   same compiled rule in Rust. The model can't override a card, can't edit it and can't see how to bypass it.
   Only you can edit cards, in the UI, with confirmation.

**The compiler's guarantees:**
- Rules compile into a small fixed language (scope, conditions on typed action fields, counters over time
  windows, allow/deny/ask). It is **not** free code.
- If a rule can't be compiled exactly, the agent says so and suggests the closest strict version. It never
  guesses silently.
- Conflicts resolve to the strictest rule. The UI shows which card won and why.
- Every decision is written to the existing hash-chained audit log with the card's id.

**A standard set of actions** makes rules work across APIs, websites and apps. Every tool, Ghost-Tab step and
MCP call is labeled with a typed action: `money.pay`, `trade.order`, `message.send`, `post.publish`,
`account.signup`, `file.delete`, `shell.run` and so on, with fields like `amount_usd`, `venue`, `recipient` and
`audience`. Rules are written against those labels.

### 2.4 No-API websites (Ghost-Tabs), under the same rules

- Every recorded or agent-built web recipe declares its actions (for example, "this recipe performs
  `money.pay` with `amount_usd` read from the checkout total").
- Before a click that matches a risky action, the Ghost-Tab **pauses** and the Policy Engine decides. If the
  answer is "ask", you see a screenshot with the planned click highlighted, then tap Allow or Deny.
- Recipes running in the cloud use **your** saved logins in an isolated browser profile per realm, inside your
  VM. Kestrel staff and other tenants never see them.
- Site terms: Kestrel acts only on the user's own accounts, at human pace, with no mass scraping. Users accept
  that they're responsible for using sites under those sites' terms (Part 5).

### 2.5 Hard limits even on autopilot

These are not configurable by users, and are enforced in Rust:
- No malware creation and no attacking systems you don't own.
- No credential stuffing, no impersonation outside your own accounts.
- No illegal content, and no CSAM (it is also hash-scanned at storage).
- Catastrophic shell commands blocked (`rm -rf /`, disk wipes and similar).
- No spending above the user's own hard cap. No moving funds to new recipients without a 24-hour cool-off, or a
  confirmation through a second channel.

---

## Part 3 · Devices, handoff, anywhere voice and meetings

### 3.1 One account, every device

```
                 ┌──────────────────────────────────────────────┐
                 │  Kestrel account (identity + encrypted state) │
                 └──────────────┬───────────────────────────────┘
        ┌───────────────┬───────┴───────┬────────────────┬──────────────┐
   Desktop app      Kestrel Cloud     iPad / iPhone      Android        Car / voice
  (Tauri, local)   (your micro-VM)   (installed web app)  (launcher)    (phone line,
   runs agents       runs agents 24/7   thin client       + Car Mode)    Siri, Auto)
   = a "node"
```

- **State:** realms, memory, rule cards, widgets, apps, recipes, routines and settings. It's already one SQLite
  schema (`kestrel_realms.db`) plus files, and it moves between devices with the existing encrypted sync.
- **Handoff, iPad → computer, with zero retraining:**
  1. Install the desktop app and sign in with your Kestrel account.
  2. It pulls your encrypted state from the cloud (age-encrypted; the cloud can't read the content of an
     end-to-end-encrypted realm).
  3. Same memory, same rules, same apps. Nothing is re-learned, because Kestrel's knowledge is data (memory
     rows and embeddings), not a fine-tuned model.
  4. If you switch embedding models, memories are re-indexed in the background, and plain keyword search works
     during re-indexing.
- **Your computer as a node.** When the desktop app is running, cloud agents can borrow it under its own rule
  card ("Can use my computer: files ✓, local models ✓, shell: ask"). Free local compute and local models get
  used first. That's why local is free and the cloud is convenience.
- **Conflicts:** last-writer-wins per record with tombstones (already built). Agent runs are claimed by one
  device at a time, so nothing runs twice.

### 3.2 iPad and iPhone (no App Store needed first)

- **Now:** Kestrel installs to the home screen as a web app. That gives it:
  - full screen;
  - web push notifications (supported for installed web apps on iOS 16.4+);
  - the microphone for voice;
  - share-sheet targets for links.
- **Next:** a thin native iOS app, for these features:
  - App Intents / Siri: "Hey Siri, ask Kestrel…" and Shortcuts actions;
  - widgets on the home and lock screen;
  - Live Activities showing an agent's progress;
  - background audio for voice sessions;
  - a share extension.

  The App Store needs an Apple Developer account ($99/yr) and review. The app only shows content from your own
  Kestrel; App Store rules on code that changes after review must be respected (⚖️ check Apple's guideline 4.7
  and the guidelines on downloaded code).

### 3.3 The car and anywhere voice

Apple only lets apps into CarPlay in specific categories, and a general "AI computer" isn't one of them. So:

1. **A phone line (works in every car today):** every Pro user gets a Kestrel phone number (a voice and SMS
   provider such as Twilio).
   - In the car, say "Call Kestrel" through the car's normal Bluetooth calling.
   - Real-time speech-to-text → base agent → text-to-speech, on the same voice line.
   - Rules still apply. Risky actions get a spoken confirmation code, or a tap on the phone later.
   - It works in any car, on any phone, anywhere on the planet.
2. **Messaging channels:** SMS/iMessage (through the phone number), Telegram, WhatsApp Business, Discord.
   Text your agent; it texts back when the work is done.
3. **Siri / Shortcuts** (native iOS app): "Hey Siri, tell Kestrel to relist my unsold cards."
4. **Android Auto:** messaging-style notifications plus voice replies through the Android app. Car Mode already
   exists in the launcher.
5. **A wake phrase in the native apps:** a push-to-talk button on the lock screen and a Live Activity.

### 3.4 Meeting agent

- **Joining:** the agent joins as a visible participant called "Kestrel (notetaker for <you>)". Three ways in:
  - the official meeting-bot SDKs (Zoom Meeting SDK, Microsoft Teams bots through Graph, Google Meet's media
    APIs where available);
  - a server browser joining the web client as a fallback;
  - a meeting-bot vendor (for example Recall.ai) to move fast at first.
- **Pipeline:** audio → streaming speech-to-text with speaker labels → a rolling summary → action items mapped
  to typed actions (`calendar.create`, `task.create`, `message.send`) → the Policy Engine.
- **Real-time help:** a private side panel on your device with suggested answers, facts pulled from your memory,
  and "do it now" buttons. The agent only speaks in the meeting if you enable it per meeting.
- **Consent** ⚖️: the agent always announces itself and posts a chat message saying it's recording. Some US
  states and many countries require **all-party consent** to record. It leaves if asked. Recordings are deleted
  after N days, and the user sets N.

---

## Part 4 · Kestrel Payments and replacing SaaS, step by step

**Rule of thumb:** never touch money directly until the volume pays for the licenses. Each step is legal on its
own and earns money on its own.

| Phase | What | Legal path | Kestrel earns |
|---|---|---|---|
| **0 · Plug in** (now) | Agents work on top of eBay, Shopify, Stripe, Coinbase and others through official APIs, MCP or Ghost-Tabs | The user's own accounts; no custody | Subscriptions |
| **1 · Platform on Stripe Connect** | Users build their own store or checkout in Kestrel; payments run through Stripe Connect, with Stripe handling KYC and payouts | Kestrel is a *platform*. Stripe is the payment facilitator and holds the money. | A platform fee of 0.5–1% on top |
| **2 · Native commerce suite** | Kestrel Store, Kestrel Invoices, Kestrel Inventory and cross-listing, Kestrel Ship (label APIs), Kestrel Books (bookkeeping) | Still on Connect and partner APIs | Plan upgrades + fees |
| **3 · Embedded finance** | Instant payouts, a balance display, cards — through partners (Stripe Treasury/Issuing or banking-as-a-service providers) | The partner bank and processor hold the licenses. Kestrel follows its program rules. | Interchange share |
| **4 · Registered payment facilitator** | Your own merchant onboarding and pricing, at a lower fee than Stripe | A sponsor bank, Visa/Mastercard registration, PCI DSS Level 1, an underwriting and risk team, AML and sanctions screening | Most of the payment margin |
| **5 · Money services, if ever** | Holding funds, transfers between users | FinCEN MSB registration, state money transmitter licenses (or a licensed partner), bonds, audits | Float, transfers |

**Crypto:** at every phase, Kestrel never holds users' crypto keys or funds. Agents trade through the user's own
exchange account with API keys whose withdrawal permission is turned off. That keeps Kestrel out of
custody and money-transmission rules. Stablecoin acceptance, if added, goes through a licensed provider.

**Replacing SaaS, in the order users pay for it:**
1. Cross-listing and inventory for resellers (the wedge).
2. Storefront and checkout.
3. Invoicing and bookkeeping.
4. CRM and email marketing.
5. Help desk.
6. Scheduling.
7. Analytics dashboards.
8. Team chat and docs.

Each starts as a **template seed** that Kestrel builds and customizes for you. Each becomes "native" once
Kestrel runs the hard parts: deliverability, tax, compliance and webhooks.

**The marketplace's advantage:** creators publish setups where they've *done the hard integration or compliance
work*, like "eBay plus TCGplayer sync, tested", or "Sales tax for 50 states via Stripe Tax". They earn 85–90%
of each sale.

---

## Part 5 · Legal, trademark, licensing and rogue users

### 5.1 Day-one checklist

**Company**
- ⚖️ Form an entity. A Delaware C-corp if you plan to raise venture money; an LLC if you'll bootstrap (it can
  convert later).
- ⚖️ Sign a founder IP assignment, moving the Kestrel code and brand into the company.
- 🔨 Open a business bank account and a Stripe account in the company's name.
- 🔨 Get a business email on your own domain.

**Trademark**
- 🔨 Search "Kestrel" for conflicts: there may be existing software or tech marks, so check USPTO's search
  tool before investing in the name. Consider "Kestrel OS" as the mark.
- ⚖️ File a US trademark application:
  - Class 9: downloadable software;
  - Class 42: SaaS and platform services;
  - later Class 36: payment services.
- ⚖️ Set "intent-to-use" filing dates early.

**Code and open source**
- 🔨 Keep Apache-2.0 for the open parts. Add a `TRADEMARKS.md` saying forks must rename.
- 🔨 Contributors sign off with the DCO (`Signed-off-by` on each commit), or a CLA if you want the right to
  re-license their contributions later. For an open-core business, prefer a CLA.
- 🔨 Keep the closed cloud services in a private repository.
- 🔨 Keep a list of third-party dependencies and their licenses, and avoid GPL inside closed code.
- 🔨 The GitHub ban is a business risk: keep a mirror (GitLab or Codeberg) and backups of every repository.

### 5.2 Policies to publish (drafts by Kestrel's agents, review by a lawyer)
- **Terms of Service**, covering:
  - the user is responsible for what their agents do under their rule cards;
  - no warranty;
  - limitation of liability;
  - indemnity;
  - binding arbitration with a class-action waiver where enforceable;
  - termination for abuse.
- **Acceptable Use Policy**, the "no" list:
  - malware;
  - attacks on systems you don't own;
  - fraud;
  - spam;
  - harassment;
  - CSAM;
  - weapons development;
  - sanctions evasion;
  - unlicensed financial services;
  - scraping that breaks a site's terms at scale.
- **Agent Authorization Terms:** your rule cards and approvals are your instructions. The audit log is the
  record of what you allowed.
- **Privacy Policy:** what we store, encryption, retention, subprocessors (model providers), and the rights
  GDPR and CCPA give users. A data processing agreement for Business customers.
- **Marketplace Creator Terms:** creator warranties, revenue share, takedown, and malware/abuse bans.
- **Copyright (DMCA) policy:** ⚖️ register a DMCA agent with the US Copyright Office; respond to notices
  quickly; terminate repeat infringers.
- **Law enforcement and abuse-report policy:** a public abuse address and response times.
- **Financial disclaimer:** Kestrel isn't a broker or adviser; crypto and trading actions are the user's.
- **Recording-consent policy** for the meeting agent.

### 5.3 The liability firewall for rogue users

Layered so no single failure exposes the company:

1. **Contract:** the ToS and AUP assign responsibility to the user, with indemnity, account termination, and
   cooperation with lawful requests.
2. **Product:**
   - the hard limits (2.5) can't be turned off;
   - dangerous-capability classifiers run on agent plans in the cloud;
   - rate limits;
   - no anonymous 24/7 compute (it needs a verified card or phone);
   - KYC through Stripe for anyone receiving money.
3. **Isolation:** each user's VM can't reach other tenants or our internal network. Outbound abuse limits.
4. **Evidence:**
   - the tamper-evident (hash-chained) audit log of what each agent did and which rule allowed it;
   - retention periods published;
   - the ability to show we acted on reports.
5. **Response:**
   - an abuse queue;
   - a takedown process;
   - automatic suspension on strong signals (a mining signature, a known-malware hash, mass sending);
   - an appeals path.
6. **Insurance** ⚖️: technology errors-and-omissions and cyber liability once there are paying users, plus
   directors-and-officers insurance if you raise money.
7. **Safe harbors:** Section 230 protects platforms from liability for much user-created content (not federal
   crime or IP claims); the DMCA covers copyright. Kestrel's agents act on users' instructions, so the
   contracts and the audit trail matter most. ⚖️ This is new legal ground for AI agents: get counsel before
   heavy marketing.

### 5.4 The "smart kid at school" test: safety without crippling control

**Truth:** a determined user with full control of their own device can bypass anything on that device. So
safety for institutions must live **where the user doesn't have control**.

- **Personal devices: the user is sovereign.** They own their rule cards and can disable anything except the
  hard limits. No hidden monitoring, ever. That's the promise.
- **Managed accounts** (schools, companies, families):
  - **Policy lives on the organization's server.** A guardian or admin signs a policy bundle; the student's
    Kestrel enforces it server-side in the org's cloud tenant. Agents only run in the org's VMs, never on the
    student's device.
  - **The device is only a screen.** Local agents are off on managed accounts, so jailbreaking the iPad gains
    nothing.
  - **Model-level guardrails:** a youth content filter on inputs and outputs (a classifier outside the model),
    age-appropriate model settings, no adult content, and no open web automation without an allowlist.
  - **Tamper evidence:** the policy bundle is signed. Changes need the admin's key. The audit log is
    hash-chained and exported to the admin.
  - **Bypass attempts are expected:**
    - prompt injection and jailbreaks fail because rules are enforced in Rust, not in the prompt;
    - using another account on a school device fails because a device-management profile pins the account;
    - an outside VPN or personal device sits outside the school's responsibility, and that's acceptable and
      honest.
  - **Compliance** ⚖️: FERPA and COPPA (under-13 accounts need verifiable parental consent; simplest is to
    allow under-13 only through a school), state student-privacy laws, and data processing agreements with
    schools.
- **Transparency for students:** they can always see what's monitored. Safety comes from limits, not spying.

---

## Part 6 · Build order (what Kestrel's agents will execute)

1. **Kestrel HQ:** the founder's command center, with every task from this blueprint, marked "needs you"
   (money, legal, accounts) or "agents can do it".
2. **Cloud foundations:**
   - a server browser (Chromium in the image) so Ghost-Tabs work in the cloud;
   - Docs stored on the server;
   - installable web app with offline shell and push;
   - one micro-VM per Pro user, with scale-to-zero.
3. **Change it by asking:**
   - a theme engine (colors, fonts, density, layout as agent-editable data);
   - a pinned side chat;
   - a ✦ "Make this better" button on every window.
4. **Policy 2.0:** the action labels, the rule-card compiler with clarifying questions, global sliders, and cost
   preview before spending.
5. **Agent teams and heartbeats,** dream mode, the morning brief.
6. **Anywhere:** a phone line and SMS, Telegram and WhatsApp channels, push notifications.
7. **Money plumbing:** credits, plans, Stripe Billing; marketplace v0 (publishing seeds).
8. **The wedge:** the Reseller OS seed (eBay plus TCGplayer listing, inventory, shipping labels, storefront on
   Stripe Connect).
9. **Meeting agent v0** through a meeting-bot vendor.
10. **Legal drafts** in `legal/`: ToS, AUP, privacy, creator terms, DMCA, TRADEMARKS.md, CLA.

Every item ships behind the existing gates: type-check, build, Rust check and lint, unit tests, end-to-end
tests. The founder can steer every step from the iPad.
