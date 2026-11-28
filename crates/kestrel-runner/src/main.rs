//! kestrel-runner — "Sync to Metal".
//!
//! Runs the routines you assign to **Metal** on any always-on machine (a home
//! server, a $5 VPS, a Raspberry Pi), 24/7, while your laptop sleeps. It shares
//! nothing with Kestrel's servers — there are none: it reads and writes the same
//! end-to-end encrypted sync folder as your desktop (Syncthing, rclone, a
//! mounted Dropbox…). Keys come from environment variables on this machine.
//!
//!   kestrel-runner --sync ~/Sync/Kestrel            # loop forever
//!   kestrel-runner --sync ~/Sync/Kestrel --once     # one round (cron / systemd timer)
//!   kestrel-runner status --sync ~/Sync/Kestrel
//!
//! Environment: KESTREL_SYNC_PASSPHRASE (or --passphrase-file), and any of
//! ANTHROPIC_API_KEY, OPENAI_API_KEY, GEMINI_API_KEY, XAI_API_KEY, OLLAMA_HOST.

mod bridge;

use kestrel_core::files::Files;
use kestrel_core::gateway::Gateway;
use kestrel_core::ghost::GhostManager;
use kestrel_core::realms::RealmStore;
use kestrel_core::routines::{describe_schedule, RoutineHost};
use kestrel_core::vault::{SecretStore, Vault, VaultError};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

/// Read-only secrets from this machine's environment (no keychain on a server).
struct EnvStore;

impl EnvStore {
    fn var(account: &str) -> Option<String> {
        let names: &[&str] = match account {
            "anthropic.api_key" => &["KESTREL_ANTHROPIC_API_KEY", "ANTHROPIC_API_KEY"],
            "openai.api_key" => &["KESTREL_OPENAI_API_KEY", "OPENAI_API_KEY"],
            "google.api_key" => &["KESTREL_GOOGLE_API_KEY", "GEMINI_API_KEY", "GOOGLE_API_KEY"],
            "xai.api_key" => &["KESTREL_XAI_API_KEY", "XAI_API_KEY"],
            "ollama.endpoint" => &["KESTREL_OLLAMA_ENDPOINT", "OLLAMA_HOST"],
            _ => &[],
        };
        names
            .iter()
            .find_map(|n| std::env::var(n).ok())
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    }
}

impl SecretStore for EnvStore {
    fn get(&self, account: &str) -> Result<Option<String>, VaultError> {
        Ok(Self::var(account).map(|v| {
            if account == "ollama.endpoint" && !v.starts_with("http") {
                format!("http://{v}")
            } else {
                v
            }
        }))
    }
    fn set(&self, _: &str, _: &str) -> Result<(), VaultError> {
        Err(VaultError::Invalid(
            "kestrel-runner reads keys from environment variables.".into(),
        ))
    }
    fn delete(&self, _: &str) -> Result<(), VaultError> {
        Ok(())
    }
}

struct Args {
    status: bool,
    pair: bool,
    /// Phone bridge listen address (off unless given).
    serve: Option<std::net::SocketAddr>,
    once: bool,
    sync: PathBuf,
    data: PathBuf,
    passphrase: zeroize::Zeroizing<String>,
    interval: u64,
}

fn usage() -> ! {
    eprintln!(
        "kestrel-runner — run your Metal routines 24/7 from an encrypted sync folder

usage: kestrel-runner [status|pair] --sync <folder> [--once] [--serve <addr:port>] [--data <dir>] [--interval <seconds>] [--passphrase-file <file>]

  --sync <folder>          the same folder your desktop syncs to (Settings → Sync)
  --once                   do one sync + run round and exit (for cron / systemd timers)
  --data <dir>             runner database (default: ~/.local/share/kestrel-runner)
  --interval <seconds>     loop period, default 60
  --passphrase-file <f>    read the sync passphrase from a file (else KESTREL_SYNC_PASSPHRASE)
  --serve <addr:port>      phone bridge (e.g. 127.0.0.1:7171); pair a phone with `kestrel-runner pair`

keys: ANTHROPIC_API_KEY, OPENAI_API_KEY, GEMINI_API_KEY, XAI_API_KEY, OLLAMA_HOST"
    );
    std::process::exit(2)
}

fn parse() -> Args {
    let mut it = std::env::args().skip(1).peekable();
    let (mut status, mut pair) = (false, false);
    match it.peek().map(String::as_str) {
        Some("status") => {
            status = true;
            it.next();
        }
        Some("pair") => {
            pair = true;
            it.next();
        }
        _ => {}
    }
    let mut serve = None;
    let (mut sync, mut data, mut pass_file, mut once, mut interval) = (None, None, None, false, 60);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--sync" => sync = it.next().map(PathBuf::from),
            "--data" => data = it.next().map(PathBuf::from),
            "--passphrase-file" => pass_file = it.next().map(PathBuf::from),
            "--once" => once = true,
            "--serve" => {
                serve = it.next().and_then(|v| v.parse().ok());
                if serve.is_none() {
                    eprintln!("--serve needs an address like 127.0.0.1:7171");
                    std::process::exit(2);
                }
            }
            "--interval" => interval = it.next().and_then(|v| v.parse().ok()).unwrap_or(60).max(15),
            "-h" | "--help" => usage(),
            other => {
                eprintln!("unknown argument: {other}");
                usage()
            }
        }
    }
    let Some(sync) = sync else { usage() };
    let passphrase = match pass_file {
        Some(f) => std::fs::read_to_string(&f).unwrap_or_else(|e| {
            eprintln!("can't read {}: {e}", f.display());
            std::process::exit(2)
        }),
        None => std::env::var("KESTREL_SYNC_PASSPHRASE").unwrap_or_default(),
    };
    let passphrase = zeroize::Zeroizing::new(passphrase.trim().to_string());
    if passphrase.chars().count() < 12 {
        eprintln!("Set KESTREL_SYNC_PASSPHRASE (or --passphrase-file) to the same sync passphrase as your desktop.");
        std::process::exit(2);
    }
    let data = data.unwrap_or_else(|| {
        dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("kestrel-runner")
    });
    Args {
        status,
        pair,
        serve,
        once,
        sync,
        data,
        passphrase,
        interval,
    }
}

/// Write a secret file readable only by this user.
fn write_private(path: &std::path::Path, contents: &str) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        f.write_all(contents.as_bytes())
    }
    #[cfg(not(unix))]
    {
        std::fs::write(path, contents)
    }
}

fn log(msg: impl AsRef<str>) {
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    println!("[{t}] {}", msg.as_ref());
}

#[tokio::main]
async fn main() {
    let args = parse();
    let store = match RealmStore::open(&args.data.join("kestrel_realms.db")) {
        Ok(s) => Arc::new(s),
        Err(e) => {
            eprintln!(
                "can't open the runner database in {}: {e}",
                args.data.display()
            );
            std::process::exit(1)
        }
    };
    let sync_round = |store: Arc<RealmStore>, folder: PathBuf, pass: zeroize::Zeroizing<String>| async move {
        tokio::task::spawn_blocking(move || store.sync_folder_now(&folder, &pass))
            .await
            .map_err(|e| e.to_string())
            .and_then(|r| r.map_err(|e| e.to_string()))
    };

    let token_path = args.data.join("phone-token");
    if args.pair {
        let t = bridge::new_token();
        if let Some(dir) = token_path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = write_private(&token_path, &t) {
            eprintln!("can't write {}: {e}", token_path.display());
            std::process::exit(1);
        }
        println!("Phone bridge token (shown once — any older token stops working):\n\n  {t}\n");
        println!("In the Kestrel Android app: Settings → Kestrel Metal → paste your runner's URL and this token.");
        println!("Start the bridge with --serve 127.0.0.1:7171 and reach it via Tailscale (`tailscale serve`) or a TLS proxy.");
        return;
    }

    if args.status {
        match sync_round(store.clone(), args.sync.clone(), args.passphrase.clone()).await {
            Ok(o) => log(format!(
                "synced with {} device(s); {} problem(s)",
                o.peers.len(),
                o.problems.len()
            )),
            Err(e) => log(format!("sync failed: {e}")),
        }
        for r in store
            .routines(None)
            .unwrap_or_default()
            .into_iter()
            .filter(|r| r.runner == "metal")
        {
            println!(
                "  {:<28} {:<16} {:<9} {}",
                r.name,
                describe_schedule(&r.schedule),
                if r.enabled {
                    r.last_status.as_str()
                } else {
                    "paused"
                },
                r.last_output
                    .lines()
                    .next()
                    .unwrap_or("")
                    .chars()
                    .take(60)
                    .collect::<String>()
            );
        }
        return;
    }

    let cancel = CancellationToken::new();
    let browser = GhostManager::browser_path();
    let host = RoutineHost {
        store: store.clone(),
        vault: Arc::new(Vault::new(Box::new(EnvStore))),
        gateway: Arc::new(Gateway::new()),
        ghost: browser.as_ref().map(|_| {
            Arc::new(GhostManager::new(
                args.data.join("ghost-profiles"),
                Arc::new(|_| {}),
            ))
        }),
        files: Files::home().ok().map(Arc::new),
        cancel: cancel.clone(),
        mcp: None,
    };
    log(format!(
        "kestrel-runner {} · device {} · sync {} · browser: {}",
        env!("CARGO_PKG_VERSION"),
        store.device_id().unwrap_or_default(),
        args.sync.display(),
        browser
            .as_deref()
            .unwrap_or("none (Ghost-Tab routines will report it)")
    ));
    if let Some(addr) = args.serve {
        // Token: KESTREL_PHONE_TOKEN (set it in your host's dashboard), else the paired file,
        // else create one now and print it once — so a server can be set up from a tablet.
        let from_env = std::env::var("KESTREL_PHONE_TOKEN")
            .ok()
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty());
        let token = match (from_env, std::fs::read_to_string(&token_path)) {
            (Some(t), _) if t.len() == 64 && t.chars().all(|c| c.is_ascii_hexdigit()) => {
                zeroize::Zeroizing::new(t.to_ascii_lowercase())
            }
            (Some(_), _) => {
                eprintln!("KESTREL_PHONE_TOKEN must be 64 hex characters (or unset it and let the runner create one).");
                std::process::exit(2);
            }
            (None, Ok(t)) if t.trim().len() >= 32 => zeroize::Zeroizing::new(t.trim().to_string()),
            (None, _) => {
                let t = bridge::new_token();
                if let Some(dir) = token_path.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                if let Err(e) = write_private(&token_path, &t) {
                    eprintln!("can't write {}: {e}", token_path.display());
                    std::process::exit(1);
                }
                log(format!(
                    "first start: created your sign-in token (shown once, also saved in {}):",
                    token_path.display()
                ));
                log(format!("  {t}"));
                zeroize::Zeroizing::new(t)
            }
        };
        match tokio::net::TcpListener::bind(addr).await {
            Ok(l) => {
                if !addr.ip().is_loopback() {
                    log(format!("web + phone bridge on {addr} (reachable from the network — serve it over HTTPS: your host\'s domain, Tailscale or a TLS proxy)"));
                } else {
                    log(format!("phone bridge on {addr}"));
                }
                let b = std::sync::Arc::new(bridge::Bridge {
                    host: host.clone(),
                    token,
                    busy: tokio::sync::Semaphore::new(1),
                    sessions: Default::default(),
                });
                tokio::spawn(b.serve(l));
            }
            Err(e) => {
                eprintln!("can't listen on {addr}: {e}");
                std::process::exit(1);
            }
        }
    }
    {
        let c = cancel.clone();
        tokio::spawn(async move {
            let _ = tokio::signal::ctrl_c().await;
            log("stopping…");
            c.cancel();
        });
    }
    loop {
        match sync_round(store.clone(), args.sync.clone(), args.passphrase.clone()).await {
            Ok(o) => {
                if o.merged.changed() {
                    log(format!("pulled changes from {} device(s)", o.peers.len()));
                }
                for p in o.problems {
                    log(format!("sync: {p}"));
                }
            }
            Err(e) => log(format!("sync failed: {e}")),
        }
        let runs = host.tick("metal").await;
        for r in &runs {
            log(format!(
                "routine \"{}\": {} — {}",
                r.name,
                r.status,
                r.output
                    .lines()
                    .next()
                    .unwrap_or("")
                    .chars()
                    .take(120)
                    .collect::<String>()
            ));
        }
        if !runs.is_empty() {
            // Push results right away so your desktop sees them.
            if let Err(e) =
                sync_round(store.clone(), args.sync.clone(), args.passphrase.clone()).await
            {
                log(format!("sync failed: {e}"));
            }
        }
        if args.once || cancel.is_cancelled() {
            break;
        }
        tokio::select! {
            _ = cancel.cancelled() => break,
            _ = tokio::time::sleep(Duration::from_secs(args.interval)) => {}
        }
    }
    if let Some(g) = &host.ghost {
        g.stop_all().await;
    }
}
