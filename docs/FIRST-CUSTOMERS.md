# Ready for first customers

What a paying stranger needs before we invite them, and where each item stands.
Status: **done** (shipped and checked live), **Sam** (only the owner can do it), **next** (we build it).

## They can trust it

| | Item | Status |
|---|---|---|
| 1 | Data promise in writing: never deleted unless you ask, 90 days' notice if the service closes (app + homepage #data) | done |
| 2 | Download all my data (one zip) and Delete account, both in Settings → Account | done |
| 3 | Privacy and Terms pages in plain words (`/privacy.html`, `/terms.html`), linked from the footer and the sign-up screen | done (Sam: have a lawyer read them before charging money) |
| 4 | Keys, passwords and cards encrypted in the vault; agents see masked values only | done |
| 5 | Anything that spends, sends as you, deletes or can't be undone waits for an OK; Today's approval inbox | done |
| 6 | No invented facts in agent work (prices, terms, specs left as [blanks]) | done |
| 7 | Honest errors: failed steps stay failed, connectors show "needs sign-in" instead of "connected" | done |

## They get value fast

| | Item | Status |
|---|---|---|
| 8 | Sign-up → a working setup with the setup guide on the free model, no key needed | done (sign-in screen ready in under 1 s on iPad) |
| 9 | Auto model switching: the free model for chores, Haiku for writing, Opus for code, Gemini for research | done |
| 10 | On its own: real work every few hours on their goals, reported on Today | done |
| 11 | Seller path: order exports into an Orders app, Stripe read-only, Zapier for Shopify/Etsy/Gmail | done |
| 12 | A two-minute "first win" check by an outside reviewer acting as a new customer | done: 94 s from Create account to a built setup (review 6); its findings fixed |

## They can pay and get help

| | Item | Status |
|---|---|---|
| 13 | Plans (Free, Pro $20, Max $60), Stripe Checkout and the billing portal | built; **Sam**: set the Stripe variables below |
| 14 | Send feedback in Settings → About; the owner gets a push and reads it there | done |
| 15 | A support email address on the Privacy page | **Sam**: pick an address (not a personal one) and we add it |
| 16 | Usage meter, cost before a run, 80% budget warning | done |
| 17 | Forgot password: a recovery code at sign-up, "Forgot your password?" on sign-in | done |
| 18 | "Kestrel is updating" banner while the server restarts, Reload when it's back | done |
| 19 | Nightly backups of everyone's data | **Sam**: turn on volume backups (step 5) |
| 20 | Every deploy is checked live (14 steps: sign-up and recovery code, setup guide, chat, passwords, gallery, On its own, events, data download, password reset, account delete) | done |
| 21 | Works on a phone: solid panels, 40px touch targets, no iOS zoom, Stop always reachable (review 8) | done |

## Sam's steps

1. **Turn on billing.** In Railway → kestrel-runner → Variables, add:
   - `STRIPE_SECRET_KEY`: a restricted key with write access to Checkout Sessions and Billing Portal.
   - `STRIPE_PRICE_PRO` and `STRIPE_PRICE_MAX`: monthly Price ids for $20 and $60 (Stripe → Product catalog).
   - `STRIPE_WEBHOOK_SECRET`: from a webhook to `https://kestrel-runner-production.up.railway.app/v1/billing/webhook`
     sending `checkout.session.completed` and `customer.subscription.created/updated/deleted`.
   Never paste these into a chat. Until they're set, nobody is limited and nobody is charged.
2. **Legal read.** Have a lawyer read `/terms.html` and `/privacy.html`, and add the company name, legal entity, governing law and a contact address (review 6 flagged that the pages name nobody).
3. **Support address.** Choose one (e.g. support@ your domain) and say so; it goes on the Privacy page.
4. **A domain.** `kestrel.sh` currently redirects somewhere we don't control. Pick a domain and point it at
   the site service; then set `KESTREL_SITE` on the runner to it, and replace
   `https://kestrel-site-production.up.railway.app` with the domain in `apps/web` (page links, link previews,
   sitemap, install scripts) so shared links and search point at it.
5. **Turn on backups.** Railway → kestrel-runner → its volume → Backups: add a Daily and a Weekly schedule
   (daily kept 6 days, weekly 27). Until then a disk problem could lose everyone's data, and nothing may
   say Kestrel is backed up.
6. **Stop the beta wipe.** `KESTREL_WIPE_ON_UPDATE` archives the owner's account on every deploy (it was asked for
   during the beta). Remove it before inviting anyone, so the owner account persists like customers' do.
