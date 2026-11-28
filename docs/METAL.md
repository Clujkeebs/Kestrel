# Kestrel Metal — routines that run while your laptop sleeps

`kestrel-runner` is a small headless program that runs the routines you assign to **Metal**
(Routines app → *Where: Metal*). Run it on any always-on Linux box: a home server, a Raspberry Pi
or a $5 VPS.

There is no Kestrel cloud. The runner reads and writes the same **end-to-end encrypted sync folder**
as your desktop (Settings → Sync). Each device writes one `age`-encrypted file there, so the folder
host only ever sees ciphertext.

## 1. Share the sync folder with the box

Use anything that syncs a folder: [Syncthing](https://syncthing.net) (recommended, peer-to-peer),
`rclone mount`, Dropbox, or a network share. The desktop and the runner must see the same files.

## 2. Install

Download `kestrel-runner_<version>_<arch>-linux` from the
[latest release](https://github.com/clujkeebs/kestrel/releases), then check it against
`SHA256SUMS` and install it:

```bash
sha256sum -c --ignore-missing SHA256SUMS
```

```bash
install -m 755 kestrel-runner_*_x86_64-linux /usr/local/bin/kestrel-runner
```

Or build it from source: `cargo build --release -p kestrel-runner`.

## 3. Configure

The passphrase must be the same one your desktop uses. Keys are read from the environment, because a
server has no keychain:

```bash
export KESTREL_SYNC_PASSPHRASE='same four words as the desktop'
export ANTHROPIC_API_KEY=sk-ant-…      # and/or OPENAI_API_KEY, GEMINI_API_KEY, XAI_API_KEY
export OLLAMA_HOST=http://localhost:11434   # optional, for local models
```

Ghost-Tab routines need Chrome or Chromium on the box. Set `KESTREL_BROWSER` to point at it if it
isn't on the standard path.

## 4. Run

```bash
kestrel-runner --sync ~/Sync/Kestrel            # loops every 60 s
kestrel-runner --sync ~/Sync/Kestrel --once     # one round, for cron
kestrel-runner status --sync ~/Sync/Kestrel     # what's scheduled and how it went
```

### As a systemd service

```ini
# /etc/systemd/system/kestrel-runner.service
[Unit]
Description=Kestrel Metal runner
After=network-online.target

[Service]
User=kestrel
EnvironmentFile=/etc/kestrel-runner.env
ExecStart=/usr/local/bin/kestrel-runner --sync /home/kestrel/Sync/Kestrel
Restart=on-failure

[Install]
WantedBy=multi-user.target
```

Put the passphrase and keys in `/etc/kestrel-runner.env` (`chmod 600`), then run
`systemctl enable --now kestrel-runner`.

## Your phone → your Metal

The Kestrel Android app can send what you type or say to the runner.

1. Create a token on the runner. Do this once; running it again revokes the old token:

   ```bash
   kestrel-runner pair --sync ~/Sync/Kestrel
   ```

2. Start the bridge. It listens on loopback unless you pick another address:

   ```bash
   kestrel-runner --sync ~/Sync/Kestrel --serve 127.0.0.1:7171
   ```

3. Reach it from the phone over your tailnet, for example `tailscale serve --bg 7171`, which gives you
   `https://<box>.<tailnet>.ts.net`. Or put it behind any TLS reverse proxy.
4. On the phone, open Settings → Kestrel Metal and paste the URL and the token. The token is encrypted on the
   device with an Android Keystore key.

The bridge is deliberately small:
- Only two endpoints: `GET /v1/status` and `POST /v1/ask {"text", "realmId"?, "provider"?, "model"?}`.
- A bearer token compared in constant time.
- 16 KB headers and 64 KB bodies.
- One phone request at a time.

Phone requests run as **unattended** turns. Anything that would need your approval is declined and comes back as
"needs you". Both sides of the conversation land in that realm's history, so your desktop sees them after the next
sync.

## What it will and won't do

- It runs only routines marked **Metal**. Your desktop runs the rest, so nothing runs twice.
  Each routine is claimed before it runs.
- It follows each realm's autonomy dial. Anything that would ask you is **not done**. It is reported
  as "needs you" in the Routines app instead. Ghost-Tab recipes that click or type only run
  unattended on Autopilot realms.
- Results go back to the sync folder right away. They appear in the Routines app and in that realm's
  chat history.
- Each run is capped at 15 minutes. `Ctrl-C` or `systemctl stop` cancels runs in flight.
