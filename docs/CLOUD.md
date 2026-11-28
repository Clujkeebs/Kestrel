# Kestrel from an iPad, phone or any browser

No computer? Run Kestrel's engine (`kestrel-runner --serve`) on a small cloud server and open it in Safari.
Anyone you share the link with can use it too:

1. **Create an account.** A username and a password. The first account on a server can always be created.
2. **Add your own model.** Every person uses their own AI account, and the server never has a shared key.
   Start free with **Kilo Gateway**: make a free account at kilo.ai, copy the API key and paste it in.
   Free models are listed first. Claude, GPT, Gemini and Grok keys work the same way.
3. **Chat.** Your agents run on the server, with your own realms, memory and routines that run 24/7.

Each account is isolated: its own realm database, its own file area and its own keys. Keys are encrypted at rest
with the server's private key in `/data/master.key`. The agent has no shell on a shared server, and nothing that
needs approval is ever done from the browser; those steps come back as "needs you".

## Railway, no GitHub needed

The service only needs the container built from `Dockerfile.runner`, a volume at `/data` and a public domain.
It can be uploaded straight from the code with the Railway CLI (`railway up`), so no GitHub link is required.

Optional settings (Variables):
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

## Security

- **Passwords:** hashed with argon2id. Sign-in compares in the same time whether or not the user exists, and
  failed attempts are slowed down.
- **Sessions:** browsers get an HttpOnly, SameSite=Strict cookie (Secure over HTTPS). Every API call must also
  carry a custom header, which blocks cross-site requests. Apps send the session as a bearer token.
- **Pages:** served with a strict Content-Security-Policy and framing disabled.
- **Limits:** 16 KB headers and 64 KB bodies, and one agent turn per account at a time.
- **Restarts** sign everyone out, but accounts and data stay.
