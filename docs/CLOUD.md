# Kestrel from an iPad, phone or any browser

No computer? Run Kestrel's engine (`kestrel-runner --serve`) on a small cloud server and open it in Safari.
Anyone you share the link with can use it too:

1. **Create an account.** A username and a password. The first account on a server can always be created.
2. **Chat right away, free.** New accounts start on Kilo Gateway's free models (`kilo-auto/free`), which need no
   key. Kilo rate-limits keyless use per IP address (about 200 requests an hour), and that limit is shared by
   everyone on the server. For more, each person adds their own key in **Model**: a Kilo key, or Claude, GPT,
   Gemini or Grok. The server never has a shared key.
3. **Keep going.** Your agents run on the server, with your own realms, memory and routines that run 24/7.

Each account is isolated: its own realm database, its own file area and its own keys. Keys are encrypted at rest
with the server's private key in `/data/master.key`. The agent has no shell on a shared server, and nothing that
needs approval is ever done from the browser; those steps come back as "needs you".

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
