# Kestrel — from $0 to $1M MRR

The operating plan. Prices come from `BLUEPRINT.md` §1.4. Every number here is a target, not a result;
the scoreboard at the bottom is the only place real numbers go, and only once they're measured.

## 1. The math

$1M MRR at launch prices:

| Plan | Price | Paying accounts | MRR |
|---|---|---|---|
| Pro | $20/mo | 30,000 | $600,000 |
| Max | $60/mo | 4,000 | $240,000 |
| Business | $30/seat | 4,000 seats (~400 teams) | $120,000 |
| Credits top-ups (avg $8 on 5,000 accounts) | — | — | $40,000 |
| **Total** | | **~38,000 paying + 4,000 seats** | **$1,000,000** |

Blended ARPU ≈ $24. With 4% of active free users converting and 4%/month paid churn:

- **Paying base needed:** ~42,000 accounts (counting seats).
- **Free actives needed:** ~1,050,000 at 4% conversion. Local installs count; they cost us $0.
- **Gross paid adds needed at steady state:** ~1,700/month just to replace churn at 42k.
- **Gross margin target:** ≥ 70% on Pro. Scale-to-zero machines, BYOK and Kilo's free models keep inference
  cost near $0 for anyone who doesn't buy credits.

## 2. Milestones (each one gates the next)

| Stage | MRR | Paying | What has to be true |
|---|---|---|---|
| 0 · Founder | $0 | 0 | Founder runs their own life and business on Kestrel daily. Onboarding sets up a working system in under 10 minutes. |
| 1 · First 50 | $1k | 50 | 50 people who'd be upset if it vanished. Recruited one by one from reseller, teacher and builder communities. Stripe billing live. |
| 2 · Ramen | $10k | 500 | Day-7 retention ≥ 40% for people who finish onboarding. Two niche `.seed` setups sell themselves (reseller, teacher). |
| 3 · Launch | $50k | 2,500 | Public launch: open-source repo, Product Hunt, Hacker News, a 90-second demo video. Referral program on. |
| 4 · Marketplace | $250k | 11,000 | Creators earn from `.seed` sales (we keep 20%). 25+ niche setups. Phone/voice line and meeting agent in Pro. |
| 5 · Scale | $1M | 42,000 | Business plan with admin + SSO. Android launcher and iPad app in stores. Kestrel Payments in beta. |

Target pace: stage 1 in month 1, stage 2 by month 3, stage 3 by month 6, stage 4 by month 12, stage 5 by month 18–24.

## 3. Where users come from

1. **Show, don't tell.** Short screen recordings of one real job done end to end: "I told my computer to
   relist my 40 eBay items at 10% off" — 30 seconds, no voiceover needed. One a day on TikTok, Shorts, X and Reels.
2. **Niche setups (`.seed`).** Each niche gets a ready setup and a landing page: resellers, teachers, streamers,
   real-estate agents, students, solo agencies. The setup is the ad: install it and the system is configured for that job.
3. **Creators.** People who build great setups sell them in the marketplace and keep 80%. They market Kestrel
   because it pays them.
4. **Open source.** The local OS is free and open. Developers find it on GitHub, self-host, and pull their teams
   onto Business.
5. **Referrals.** Both people get a month of Pro when an invite becomes a paying account.
6. **Replace a bill.** Each "replace SaaS" page shows the subscription Kestrel replaces (scheduling, CRM, inventory,
   link-in-bio) and the yearly saving.

## 4. Why they stay (and pay)

- **Activation** = finished onboarding + one automation ran without them within 24 hours. Everything in the first
  session pushes toward that moment.
- **Lock-in by value, not by trap.** Their routines, logins, memory and apps live in Kestrel, and `.seed` export
  is always one click. Freedom to leave is part of the pitch.
- **The paywall is convenience:** 24/7 cloud runs, the server browser, phone line, meeting agent, more storage,
  credits. Never the core OS.

## 5. Weekly operating loop

| Day | What happens |
|---|---|
| Mon | Scoreboard review: sign-ups, activation, D7, conversion, MRR, churn reasons. Pick the one metric to move. |
| Tue–Thu | Ship. Every change passes the gates; every week ships something a user can see. |
| Fri | Talk to 5 users (or read 20 support threads). Publish one demo video and one niche setup. |
| Daily | One short video. Answer every message within 12 hours. |

## 6. What the owner must provide (no one else can)

These need the owner's identity or money. Everything else, Kestrel's agents build.

1. A **Stripe account** (or Stripe Atlas for the company) so Pro/Max can take payment.
2. The **domain** `kestrel.sh` pointed at the hosting (or a replacement name if not owned).
3. **Apple Developer** ($99/yr) and **Google Play** ($25 once) accounts for the store apps.
4. A **company entity** and a lawyer's review of `legal/` before charging money.

## 7. Scoreboard (real numbers only)

| Date | Sign-ups | Activated | Paying | MRR | Notes |
|---|---|---|---|---|---|
| 2026-11-28 | 1 | — | 0 | $0 | Founder account on the live server. |

## 8. The first 20 customers (outreach kit)

**Who.** People with a small business and no assistant, who already lose hours to admin and use an iPad or phone:

| Who | The pain Kestrel takes | What to show them first |
|---|---|---|
| Freelancers who invoice (designers, bookkeepers, tutors) | Chasing late payments, forgetting follow-ups | The late-payment loop: Invoices app + Monday reminder drafts + "Email it" |
| Solo sellers (Etsy, Shopify, markets) | Listings, stock, wholesale outreach | Order export → Orders app → "what sold best last month?" |
| Small service businesses (groomers, cleaners, trades) | No-shows, booking texts, follow-ups | An Appointments app + a routine that drafts the day-before reminder |

**Where.** Places they already ask for help, one at a time, as a person, never spam:
- The owner's own network: 10 people you know who run something small. Ask them to try it for a week.
- Local business groups (Facebook groups, Nextdoor business pages, a chamber of commerce mailing list).
- Communities for each trade (r/freelance, r/EtsySellers, r/smallbusiness): answer real questions, mention Kestrel only where it fits.
- Anyone who signs up: Settings → Account → Invite someone (a share link).

**Three messages to copy.** Short, true, no hype. Replace the brackets.

1. To someone you know:
   > Hey [name], I'm building Kestrel, an assistant that lives in your browser and does the admin you put off: it drafts the invoice reminders, keeps the to-do list, and works on your goals while you're busy. It's free to try on your phone or iPad: [link]. Would you use it for a week and tell me what's annoying?
2. In a trade community (only when someone asks about admin or tools):
   > I had the same problem with [chasing payments / no-shows]. I'm building a tool for it, Kestrel: you tell it about your business once, and it keeps a list, drafts the messages and never sends anything without you. Free to try: [link]. Happy to hear what it gets wrong.
3. Follow-up after a week:
   > Thanks for trying Kestrel. One question: what's the one thing it did that saved you time, and the one thing that got in the way? Settings → About → Send feedback reaches me directly too.

**Rules.** Say it's early. Never promise what isn't built. Answer every piece of feedback within a day (it arrives on the owner's phone). Ask each of the first 20 for one specific thing they'd pay for.
