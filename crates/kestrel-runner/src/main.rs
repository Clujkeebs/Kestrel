//! kestrel-runner — Kestrel on a server.
//!
//! Two jobs, use either or both:
//!
//! - **Web/phone server** (`--serve`): people open the URL, create an account
//!   (username + password), add their own model key — Kilo's free models, Claude,
//!   GPT, Gemini, Grok — and chat with their agents. Each account is isolated.
//!   Their routines run here 24/7.
//! - **Metal for your desktop** (`--sync <folder>`): runs the routines your
//!   desktop assigns to Metal, through the end-to-end encrypted sync folder.
//!   Keys for this mode come from environment variables.
//!
//!   kestrel-runner --serve 0.0.0.0:7171 --data /data
//!   kestrel-runner --sync ~/Sync/Kestrel              # desktop Metal, loop forever
//!   kestrel-runner --sync ~/Sync/Kestrel --once       # one round (cron / systemd timer)
//!   kestrel-runner status --sync ~/Sync/Kestrel

mod accounts;
mod billing;
mod bridge;
mod gallery;
mod passkey;
mod push;
mod telegram;
mod trial;
mod webos;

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

/// Read-only secrets from this machine's environment (desktop-sync Metal mode only).
struct EnvStore;

impl EnvStore {
    fn var(account: &str) -> Option<String> {
        let names: &[&str] = match account {
            "anthropic.api_key" => &["KESTREL_ANTHROPIC_API_KEY", "ANTHROPIC_API_KEY"],
            "openai.api_key" => &["KESTREL_OPENAI_API_KEY", "OPENAI_API_KEY"],
            "google.api_key" => &["KESTREL_GOOGLE_API_KEY", "GEMINI_API_KEY", "GOOGLE_API_KEY"],
            "xai.api_key" => &["KESTREL_XAI_API_KEY", "XAI_API_KEY"],
            "kilo.api_key" => &["KESTREL_KILO_API_KEY", "KILO_API_KEY"],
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
            "kestrel-runner reads Metal keys from environment variables.".into(),
        ))
    }
    fn delete(&self, _: &str) -> Result<(), VaultError> {
        Ok(())
    }
}

struct Args {
    status: bool,
    once: bool,
    sync: Option<PathBuf>,
    serve: Option<std::net::SocketAddr>,
    data: PathBuf,
    passphrase: zeroize::Zeroizing<String>,
    interval: u64,
}

fn usage() -> ! {
    eprintln!(
        "kestrel-runner — Kestrel on a server

usage: kestrel-runner [status] [--serve <addr:port>] [--sync <folder>] [--once] [--data <dir>] [--interval <seconds>] [--passphrase-file <file>]

  --serve <addr:port>      web + phone server with accounts (e.g. 0.0.0.0:7171); each user adds their own model key
  --sync <folder>          desktop Metal mode: the folder your desktop syncs to (needs KESTREL_SYNC_PASSPHRASE)
  --once                   one sync + run round and exit (desktop Metal mode)
  --data <dir>             where accounts and databases live (default: ~/.local/share/kestrel-runner)
  --interval <seconds>     loop period, default 60
  --passphrase-file <f>    sync passphrase from a file (else KESTREL_SYNC_PASSPHRASE)"
    );
    std::process::exit(2)
}

fn parse() -> Args {
    let mut it = std::env::args().skip(1).peekable();
    let mut status = false;
    if it.peek().map(String::as_str) == Some("status") {
        status = true;
        it.next();
    }
    let (mut sync, mut data, mut pass_file, mut once, mut interval, mut serve) =
        (None, None, None, false, 60, None);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--sync" => sync = it.next().map(PathBuf::from),
            "--data" => data = it.next().map(PathBuf::from),
            "--passphrase-file" => pass_file = it.next().map(PathBuf::from),
            "--once" => once = true,
            "--interval" => interval = it.next().and_then(|v| v.parse().ok()).unwrap_or(60).max(15),
            "--serve" => {
                serve = it.next().and_then(|v| v.parse().ok());
                if serve.is_none() {
                    eprintln!("--serve needs an address like 0.0.0.0:7171");
                    std::process::exit(2);
                }
            }
            "-h" | "--help" => usage(),
            other => {
                eprintln!("unknown argument: {other}");
                usage()
            }
        }
    }
    if sync.is_none() && serve.is_none() {
        usage()
    }
    let passphrase = match pass_file {
        Some(f) => std::fs::read_to_string(&f).unwrap_or_else(|e| {
            eprintln!("can't read {}: {e}", f.display());
            std::process::exit(2)
        }),
        None => std::env::var("KESTREL_SYNC_PASSPHRASE").unwrap_or_default(),
    };
    let passphrase = zeroize::Zeroizing::new(passphrase.trim().to_string());
    if sync.is_some() && passphrase.chars().count() < 12 {
        eprintln!("--sync needs KESTREL_SYNC_PASSPHRASE (or --passphrase-file): the same sync passphrase as your desktop.");
        std::process::exit(2);
    }
    let data = data.unwrap_or_else(|| {
        dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("kestrel-runner")
    });
    Args {
        status,
        once,
        sync,
        serve,
        data,
        passphrase,
        interval,
    }
}

/// Write a secret file readable only by this user.
pub(crate) fn write_private(path: &std::path::Path, contents: &str) -> std::io::Result<()> {
    write_private_bytes(path, contents.as_bytes())
}

pub(crate) fn write_private_bytes(path: &std::path::Path, contents: &[u8]) -> std::io::Result<()> {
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
        f.write_all(contents)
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
    if let Err(e) = std::fs::create_dir_all(&args.data) {
        eprintln!("can't create {}: {e}", args.data.display());
        std::process::exit(1);
    }
    let cancel = CancellationToken::new();
    let gateway = Arc::new(Gateway::new());
    {
        let c = cancel.clone();
        tokio::spawn(async move {
            let _ = tokio::signal::ctrl_c().await;
            log("stopping…");
            c.cancel();
        });
    }

    // ── Web/phone server with accounts ──────────────────────────────────────
    // One-time fresh start (KESTREL_RESET_ACCOUNTS=<any word>): earlier accounts are moved
    // into data/archive/<time>/, never deleted, and the word is remembered so it runs once.
    if let (Some(_), Ok(word)) = (args.serve, std::env::var("KESTREL_RESET_ACCOUNTS")) {
        let word: String = word
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .take(40)
            .collect();
        let marker = args.data.join(format!("reset-{word}.done"));
        if !word.is_empty() && !marker.exists() {
            let dest = args
                .data
                .join("archive")
                .join(format!("{}", kestrel_core::realms::now_ms()));
            let _ = std::fs::create_dir_all(&dest);
            for name in ["accounts.db", "accounts.db-wal", "accounts.db-shm", "users"] {
                let from = args.data.join(name);
                if from.exists() {
                    let _ = std::fs::rename(&from, dest.join(name));
                }
            }
            let _ = std::fs::write(&marker, b"");
            log(format!(
                "fresh start: earlier accounts archived in {}",
                dest.display()
            ));
        }
    }

    let accounts = if let Some(addr) = args.serve {
        let accounts = match accounts::Accounts::open(&args.data, gateway.clone(), cancel.clone()) {
            Ok(a) => Arc::new(a),
            Err(e) => {
                eprintln!("can't open accounts in {}: {e}", args.data.display());
                std::process::exit(1);
            }
        };
        // Beta: a fresh start for these accounts on every new version
        // (KESTREL_WIPE_ON_UPDATE=name[,name]). Archived under data/archive/, never deleted.
        if let Ok(names) = std::env::var("KESTREL_WIPE_ON_UPDATE") {
            let version = std::env::var("KESTREL_SHA256")
                .ok()
                .filter(|v| !v.trim().is_empty())
                .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string());
            let tag: String = version
                .chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .take(16)
                .collect();
            let marker = args.data.join(format!("wiped-{tag}.done"));
            if !marker.exists() {
                let dest = args
                    .data
                    .join("archive")
                    .join(format!("update-{}", kestrel_core::realms::now_ms()));
                for name in names.split(',').map(str::trim).filter(|n| !n.is_empty()) {
                    if let Some(to) = accounts.archive_user(name, &dest) {
                        log(format!(
                            "new version: account {name} archived in {} for a fresh start",
                            to.display()
                        ));
                    }
                }
                let _ = std::fs::write(&marker, b"");
            }
        }
        match tokio::net::TcpListener::bind(addr).await {
            Ok(l) => {
                log(format!(
                    "Kestrel web on {addr} · {} account(s) · sign-ups {}",
                    accounts.count(),
                    if accounts.open_signup {
                        "open"
                    } else {
                        "closed (first account only)"
                    }
                ));
                if !addr.ip().is_loopback() {
                    log("reachable from the network — serve it over HTTPS (your host's domain, Tailscale or a TLS proxy)");
                }
                let push = match push::Push::open(&args.data) {
                    Ok(p) => Some(Arc::new(p)),
                    Err(e) => {
                        log(format!("notifications off: {e}"));
                        None
                    }
                };
                let billing = match billing::Billing::open(&args.data) {
                    Ok(b) => {
                        log(if b.enabled() {
                            "billing on (Stripe connected)"
                        } else {
                            "billing off: nobody is limited"
                        });
                        Some(Arc::new(b))
                    }
                    Err(e) => {
                        log(format!("billing unavailable: {e}"));
                        None
                    }
                };
                let gallery = gallery::Gallery::open(&args.data).ok().map(Arc::new);
                let b = Arc::new(
                    bridge::Bridge::new(accounts.clone())
                        .with_push(push)
                        .with_billing(billing)
                        .with_gallery(gallery),
                );
                tokio::spawn(b.clone().serve(l));
                Some(b)
            }
            Err(e) => {
                eprintln!("can't listen on {addr}: {e}");
                std::process::exit(1);
            }
        }
    } else {
        None
    };

    // ── Desktop Metal (encrypted sync folder) ───────────────────────────────
    let metal = match &args.sync {
        Some(folder) => {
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
            if args.status {
                let (s, f, p) = (store.clone(), folder.clone(), args.passphrase.clone());
                match tokio::task::spawn_blocking(move || s.sync_folder_now(&f, &p)).await {
                    Ok(Ok(o)) => log(format!(
                        "synced with {} device(s); {} problem(s)",
                        o.peers.len(),
                        o.problems.len()
                    )),
                    Ok(Err(e)) => log(format!("sync failed: {e}")),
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
            let browser = GhostManager::browser_path();
            log(format!(
                "Metal {} · device {} · sync {} · browser: {}",
                env!("CARGO_PKG_VERSION"),
                store.device_id().unwrap_or_default(),
                folder.display(),
                browser
                    .as_deref()
                    .unwrap_or("none (Ghost-Tab routines will report it)")
            ));
            Some((
                RoutineHost {
                    store,
                    vault: Arc::new(Vault::new(Box::new(EnvStore))),
                    gateway: gateway.clone(),
                    ghost: browser.as_ref().map(|_| {
                        Arc::new(GhostManager::new(
                            args.data.join("ghost-profiles"),
                            Arc::new(|_| {}),
                        ))
                    }),
                    files: Files::home().ok().map(Arc::new),
                    cancel: cancel.clone(),
                    mcp: None,
                    allow_shell: true,
                },
                folder.clone(),
            ))
        }
        None => None,
    };

    let sync_round = |store: Arc<RealmStore>, folder: PathBuf, pass: zeroize::Zeroizing<String>| async move {
        tokio::task::spawn_blocking(move || store.sync_folder_now(&folder, &pass))
            .await
            .map_err(|e| e.to_string())
            .and_then(|r| r.map_err(|e| e.to_string()))
    };

    loop {
        if let Some((host, folder)) = &metal {
            match sync_round(host.store.clone(), folder.clone(), args.passphrase.clone()).await {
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
                if let Err(e) =
                    sync_round(host.store.clone(), folder.clone(), args.passphrase.clone()).await
                {
                    log(format!("sync failed: {e}"));
                }
            }
        }
        // Every account's routines run here: on a server there's no "desktop" to wait for.
        if let Some(b) = &accounts {
            let n = b.tick_all().await;
            if n > 0 {
                log(format!("ran {n} routine(s)"));
            }
        }
        if (args.once && accounts.is_none()) || cancel.is_cancelled() {
            break;
        }
        tokio::select! {
            _ = cancel.cancelled() => break,
            _ = tokio::time::sleep(Duration::from_secs(args.interval)) => {}
        }
    }
    if let Some((host, _)) = &metal {
        if let Some(g) = &host.ghost {
            g.stop_all().await;
        }
    }
}
