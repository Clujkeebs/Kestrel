# Kestrel OS from an iPad, phone or any browser

No computer? Run Kestrel's engine (`kestrel-runner --serve`) on a small cloud server and open it in Safari. You get
the **whole Kestrel OS**: the same desktop shell as the app, with windows, the dock, Spotlight, the AI drawer, widgets
the agents build (Live Mutation Engine), App Forge, Routines, Files, Memory and Settings. The shell is embedded in
the server binary, and every desktop IPC command is answered per account (`POST /v1/ipc/<command>`, live events
over `GET /v1/events`).

1. **Create an account.** Your email (or any username) and a password; any characters work. The first account
   is the server's **owner**.
2. **Start free.** New accounts start on Kilo Gateway's free models (`kilo-auto/free`), which need no key. Kilo
   rate-limits keyless use per IP address (about 200 requests an hour), shared by everyone on the server. Add your
   own key in Settings → Providers for other models or higher limits. The server never has a shared key.
3. **Nothing is preset.** You start with one blank realm, "Home". Name it, add more, write their rules, and let
   the agents build the widgets and apps you want.

The owner also gets the **Terminal** (a real shell on the server), the agent's shell tool and MCP servers.
Other accounts get none of those, because they run programs on the server itself. Ghost-Tabs need a browser
installed on the server. Docs are still saved in the browser (per device). `GET /lite` serves the small
chat-only page.

Each account is isolated: its own realm database, its own file area and its own keys. Keys are encrypted at rest
with the server's private key in `/data/master.key`. The agent has no shell on a shared server, and nothing that
needs approval is ever done from the browser; those steps come back as "needs you".

## Railway from GitHub (how kestrel.sh's server runs)

Connect the service to this repository. `railway.toml` builds `deploy/Dockerfile.railway` on every push:
the shell and `kestrel-runner` are built in the image, then `deploy/railway-boot.py` prepares the server
computer on the `/data` volume (Chromium, Node, the owner's terminal tools) and starts the program. Nothing
is uploaded by hand. Keep a volume at `/data` and a public domain on port 7171.

Switching an existing service over from the boot loader below, check three settings. Each one silently kept
the old setup on kestrel.sh:

- Clear the service's own start command, or set it to `python3 -u /opt/kestrel/boot.py`. A start command set on
  the service beats `railway.toml`. The old `KESTREL_BOOT` one starts the uploaded `/data/bin` program instead
  of the one built in the image.
- Set `RAILWAY_DOCKERFILE_PATH` to `deploy/Dockerfile.railway`, or remove it. The root `Dockerfile.runner`
  declares a `VOLUME`, which Railway refuses to build.
- Name the branch when connecting the repository. Without one, Railway builds `main`.

A good boot logs `kestrel boot: starting /opt/kestrel/kestrel-runner`.

## Railway, no GitHub needed

The service only needs the container built from `Dockerfile.runner`, a volume at `/data` and a public domain.
It can be uploaded straight from the code with the Railway CLI (`railway up`), so no GitHub link is required.

### No GitHub and no CLI either: the boot loader

`deploy/railway-boot.py` runs Kestrel on the public `python:3.13-slim` image, so nothing has to be built on
Railway. Service settings:

- Source image: `python:3.13-slim`. Volume at `/data`.
- Start command: `sh -c 'printf "%s" "$KESTREL_BOOT" > /tmp/kestrel-boot.py && exec python3 -u /tmp/kestrel-boot.py'`
- Variables:
  - `KESTREL_BOOT`: the script's text.
  - `KESTREL_SHA256`: the program's SHA-256.
  - `KESTREL_UPLOAD_TOKEN`: a random secret of 32+ characters, set only while installing or updating.

If `/data/bin/kestrel-runner` matches `KESTREL_SHA256`, it starts at once. Otherwise the service accepts one
upload, `PUT /upload` with header `X-Upload-Token`. It checks the hash, saves the program and starts it.
Build the program with `cargo build --release -p kestrel-runner` on Ubuntu 24.04 or newer, because the image has
glibc 2.41.

To update: set the new `KESTREL_SHA256` and a fresh token, upload, then clear the token.

Optional settings (Variables):
- `KESTREL_RESET_ACCOUNTS=<word>`: a one-time fresh start. Existing accounts move to `/data/archive/<time>/`
  (never deleted), and the word is remembered so it runs only once.
- `KESTREL_OWNER=<username>`: the account that owns the server (Terminal, Browser, MCP). Without it, the
  oldest account. Set it whenever accounts can be wiped, so the next sign-up can never become the owner.
- `KESTREL_WIPE_ON_UPDATE=<username>[,<username>]`: beta testing. Each new version (each new
  `KESTREL_SHA256`) moves these accounts to `/data/archive/update-<time>/` (kept, not deleted), so
  creating the account again runs the whole first-time setup.
- `KESTREL_SIGNUP=closed`: only the first account can be created, which makes it a private server.
- `KESTREL_MAX_ACCOUNTS`: the maximum number of accounts (default 100).
- `KESTREL_KILO_URL`: use a different OpenAI-compatible gateway instead of Kilo.

## Any other host (Fly.io, Render, a VPS)

```bash
docker build -f Dockerfile.runner -t kestrel-runner .
```

```bash
docker run -p 7171:7171 -v kestrel:/data kestrel-runner
```

Keep `/data` on persistent storage, and serve it over HTTPS (the host's TLS, Tailscale or Caddy).

## The homepage (kestrel-site)

`apps/web` is served by a second Railway service on the same python image, with
`deploy/site-boot.py` as its start script (`SITE_BOOT`) and the built site's SHA-256 pinned in
`SITE_SHA256`. Build and ship it:

```bash
pnpm web:build && tar -czf site.tar.gz -C apps/web/dist .
```

Set `SITE_SHA256` to the archive's `sha256sum`, then `PUT` it to `https://<site>/upload`. Only
that exact file is accepted; the volume keeps it across restarts. The homepage's "Start free"
buttons open the Kestrel server with `?start`, which shows "Create account" first.

## Plans and billing (optional)

A server without Stripe never limits anyone. To sell Kestrel Cloud plans, set these on the server:

| Variable | What |
|---|---|
| `STRIPE_SECRET_KEY` | A restricted key with write access to Checkout Sessions and Billing Portal Sessions. Setting it turns plan limits on. |
| `STRIPE_PRICE_PRO`, `STRIPE_PRICE_MAX` | The monthly recurring Price ids for Pro ($20) and Max ($60). |
| `STRIPE_WEBHOOK_SECRET` | The signing secret of a webhook pointed at `https://<your server>/v1/billing/webhook`, sending `checkout.session.completed` and `customer.subscription.created/updated/deleted`. |

- Free accounts get 10 routine runs a day and 1 GB for files; Pro 50 GB, Max 250 GB, no daily cap. The server's
  owner is never limited.
- Checkout and card details stay on Stripe's pages. Kestrel stores the plan, status, Stripe customer and
  subscription ids in `billing.db`; webhooks are verified (HMAC, 5-minute replay window) and de-duplicated.
- People manage or cancel from Settings → Account → "Change plan, card or cancel" (Stripe's billing portal).

## Direct Gmail and Google Calendar (owner setup)

Today Gmail, Calendar, Sheets and Drive connect through Zapier (Settings → Connections), and email triggers
use an IMAP app password. A direct Google sign-in needs Kestrel's own Google OAuth client, which only the
owner can create:

1. Google Cloud console → new project → OAuth consent screen (External), app name "Kestrel", support email.
2. Credentials → OAuth client ID → Web application, redirect URI `<KESTREL_PUBLIC_URL>/v1/oauth/callback`.
3. Scopes: `gmail.readonly`, `gmail.compose`, `calendar.events`. Gmail scopes are "restricted": past 100
   users Google requires verification plus a yearly security assessment (CASA), so plan on a few weeks.
4. Send the client ID to the build (the secret goes on the runner service as a variable, never in chat).
   The direct Google connector is built on top of that client in sprint 15; until then the catalog keeps
   saying these come through Zapier.

## Routine triggers

- **When an email arrives** (`on:email`): connect a mailbox in Routines with an app password (stored in
  the account's vault). Kestrel opens the inbox read-only every 2 minutes while such a routine exists and
  fires routines whose "from"/"subject" words match new mail. Mail from before you connected never fires.
- **When its web address is called** (`on:webhook`): each routine gets `https://<server>/v1/hooks/<token>`.
  POST (or GET) to it from Zapier, IFTTT, Stripe, GitHub or a phone shortcut; the body is handed to the run.
- What triggered a run reaches the model marked as untrusted, and the run starts tainted: anything that
  would modify, delete, send or spend is declined and reported as "needs you".

## Security

- **Passwords:** hashed with argon2id. Sign-in compares in the same time whether or not the user exists, and
  failed attempts are slowed down.
- **Sessions:** browsers get an HttpOnly, SameSite=Strict cookie (Secure over HTTPS). Every API call must also
  carry a custom header, which blocks cross-site requests. Apps send the session as a bearer token.
- **Pages:** served with a strict Content-Security-Policy and framing disabled.
- **Limits:** 16 KB headers and 64 KB bodies, and one agent turn per account at a time.
- **Restarts** sign everyone out, but accounts and data stay.

## Included Claude use (trial)

Free accounts run on Kilo's free model, which is weak at long, exact work (apps, totals).
To give accounts without a Claude key of their own a stronger model, set on the server:

| Variable | Meaning | Default |
| --- | --- | --- |
| `KESTREL_KILO_FREE_KEY` | A free kilo.ai key the server sends with its free-model requests, so accounts without a key of their own don't share one IP's free allowance. Sent for free models only, so it never pays for anything | unset: keyless free requests |
| `KESTREL_TRIAL_ANTHROPIC_KEY` | The owner's Anthropic key, lent to accounts with no Claude key | unset: no trial |
| `KESTREL_TRIAL_TOKENS` | Tokens each account may use on it per month | 1,000,000 |
| `KESTREL_TRIAL_TOTAL_TOKENS` | Tokens the whole server lends per month | 15,000,000 |

The key is never stored in an account, shown in Settings, or listed as connected. Auto uses
Sonnet and Haiku on it (never Opus). Past either limit an account is back on the free model
until the 1st and gets one notification saying so. A key of their own always wins.
The server-wide count lives in `trial-YYYY-MM.txt` next to the account folders.
