# Kestrel from an iPad, phone or any browser

No computer? Run Kestrel's engine (`kestrel-runner`) on a small cloud server and use it from Safari.
You get chat with your agents, realms, memory and routines that run around the clock. Everything stays on a
server you control. Keys live in that server's settings, never in the browser.

Your desktop is optional. If you add one later, point both at the same sync folder and they stay in step
(see `docs/METAL.md`).

## Railway (all from the iPad's browser)

1. **Create the service.** Go to railway.com → **New Project** → **Deploy from GitHub repo** → pick your
   `kestrel` repo. Railway reads `railway.toml` and builds `Dockerfile.runner`.
2. **Add a volume.** In the service, add a **Volume** with mount path `/data`. Your chats, memory and routines
   live there; without a volume they're lost on every redeploy.
3. **Set the variables:**
   - `KESTREL_SYNC_PASSPHRASE`: four or more random words. This encrypts the sync files; keep it.
   - `ANTHROPIC_API_KEY`, `OPENAI_API_KEY`, `GEMINI_API_KEY` or `XAI_API_KEY`: at least one.
   - `KESTREL_MODEL` (optional): which model answers, for example `claude-sonnet-5-5`. If you leave it out,
     each realm's default is used.
   - `KESTREL_PHONE_TOKEN` (optional): 64 hex characters. Leave it out and the runner makes one for you.
4. **Get a web address.** Under **Settings → Networking**, choose **Generate Domain**. This gives you an
   `https://…up.railway.app` address with HTTPS handled by Railway.
5. **Find your token.** Open **Deployments → View logs**. On first start the runner prints
   `created your sign-in token` followed by 64 characters. Copy them.
6. **Sign in.** Open your domain in Safari and paste the token. Then tap **Share → Add to Home Screen**,
   and Kestrel opens full-screen like an app.

To change the token, set `KESTREL_PHONE_TOKEN` to a new value, or delete `/data/phone-token` and redeploy.
Changing it signs out every browser.

## Any other host (Fly.io, Render, a VPS)

The image is a standard container, so these steps work anywhere:
- Build: `docker build -f Dockerfile.runner -t kestrel-runner .`
- Run: `docker run -p 7171:7171 -v kestrel:/data -e KESTREL_SYNC_PASSPHRASE=… -e ANTHROPIC_API_KEY=… kestrel-runner`
- Keep `/data` on persistent storage, and put HTTPS in front of it with the host's TLS, Tailscale or Caddy.

## What it can and can't do

- **Chat:** the agent can use the server's files, memory and MCP servers. Like routines, nothing that needs
  approval is ever done from the browser. Those steps come back as "needs you".
- **Routines** marked *Metal* run on this server 24/7. Their results show up in the Routines tab.
- **Ghost-Tabs** need Chrome or Chromium in the image. The default image is slim, and Ghost-Tab routines say
  so instead of failing silently.
- **Security:**
  - Sign-in exchanges your token for an HttpOnly, SameSite=Strict cookie; the page's JavaScript never holds
    the token.
  - Every API call also needs a custom header, which blocks cross-site requests.
  - A strict Content-Security-Policy is applied.
  - Requests are size-capped, and only one runs at a time.
