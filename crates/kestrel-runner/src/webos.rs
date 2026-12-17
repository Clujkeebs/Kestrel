//! Kestrel OS in a browser: the desktop shell's IPC, answered per account.
//!
//! The shell (`apps/shell`) speaks the same command names as in the Tauri app
//! (`packages/protocols`). In a browser served by this server, `host.ts` sends each
//! command as `POST /v1/ipc/<command>` with the same camelCase arguments, and
//! listens to `GET /v1/events` (Server-Sent Events) for what Tauri would emit.
//!
//! Every account is its own OS: its own realms database, files, keys, widgets, apps,
//! memory and routines. The server's **owner** (the oldest account) also gets the
//! terminal, the agent's shell tool and MCP servers — it's their machine. Everyone
//! else gets no process access at all.

use kestrel_core::agent::{
    self, AgentCtx, AgentEvents, ApprovalRegistry, ApprovalRequest, ToolEvent,
};
use kestrel_core::embed::{default_model, EmbedConfig};
use kestrel_core::files::Files;
use kestrel_core::gateway::{ChatMessage, ChatRequest, Gateway, GatewayError, Usage};
use kestrel_core::ghost::{GhostEvent, GhostManager, Step};
use kestrel_core::mcp::{McpHub, McpServerConfig, McpServerStatus};
use kestrel_core::pty::PtyManager;
use kestrel_core::realms::{RealmPatch, RealmStore, Reply};
use kestrel_core::risk::Autonomy;
use kestrel_core::routines::{CancellationToken, RoutineDraft, RoutineHost};
use kestrel_core::search::FileIndex;
use kestrel_core::seed::parse_seed;
use kestrel_core::streams::{valid_request_id, StreamRegistry};
use kestrel_core::turn::{is_no_tools_error, supports_tools};
use kestrel_core::vault::Vault;
use kestrel_core::{persona, Provider};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::broadcast;

const HISTORY_TURNS: u32 = 40;
/// Live agent turns per account at once (each is a model stream plus tools).
const MAX_STREAMS: usize = 3;

type Res = Result<Value, String>;

/// One account's running OS.
pub struct UserOs {
    pub store: Arc<RealmStore>,
    pub vault: Arc<Vault>,
    pub gateway: Arc<Gateway>,
    pub files: Option<Arc<Files>>,
    pub owner: bool,
    /// Where the server's monthly Claude-trial ledger lives (shared by every account).
    trial_dir: std::path::PathBuf,
    approvals: Arc<ApprovalRegistry>,
    streams: Arc<StreamRegistry>,
    pty: Option<Arc<PtyManager>>,
    mcp: Option<Arc<McpHub>>,
    /// Ghost-Tabs: a headless browser on the server, driven remotely (owner only).
    pub ghost: Option<Arc<GhostManager>>,
    file_index: Option<Arc<FileIndex>>,
    routine_cancel: Mutex<CancellationToken>,
    server_cancel: CancellationToken,
    events: broadcast::Sender<(String, String)>,
    /// Phone/tablet notifications for this account (web push), when set up.
    push: Option<(Arc<crate::push::Push>, String)>,
    /// The initiative engine is working right now (one run at a time per account).
    initiative_busy: Arc<std::sync::atomic::AtomicBool>,
    last_seen: std::sync::atomic::AtomicI64,
    /// This account's id (its private folder's name): sign-in pages come back with it.
    acct_id: String,
    /// Replies still being written: request id → (space, text so far). A page that was
    /// closed mid-reply (iPad Safari drops tabs) picks the reply back up from here.
    live: Mutex<std::collections::HashMap<String, (String, String)>>,
    /// Approvals still waiting for an answer (approval id → the event), so a tab opened
    /// from the "needs your OK" notification shows them.
    waiting: Mutex<std::collections::HashMap<String, Value>>,
}

fn s<E: ToString>(e: E) -> String {
    e.to_string()
}

fn to_value<T: Serialize>(v: T) -> Res {
    serde_json::to_value(v).map_err(s)
}

/// A camelCase argument, as Tauri would pass it to the command.
fn arg<T: DeserializeOwned>(args: &Value, key: &str) -> Result<T, String> {
    serde_json::from_value(args.get(key).cloned().unwrap_or(Value::Null))
        .map_err(|e| format!("Bad argument '{key}': {e}"))
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| format!("internal error: {e}"))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChatStartArgs {
    request_id: String,
    realm_id: String,
    provider: String,
    model: String,
    text: String,
    /// Talk to a specialist on the operator's team instead of the base agent.
    #[serde(default)]
    agent_id: Option<String>,
    /// The operator's day as their device sees it ("Sunday, 2026-11-29 (America/Los_Angeles)").
    #[serde(default)]
    local_day: Option<String>,
    /// Auto: pick the model for each step from the ones connected.
    #[serde(default)]
    auto: bool,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct TokenEvent {
    request_id: String,
    delta: String,
    done: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    usage: Option<Usage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ToolEventOut {
    request_id: String,
    #[serde(flatten)]
    event: ToolEvent,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ApprovalOut {
    request_id: String,
    #[serde(flatten)]
    request: ApprovalRequest,
}

/// Agent events → this account's browser tabs (coalesced like the desktop).
struct WebEvents {
    os: Arc<UserOs>,
    id: String,
    pending: String,
    full: String,
    last: Instant,
    /// The reply's steps in their final state (call id → step), saved with the reply.
    steps: Vec<(String, kestrel_core::realms::StoredTool)>,
}

impl WebEvents {
    fn flush(&mut self) {
        if !self.pending.is_empty() {
            if let Some(e) = self
                .os
                .live
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .get_mut(&self.id)
            {
                e.1.clone_from(&self.full);
            }
            let delta = std::mem::take(&mut self.pending);
            self.os.emit(
                "kestrel:token",
                TokenEvent {
                    request_id: self.id.clone(),
                    delta,
                    done: false,
                    usage: None,
                    error: None,
                },
            );
        }
        self.last = Instant::now();
    }
}

impl AgentEvents for WebEvents {
    fn text(&mut self, delta: &str) {
        self.pending.push_str(delta);
        self.full.push_str(delta);
        if self.last.elapsed() >= Duration::from_millis(50) {
            self.flush();
        }
    }
    fn tool(&mut self, event: ToolEvent) {
        self.flush();
        if matches!(event.status, "done" | "error" | "denied") {
            let step = kestrel_core::realms::StoredTool {
                name: event.name.clone(),
                summary: event.summary.clone(),
                status: event.status.to_string(),
                output: event.output.as_ref().map(|o| o.chars().take(600).collect()),
            };
            match self.steps.iter_mut().find(|(id, _)| *id == event.call_id) {
                Some(s) => s.1 = step,
                None => self.steps.push((event.call_id.clone(), step)),
            }
        }
        if event.status == "done"
            && matches!(event.name.as_str(), "create_widget" | "remove_widget")
        {
            self.os.emit("kestrel:widgets", ());
        }
        if event.status == "done" && event.name == "set_appearance" {
            self.os.emit("kestrel:appearance", ());
        }
        if event.status == "done" && event.name == "propose_rule" {
            self.os.emit("kestrel:rules", ());
        }
        if event.status == "done"
            && matches!(
                event.name.as_str(),
                "add_task" | "complete_task" | "move_task"
            )
        {
            self.os.emit("kestrel:tasks", ());
        }
        if event.status == "done" && event.name == "create_realm" {
            self.os.emit("kestrel:realms", ());
        }
        if event.status == "done" && event.name == "create_agent" {
            self.os.emit("kestrel:team", ());
        }
        if event.status == "done" && event.name == "create_app" {
            self.os.emit("kestrel:apps", json!({ "open": true }));
        }
        if event.status == "done"
            && matches!(
                event.name.as_str(),
                "add_to_app" | "update_app_item" | "remove_app_item" | "import_into_app"
            )
        {
            self.os.emit("kestrel:app-data", ());
        }
        self.os.emit(
            "kestrel:tool",
            ToolEventOut {
                request_id: self.id.clone(),
                event,
            },
        );
    }
    fn approval(&mut self, request: ApprovalRequest) {
        self.flush();
        if !self.os.watched() {
            self.os
                .notify("Kestrel needs your OK", &request.summary, "approval");
        }
        let out = ApprovalOut {
            request_id: self.id.clone(),
            request,
        };
        if let Ok(v) = serde_json::to_value(&out) {
            self.os
                .waiting
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .insert(out.request.approval_id.clone(), v);
        }
        self.os.emit("kestrel:approval", out);
    }
}

/// Things the browser can't do on a server, said plainly.
const NO_SYNC: &str =
    "This Kestrel is the server: your data already lives here, so folder sync isn't used.";
const NO_UPDATE: &str =
    "The server's owner updates this Kestrel; there's nothing to install from the browser.";
const NO_GHOST: &str = "The browser isn't turned on for this account on this server.";
const LOCAL_CONNECTOR_OWNER_ONLY: &str = "Connectors that run a program on the server are for its owner. Add a remote connector instead: its https address (most services have one).";
const OWNER_ONLY: &str =
    "Only the owner of this Kestrel server can do that — it runs programs on the server itself.";

impl UserOs {
    // Plain wiring of one account's parts; a builder would add ceremony without safety.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        store: Arc<RealmStore>,
        vault: Arc<Vault>,
        gateway: Arc<Gateway>,
        files: Option<Arc<Files>>,
        owner: bool,
        server_cancel: CancellationToken,
        private_dir: std::path::PathBuf,
        push: Option<(Arc<crate::push::Push>, String)>,
    ) -> Arc<Self> {
        let events = broadcast::channel(1024).0;
        // Browser profiles (with saved logins) live outside the Files area, so the agent's
        // file tools can never read them. Every account gets a browser: the owner's goes
        // anywhere; everyone else's reaches only the public internet, shares a few slots with
        // the other accounts, and closes after 10 idle minutes. KESTREL_SHARED_BROWSERS=0 keeps
        // it to the owner.
        let shared_ok = std::env::var("KESTREL_SHARED_BROWSERS").map_or(true, |v| v.trim() != "0");
        let ghost = ((owner || shared_ok) && GhostManager::browser_path().is_some()).then(|| {
            let tx: broadcast::Sender<(String, String)> = events.clone();
            let emit: kestrel_core::ghost::Emit = Arc::new(move |ev: GhostEvent| {
                if let Ok(p) = serde_json::to_string(&ev) {
                    let _ = tx.send(("kestrel:ghost".into(), p));
                }
            });
            let dir = private_dir.join("ghost-profiles");
            if owner {
                Arc::new(GhostManager::new(dir, emit))
            } else {
                let g = Arc::new(GhostManager::new_shared(dir, emit));
                let (weak, stop) = (Arc::downgrade(&g), server_cancel.clone());
                tokio::spawn(async move {
                    loop {
                        tokio::select! {
                            _ = stop.cancelled() => return,
                            _ = tokio::time::sleep(std::time::Duration::from_secs(60)) => {}
                        }
                        let Some(g) = weak.upgrade() else { return };
                        g.close_idle(std::time::Duration::from_secs(600)).await;
                    }
                });
                g
            }
        });
        let file_index = files
            .as_ref()
            .map(|f| Arc::new(FileIndex::new(f.root().to_path_buf())));
        // The owner's Terminal starts in the server's home folder; link their Files there
        // as ~/files so the shell and the Files app see the same documents.
        #[cfg(unix)]
        if owner {
            // Only the server home the boot loader set up (<data>/home), never a real
            // person's home folder when kestrel-runner runs on their own computer.
            let server_home = private_dir
                .parent()
                .and_then(|p| p.parent())
                .map(|d| d.join("home"));
            let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
            if let (Some(home), Some(f)) = (
                home.filter(|h| Some(h) == server_home.as_ref()),
                files.as_ref(),
            ) {
                let link = home.join("files");
                if std::fs::symlink_metadata(&link).is_err() {
                    let _ = std::os::unix::fs::symlink(f.root(), &link);
                }
            }
        }
        let os = Arc::new(Self {
            store,
            vault,
            gateway,
            files,
            owner,
            approvals: Arc::new(ApprovalRegistry::default()),
            streams: Arc::new(StreamRegistry::default()),
            pty: owner.then(|| Arc::new(PtyManager::default())),
            // Every account gets connectors; only the owner's may be local programs.
            mcp: Some(Arc::new(McpHub::new())),
            ghost,
            file_index,
            routine_cancel: Mutex::new(server_cancel.child_token()),
            initiative_busy: Default::default(),
            last_seen: Default::default(),
            acct_id: private_dir
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default(),
            live: Default::default(),
            waiting: Default::default(),
            server_cancel,
            trial_dir: private_dir
                .parent()
                .map(std::path::Path::to_path_buf)
                .unwrap_or_else(|| private_dir.clone()),
            events,
            push,
        });
        if let Some(idx) = os.file_index.clone() {
            std::thread::spawn(move || idx.rebuild());
        }
        if os.mcp.is_some() {
            let me = os.clone();
            tokio::spawn(async move {
                for cfg in me
                    .store
                    .mcp_servers()
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|c| c.enabled)
                {
                    me.connect_mcp(cfg).await;
                }
            });
        }
        os
    }

    /// True while at least one of this account's Kestrel tabs is connected.
    pub fn watched(&self) -> bool {
        self.events.receiver_count() > 0
    }

    /// Send a notification to the account's devices (in the background).
    pub fn notify(&self, title: &str, body: &str, tag: &str) {
        if let Some((push, acct)) = self.push.clone() {
            let (t, b, g) = (title.to_string(), body.to_string(), tag.to_string());
            tokio::spawn(async move {
                push.notify(&acct, &t, &b, &g).await;
            });
        }
    }

    /// Lend or take back the server's trial Claude key before a model call; says so once
    /// when this month's allowance runs out.
    async fn refresh_trial(&self) {
        let (v, st, dir) = (
            self.vault.clone(),
            self.store.clone(),
            self.trial_dir.clone(),
        );
        if let Ok(Some(note)) = blocking(move || crate::trial::refresh(&v, &st, &dir)).await {
            self.notify("Back on the free model", &note, "trial");
        }
    }

    pub fn emit(&self, event: &str, payload: impl Serialize) {
        if let Ok(p) = serde_json::to_string(&payload) {
            let _ = self.events.send((event.to_string(), p));
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<(String, String)> {
        self.events.subscribe()
    }

    fn files(&self) -> Result<Arc<Files>, String> {
        self.files
            .clone()
            .ok_or_else(|| "No file area for this account.".to_string())
    }

    /// The private part of this account's Claude connector address (made on first use;
    /// `rotate` makes a new one, so the old address stops working).
    pub fn connector_token(&self, rotate: bool) -> Result<String, String> {
        if !rotate {
            if let Some(t) = self
                .store
                .setting("connector.token")
                .map_err(s)?
                .filter(|t| t.len() >= 32)
            {
                return Ok(t);
            }
        }
        let t = kestrel_core::realms::random_hex(20);
        self.store.set_setting("connector.token", &t).map_err(s)?;
        Ok(t)
    }

    /// Whether `token` is this account's connector key (constant-time compare).
    pub fn connector_matches(&self, token: &str) -> bool {
        let Ok(Some(t)) = self.store.setting("connector.token") else {
            return false;
        };
        t.len() >= 32
            && t.len() == token.len()
            && t.bytes()
                .zip(token.bytes())
                .fold(0u8, |a, (x, y)| a | (x ^ y))
                == 0
    }

    /// One MCP message from Claude (or another client) for this account. Runs in the first
    /// space, unattended: anything that would ask is declined and waits for the operator.
    pub async fn connector(&self, msg: &Value) -> Option<Value> {
        let realm = self.store.list().ok()?.into_iter().next()?;
        let ctx = AgentCtx {
            files: self.files.clone(),
            memory: Some((self.store.clone(), realm.id.clone())),
            ghost: None,
            approvals: self.approvals.clone(),
            autonomy: Autonomy::parse(&realm.autonomy).unwrap_or_default(),
            unattended: true,
            model: Some(("kilo".into(), "kilo-auto/free".into())),
            mcp: None,
            tainted: Default::default(),
            secrets: self.vault.secret_values(),
            budget_left: None,
            allow_shell: false,
            wallet: None,
            tools: None,
            today: None,
            connectors: None,
            auto: None,
        };
        let out = kestrel_core::connector::handle(msg, &ctx, &self.store).await;
        if msg.get("method").and_then(Value::as_str) == Some("tools/call") {
            // Whatever Claude changed shows up on the iPad right away.
            for ev in [
                "kestrel:tasks",
                "kestrel:widgets",
                "kestrel:appearance",
                "kestrel:realms",
            ] {
                self.emit(ev, ());
            }
            self.emit("kestrel:apps", json!({ "open": false }));
        }
        out
    }

    async fn auto_for(
        &self,
        job: kestrel_core::router::Job,
        realm_id: &str,
    ) -> Option<Arc<kestrel_core::router::Auto>> {
        kestrel_core::router::gather(&self.vault, &self.gateway, &self.store, realm_id, job)
            .await
            .map(Arc::new)
    }

    pub fn routine_host(&self) -> RoutineHost {
        RoutineHost {
            store: self.store.clone(),
            vault: self.vault.clone(),
            gateway: self.gateway.clone(),
            ghost: self.ghost.clone(),
            files: self.files.clone(),
            mcp: self.mcp.clone(),
            allow_shell: self.owner,
            cancel: self
                .routine_cancel
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .clone(),
        }
    }

    /// Run this account's due routines (both "desktop" and "metal": the server is both).
    pub async fn tick(&self) -> usize {
        self.refresh_trial().await;
        let host = self.routine_host();
        let mut n = 0;
        for runner in ["desktop", "metal"] {
            for run in host.tick(runner).await {
                let (st, rid) = (self.store.clone(), run.realm_id.clone());
                if let Ok(Some(w)) = blocking(move || st.budget_warning_once(&rid)).await {
                    self.notify("Budget almost used", &w, "budget");
                }
                self.emit("kestrel:routine", &run);
                self.emit("kestrel:tasks", ());
                self.emit("kestrel:app-data", ());
                let first = run
                    .output
                    .lines()
                    .find(|l| !l.trim().is_empty())
                    .unwrap_or("");
                let title = match run.status.as_str() {
                    "needs_you" => format!("{} needs you", run.name),
                    "error" => format!("{} hit a problem", run.name),
                    _ => format!("{} is done", run.name),
                };
                self.notify(&title, first, &format!("routine-{}", run.id));
                n += 1;
            }
        }
        n
    }

    /// Note that the person is using Kestrel (saved at most every 10 minutes).
    fn seen(&self) {
        use std::sync::atomic::Ordering;
        let now = kestrel_core::realms::now_ms();
        if now - self.last_seen.load(Ordering::Relaxed) < 600_000 {
            return;
        }
        self.last_seen.store(now, Ordering::Relaxed);
        let _ = self
            .store
            .set_setting("account.last_seen", &now.to_string());
    }

    /// Used Kestrel in the last 3 days (or never recorded: a brand-new or just-updated account).
    fn recently_active(&self) -> bool {
        match self
            .store
            .setting("account.last_seen")
            .ok()
            .flatten()
            .and_then(|v| v.parse::<i64>().ok())
        {
            Some(t) => kestrel_core::realms::now_ms() - t < 3 * 86_400_000,
            None => true,
        }
    }

    /// The initiative engine: on by default on a server (free model), off when turned off.
    /// Runs in the background so routines and other accounts never wait on it.
    pub fn initiative(self: &Arc<Self>) {
        use std::sync::atomic::Ordering;
        // Nobody's been here for days: don't spend the shared free model on an empty room.
        if !self.recently_active() || self.initiative_busy.swap(true, Ordering::SeqCst) {
            return;
        }
        let me = self.clone();
        tokio::spawn(async move {
            let host = me.routine_host();
            let entry = host
                .initiative_tick(true, kestrel_core::Provider::Kilo, "kilo-auto/free")
                .await;
            me.initiative_busy.store(false, Ordering::SeqCst);
            if let Some(e) = entry {
                // It may have added tasks, built apps or filled them in: open windows catch up.
                me.emit("kestrel:initiative", &e);
                me.emit("kestrel:tasks", ());
                me.emit("kestrel:apps", json!({ "open": false }));
                me.emit("kestrel:app-data", ());
                let body = e
                    .done
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "Open Kestrel to see the report.".into());
                let title = if e.needs.is_empty() {
                    format!(
                        "Kestrel did {} thing{} for you",
                        e.done.len(),
                        if e.done.len() == 1 { "" } else { "s" }
                    )
                } else {
                    format!(
                        "Kestrel did {} things · {} need you",
                        e.done.len(),
                        e.needs.len()
                    )
                };
                me.notify(&title, &body, "initiative");
            }
        });
    }

    async fn connect_mcp(&self, cfg: McpServerConfig) -> McpServerStatus {
        let local_not_allowed = !self.owner && cfg.url.trim().is_empty();
        let Some(hub) = self.mcp.clone().filter(|_| !local_not_allowed) else {
            return McpServerStatus {
                config: cfg,
                state: "error".into(),
                error: Some(LOCAL_CONNECTOR_OWNER_ONLY.into()),
                server_name: None,
                tools: vec![],
            };
        };
        let v = self.vault.clone();
        let (name, keys) = (cfg.name.clone(), cfg.env_keys.clone());
        let mut env = blocking(move || v.mcp_env(&name, &keys).unwrap_or_default())
            .await
            .unwrap_or_default();
        if cfg.auth != "oauth" {
            return hub.connect(cfg, env).await;
        }
        // Signed-in connector: a fresh access token (refreshed when it ran out), and one more
        // try with a refreshed token if the connector says the old one stopped working.
        let tokens = self.oauth_tokens(&cfg.name).await;
        let Some(mut t) = tokens else {
            return McpServerStatus {
                config: cfg,
                state: "error".into(),
                error: Some(kestrel_core::mcp_http::NEEDS_SIGN_IN.into()),
                server_name: None,
                tools: vec![],
            };
        };
        if kestrel_core::mcp_oauth::expiring(&t) {
            if let Ok(n) = kestrel_core::mcp_oauth::refresh(&t).await {
                self.save_oauth_tokens(&cfg.name, &n);
                t = n;
            }
        }
        env.insert(
            kestrel_core::mcp::OAUTH_ACCESS.into(),
            t.access_token.clone(),
        );
        let st = hub.connect(cfg.clone(), env.clone()).await;
        let needs = st
            .error
            .as_deref()
            .is_some_and(|e| e.starts_with(kestrel_core::mcp_http::NEEDS_SIGN_IN));
        if needs && t.refresh_token.is_some() {
            if let Ok(n) = kestrel_core::mcp_oauth::refresh(&t).await {
                self.save_oauth_tokens(&cfg.name, &n);
                env.insert(
                    kestrel_core::mcp::OAUTH_ACCESS.into(),
                    n.access_token.clone(),
                );
                return hub.connect(cfg, env).await;
            }
        }
        st
    }

    async fn oauth_tokens(&self, server: &str) -> Option<kestrel_core::mcp_oauth::Tokens> {
        let (v, k) = (self.vault.clone(), format!("tokens.{server}"));
        blocking(move || v.oauth(&k).ok().flatten())
            .await
            .ok()
            .flatten()
            .and_then(|j| serde_json::from_str(&j).ok())
    }

    fn save_oauth_tokens(&self, server: &str, t: &kestrel_core::mcp_oauth::Tokens) {
        if let Ok(j) = serde_json::to_string(t) {
            let _ = self.vault.set_oauth(&format!("tokens.{server}"), &j);
        }
    }

    /// Add a catalog connector: keep its key (if any), connect it, or start its sign-in.
    /// `{"signIn": url}` for sign-in connectors, `{"status": …}` once connected.
    pub async fn add_connector(&self, id: &str, key: Option<String>) -> Res {
        let entry =
            kestrel_core::catalog::entry(id).ok_or("That connector isn't in the catalog.")?;
        let cfg = kestrel_core::catalog::config_for(entry);
        let (r2, v, c, k) = (
            self.store.clone(),
            self.vault.clone(),
            cfg.clone(),
            key.clone(),
        );
        blocking(move || -> Result<(), String> {
            r2.save_mcp_server(&c).map_err(s)?;
            if let (Some(k), Some(name)) = (k.filter(|k| !k.trim().is_empty()), c.env_keys.first())
            {
                v.set_mcp_env(&c.name, name, k.trim()).map_err(s)?;
            }
            Ok(())
        })
        .await??;
        if entry.auth == "bearer"
            && key.as_deref().is_none_or(|k| k.trim().is_empty())
            && self
                .vault
                .mcp_env_present(&cfg.name, &cfg.env_keys)
                .is_empty()
        {
            return Err(format!(
                "{} needs its API key: {}",
                entry.name, entry.key_help
            ));
        }
        if entry.auth == "oauth" && self.oauth_tokens(&cfg.name).await.is_none() {
            let url = self.oauth_start(&cfg.name).await?;
            return Ok(json!({ "signIn": url }));
        }
        let st = self.connect_mcp(cfg).await;
        self.emit("kestrel:mcp", &st);
        to_value(json!({ "status": st }))
    }

    /// The address sign-in pages send people back to (this server's public https address).
    pub fn oauth_redirect() -> Result<String, String> {
        let base = std::env::var("KESTREL_PUBLIC_URL")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .or_else(|| {
                std::env::var("RAILWAY_PUBLIC_DOMAIN")
                    .ok()
                    .filter(|v| !v.trim().is_empty())
                    .map(|d| format!("https://{d}"))
            })
            .ok_or("Sign-in needs this server's public address: set KESTREL_PUBLIC_URL.")?;
        Ok(format!("{}/v1/oauth/callback", base.trim_end_matches('/')))
    }

    /// "Sign in with OpenRouter": one account for Claude, GPT, Gemini, Grok and more. PKCE;
    /// OpenRouter hands back a key the person controls (and can cap) in their OpenRouter account.
    async fn openrouter_start(&self) -> Result<String, String> {
        let base = Self::oauth_redirect()?
            .trim_end_matches("/v1/oauth/callback")
            .to_string();
        let id = kestrel_core::realms::random_hex(12);
        let (verifier, challenge) = kestrel_core::mcp_oauth::pkce();
        self.vault
            .set_oauth(
                &format!("pending.or.{id}"),
                &serde_json::json!({ "verifier": verifier, "at": kestrel_core::realms::now_ms() })
                    .to_string(),
            )
            .map_err(s)?;
        let callback = format!("{base}/v1/oauth/openrouter/{}.{id}", self.acct_id);
        Ok(format!(
            "https://openrouter.ai/auth?callback_url={}&code_challenge={challenge}&code_challenge_method=S256",
            callback.replace(':', "%3A").replace('/', "%2F")
        ))
    }

    pub async fn openrouter_finish(&self, id: &str, code: &str) -> Result<(), String> {
        let key = format!("pending.or.{id}");
        let p: Value = self
            .vault
            .oauth(&key)
            .map_err(s)?
            .and_then(|j| serde_json::from_str(&j).ok())
            .ok_or("That sign-in expired. Start it again from Kestrel.")?;
        self.vault.clear_oauth(&key);
        if kestrel_core::realms::now_ms() - p["at"].as_i64().unwrap_or(0) > 15 * 60_000 {
            return Err("That sign-in took too long. Start it again from Kestrel.".into());
        }
        let r: Value = reqwest::Client::new()
            .post("https://openrouter.ai/api/v1/auth/keys")
            .json(&json!({ "code": code, "code_verifier": p["verifier"], "code_challenge_method": "S256" }))
            .send()
            .await
            .map_err(|e| format!("couldn't reach OpenRouter: {e}"))?
            .json()
            .await
            .map_err(|_| "OpenRouter's answer wasn't readable.".to_string())?;
        let k = r
            .get("key")
            .and_then(Value::as_str)
            .ok_or("OpenRouter didn't hand back a key.")?;
        self.vault
            .set(kestrel_core::Provider::Openrouter, k)
            .map_err(s)?;
        self.emit("kestrel:keys", ());
        Ok(())
    }

    /// Start signing in to a connector: returns the page to open.
    async fn oauth_start(&self, server: &str) -> Result<String, String> {
        let cfg = self
            .store
            .mcp_servers()
            .map_err(s)?
            .into_iter()
            .find(|c| c.name == server)
            .ok_or("That connector isn't set up.")?;
        if cfg.url.trim().is_empty() {
            return Err("Only remote connectors sign in.".into());
        }
        let hint = self
            .mcp
            .as_ref()
            .and_then(|m| m.statuses().into_iter().find(|st| st.config.name == server))
            .and_then(|st| st.error)
            .and_then(|e| e.split_once(": ").map(|(_, h)| h.to_string()));
        let id = kestrel_core::realms::random_hex(12);
        let state = format!("{}.{id}", self.acct_id);
        let (url, pending) = kestrel_core::mcp_oauth::begin(
            server,
            cfg.url.trim(),
            hint.as_deref(),
            &Self::oauth_redirect()?,
            &state,
        )
        .await?;
        self.vault
            .set_oauth(
                &format!("pending.{id}"),
                &serde_json::to_string(&pending).map_err(s)?,
            )
            .map_err(s)?;
        Ok(url)
    }

    /// The sign-in page sent the person back: trade the code for tokens and connect.
    pub async fn oauth_finish(&self, id: &str, code: &str) -> Result<String, String> {
        let key = format!("pending.{id}");
        let pending: kestrel_core::mcp_oauth::Pending = self
            .vault
            .oauth(&key)
            .map_err(s)?
            .and_then(|j| serde_json::from_str(&j).ok())
            .ok_or("That sign-in expired. Start it again from Kestrel.")?;
        self.vault.clear_oauth(&key);
        if kestrel_core::realms::now_ms() - pending.created_at > 15 * 60_000 {
            return Err("That sign-in took too long. Start it again from Kestrel.".into());
        }
        let t = kestrel_core::mcp_oauth::finish(&pending, code).await?;
        self.save_oauth_tokens(&pending.server, &t);
        let cfg = self
            .store
            .mcp_servers()
            .map_err(s)?
            .into_iter()
            .find(|c| c.name == pending.server)
            .ok_or("That connector was removed.")?;
        let st = self.connect_mcp(cfg).await;
        self.emit("kestrel:mcp", &st);
        match st.state.as_str() {
            "ready" => Ok(pending.server),
            _ => Err(st.error.unwrap_or_else(|| "It didn't connect.".into())),
        }
    }

    /// Run one IPC command. Same names and arguments as the Tauri host.
    pub async fn dispatch(self: &Arc<Self>, cmd: &str, a: Value) -> Res {
        self.seen();
        let r = self.store.clone();
        macro_rules! db {
            ($body:expr) => {{
                let r = r.clone();
                to_value(blocking(move || $body(&r)).await?.map_err(s)?)
            }};
        }
        match cmd {
            "kestrel_boot_info" => to_value(kestrel_core::boot_info()),

            // ── Keys & models ────────────────────────────────────────────
            "vault_status" => {
                let v = self.vault.clone();
                to_value(blocking(move || v.status()).await?)
            }
            "vault_set_key" => {
                let p = provider(&arg::<String>(&a, "providerId")?)?;
                let key = zeroize::Zeroizing::new(arg::<String>(&a, "apiKey")?);
                let v = self.vault.clone();
                let masked = blocking(move || v.set(p, &key)).await?.map_err(s)?;
                Ok(json!({ "ok": true, "masked": masked }))
            }
            "vault_delete_key" => {
                let p = provider(&arg::<String>(&a, "providerId")?)?;
                let v = self.vault.clone();
                blocking(move || v.delete(p)).await?.map_err(s)?;
                Ok(Value::Null)
            }
            "gateway_list_models" => {
                let p = provider(&arg::<String>(&a, "providerId")?)?;
                let v = self.vault.clone();
                let cred = blocking(move || v.credential(p))
                    .await?
                    .map_err(s)?
                    .ok_or_else(|| GatewayError::MissingKey(p).to_string())?;
                let mut list = self.gateway.list_models(p, &cred).await.map_err(s)?;
                if p.free_without_key() {
                    let has_key = self.vault.status().iter().any(|k| k.provider == p && k.has_key);
                    let free = |m: &str| m.ends_with(":free") || m.ends_with("/free");
                    if !has_key {
                        list.retain(|m| free(m));
                    }
                    list.sort_by_key(|m| (m != Provider::KILO_FREE_DEFAULT, !free(m), m.clone()));
                }
                to_value(list)
            }

            // ── Chat & agents ────────────────────────────────────────────
            "chat_stream_start" => self.chat_start(arg(&a, "args")?).await,
            "chat_stream_cancel" => to_value(self.streams.cancel(&arg::<String>(&a, "requestId")?)),
            "approval_respond" => {
                let id: String = arg(&a, "approvalId")?;
                self.waiting.lock().unwrap_or_else(|p| p.into_inner()).remove(&id);
                to_value(self.approvals.respond(&id, arg(&a, "allow")?))
            }
            "kill_switch_trigger" => {
                self.approvals.deny_all();
                self.waiting.lock().unwrap_or_else(|p| p.into_inner()).clear();
                let streams = self.streams.cancel_all();
                {
                    let mut tok = self.routine_cancel.lock().unwrap_or_else(|p| p.into_inner());
                    tok.cancel();
                    *tok = self.server_cancel.child_token();
                }
                if let Some(p) = &self.pty {
                    p.kill_all();
                }
                let ghosts = match &self.ghost {
                    Some(g) => g.stop_all().await,
                    None => 0,
                };
                Ok(json!({ "streamsCancelled": streams + ghosts }))
            }

            // ── Terminal (owner only) ────────────────────────────────────
            "pty_spawn" => {
                let pty = self.pty.clone().ok_or(OWNER_ONLY)?;
                let (cols, rows): (u16, u16) = (arg(&a, "cols")?, arg(&a, "rows")?);
                let cell = Arc::new(std::sync::OnceLock::<u32>::new());
                let (o1, c1) = (self.clone(), cell.clone());
                let (o2, c2) = (self.clone(), cell.clone());
                let id = pty
                    .spawn(
                        cols,
                        rows,
                        move |data| {
                            let id = *c1.wait();
                            o1.emit("kestrel:pty", json!({ "id": id, "data": data }));
                        },
                        move |code| {
                            let id = *c2.wait();
                            o2.emit("kestrel:pty_exit", json!({ "id": id, "code": code }));
                        },
                    )
                    .map_err(s)?;
                let _ = cell.set(id);
                to_value(id)
            }
            "pty_write" => {
                let pty = self.pty.clone().ok_or(OWNER_ONLY)?;
                pty.write(arg(&a, "id")?, &arg::<String>(&a, "data")?).map_err(s)?;
                Ok(Value::Null)
            }
            "pty_resize" => {
                let pty = self.pty.clone().ok_or(OWNER_ONLY)?;
                pty.resize(arg(&a, "id")?, arg(&a, "cols")?, arg(&a, "rows")?)
                    .map_err(s)?;
                Ok(Value::Null)
            }
            "pty_kill" => to_value(self.pty.as_ref().is_some_and(|p| p.kill(arg(&a, "id").unwrap_or(0)))),

            // ── Realms ───────────────────────────────────────────────────
            "realm_list" => db!(|r: &RealmStore| r.list()),
            "realm_create" => {
                let (n, rules, acc): (String, String, String) =
                    (arg(&a, "name")?, arg(&a, "systemRules")?, arg(&a, "accentColor")?);
                db!(move |r: &RealmStore| r.create(&n, &rules, &acc))
            }
            "realm_update" => {
                let (id, patch): (String, RealmPatch) = (arg(&a, "id")?, arg(&a, "patch")?);
                db!(move |r: &RealmStore| r.update(&id, patch))
            }
            "realm_delete" => {
                let id: String = arg(&a, "id")?;
                db!(move |r: &RealmStore| r.delete(&id))
            }
            "realm_messages" => {
                let (id, limit): (String, Option<u32>) = (arg(&a, "realmId")?, arg(&a, "limit")?);
                db!(move |r: &RealmStore| r.messages(&id, limit.unwrap_or(200)))
            }
            "realm_clear" => {
                let id: String = arg(&a, "realmId")?;
                db!(move |r: &RealmStore| r.clear_messages(&id))
            }
            "realm_budget" => {
                let id: String = arg(&a, "realmId")?;
                db!(move |r: &RealmStore| r.budget_status(&id))
            }
            "realm_budget_set" => {
                let (id, t): (String, i64) = (arg(&a, "realmId")?, arg(&a, "monthlyTokens")?);
                db!(move |r: &RealmStore| r.set_token_budget(&id, t))
            }

            // ── Files (this account's own area) ──────────────────────────
            "files_places" => {
                let f = self.files()?;
                to_value(blocking(move || f.places()).await?)
            }
            "files_list" => {
                let (f, p): (_, String) = (self.files()?, arg(&a, "path")?);
                to_value(blocking(move || f.list(&p)).await?.map_err(s)?)
            }
            "files_preview" => {
                let (f, p): (_, String) = (self.files()?, arg(&a, "path")?);
                to_value(blocking(move || f.preview(&p)).await?.map_err(s)?)
            }
            "files_mkdir" => {
                let (f, p, n): (_, String, String) = (self.files()?, arg(&a, "parent")?, arg(&a, "name")?);
                to_value(blocking(move || f.mkdir(&p, &n)).await?.map_err(s)?)
            }
            "files_upload" => {
                let f = self.files()?;
                let (folder, name, data): (String, String, String) = (
                    arg::<Option<String>>(&a, "folder")?.unwrap_or_else(|| "Context".into()),
                    arg(&a, "name")?,
                    arg(&a, "dataBase64")?,
                );
                // The saved place as the person sees it ("Context/sales.csv"), not the server's disk path.
                let root = f.root().display().to_string();
                let saved = blocking(move || f.upload_base64(&folder, &name, &data)).await?.map_err(s)?;
                to_value(saved.strip_prefix(&root).map(|p| p.trim_start_matches(['/', '\\']).to_string()).unwrap_or(saved))
            }
            "wallet_breached" => {
                let v = self.vault.clone();
                let hashes = blocking(move || v.wallet_breach_hashes()).await?.map_err(s)?;
                to_value(kestrel_core::wallet::breached(hashes).await?)
            }
            "wallet_list" => {
                let v = self.vault.clone();
                to_value(blocking(move || v.wallet_list()).await?.map_err(s)?)
            }
            "wallet_save_login" => {
                let v = self.vault.clone();
                let (id, label, site, user, pass): (Option<String>, String, String, String, String) = (
                    arg(&a, "id")?,
                    arg(&a, "label")?,
                    arg(&a, "site")?,
                    arg(&a, "username")?,
                    arg(&a, "password")?,
                );
                let pass = zeroize::Zeroizing::new(pass);
                let totp = zeroize::Zeroizing::new(arg::<Option<String>>(&a, "totp")?);
                to_value(
                    blocking(move || {
                        v.wallet_save_login(kestrel_core::wallet::LoginInput {
                            id: id.as_deref(),
                            label: &label,
                            site: &site,
                            username: &user,
                            password: &pass,
                            totp: totp.as_deref(),
                        })
                    })
                    .await?
                    .map_err(s)?,
                )
            }
            "wallet_save_card" => {
                let v = self.vault.clone();
                let (id, label, name, number, exp, cvc, zip): (Option<String>, String, String, String, String, String, String) = (
                    arg(&a, "id")?,
                    arg(&a, "label")?,
                    arg(&a, "name")?,
                    arg(&a, "number")?,
                    arg(&a, "exp")?,
                    arg(&a, "cvc")?,
                    arg(&a, "zip")?,
                );
                let (number, cvc) = (zeroize::Zeroizing::new(number), zeroize::Zeroizing::new(cvc));
                to_value(
                    blocking(move || {
                        v.wallet_save_card(kestrel_core::wallet::CardInput {
                            id: id.as_deref(),
                            label: &label,
                            name: &name,
                            number: &number,
                            exp: &exp,
                            cvc: &cvc,
                            zip: &zip,
                        })
                    })
                    .await?
                    .map_err(s)?,
                )
            }
            // The bridge checks the account password before a reveal reaches here.
            "wallet_reveal" => {
                // Only after the bridge checked the account password (it sets `verified`).
                if arg::<Option<bool>>(&a, "verified")? != Some(true) {
                    return Err("Enter your Kestrel password to see a saved password.".into());
                }
                let (v, id): (_, String) = (self.vault.clone(), arg(&a, "id")?);
                to_value(blocking(move || v.wallet_reveal(&id).map(|p| p.to_string())).await?.map_err(s)?)
            }
            "wallet_import" => {
                let (v, csv): (_, String) = (self.vault.clone(), arg(&a, "csv")?);
                let csv = zeroize::Zeroizing::new(csv);
                to_value(blocking(move || v.wallet_import(&csv)).await?.map_err(s)?)
            }
            "wallet_generate" => {
                let len: Option<usize> = arg(&a, "length")?;
                to_value(kestrel_core::passwords::generate(len.unwrap_or(20)).to_string())
            }
            "wallet_delete" => {
                let (v, id): (_, String) = (self.vault.clone(), arg(&a, "id")?);
                to_value(blocking(move || v.wallet_delete(&id)).await?.map_err(s)?)
            }
            "wallet_for_page" => {
                let Some(g) = self.ghost.clone() else {
                    return Ok(json!([]));
                };
                to_value(kestrel_core::wallet::for_page(&self.vault, &g, &arg::<String>(&a, "realmId")?).await?)
            }
            "wallet_fill" => {
                let g = self.ghost.clone().ok_or(NO_GHOST)?;
                to_value(
                    kestrel_core::wallet::fill(&self.vault, &g, &arg::<String>(&a, "realmId")?, &arg::<String>(&a, "id")?)
                        .await?,
                )
            }
            "wallet_code" => {
                let (v, id): (_, String) = (self.vault.clone(), arg(&a, "id")?);
                to_value(blocking(move || v.wallet_code(&id)).await?.map_err(s)?)
            }
            "wallet_fill_code" => {
                let g = self.ghost.clone().ok_or(NO_GHOST)?;
                to_value(
                    kestrel_core::wallet::fill_code(&self.vault, &g, &arg::<String>(&a, "realmId")?, &arg::<String>(&a, "id")?)
                        .await?,
                )
            }
            "wallet_login_offer" => {
                let Some(g) = self.ghost.clone() else {
                    return Ok(Value::Null);
                };
                to_value(kestrel_core::wallet::login_offer(&self.vault, &g, &arg::<String>(&a, "realmId")?)?)
            }
            "wallet_answer_login_offer" => {
                let g = self.ghost.clone().ok_or(NO_GHOST)?;
                to_value(kestrel_core::wallet::answer_login_offer(
                    &self.vault,
                    &g,
                    &arg::<String>(&a, "realmId")?,
                    arg::<bool>(&a, "save")?,
                )?)
            }
            "files_rename" => {
                let (f, p, n): (_, String, String) = (self.files()?, arg(&a, "path")?, arg(&a, "newName")?);
                to_value(blocking(move || f.rename(&p, &n)).await?.map_err(s)?)
            }
            "files_trash" => {
                let (f, p): (_, String) = (self.files()?, arg(&a, "path")?);
                blocking(move || f.trash(&p)).await?.map_err(s)?;
                Ok(Value::Null)
            }
            "files_untrash" => {
                let (f, p): (_, String) = (self.files()?, arg(&a, "path")?);
                blocking(move || f.untrash(&p)).await?.map_err(s)?;
                Ok(Value::Null)
            }
            "files_open" => Err("Opening a file in another app isn't possible from a browser. Use the preview in Files.".into()),

            // ── Agent teams ──────────────────────────────────────────────
            "team_list" => db!(|r: &RealmStore| r.team()),
            "team_save" => {
                let (name, role, tools, provider, model): (String, String, Vec<String>, Option<String>, Option<String>) = (
                    arg(&a, "name")?,
                    arg(&a, "role")?,
                    arg(&a, "tools")?,
                    arg(&a, "provider")?,
                    arg(&a, "model")?,
                );
                db!(move |r: &RealmStore| r.save_team_agent(
                    &name,
                    &role,
                    &tools,
                    provider.as_deref().unwrap_or(""),
                    model.as_deref().unwrap_or("")
                ))
            }
            "team_delete" => {
                let id: String = arg(&a, "id")?;
                db!(move |r: &RealmStore| r.delete_team_agent(&id))
            }

            // ── Rule cards (only the operator activates them) ────────────
            "rules_list" => db!(|r: &RealmStore| r.rule_cards()),
            "rules_set_status" => {
                let (id, status): (String, String) = (arg(&a, "id")?, arg(&a, "status")?);
                db!(move |r: &RealmStore| r.set_rule_status(&id, &status))
            }
            "rules_delete" => {
                let id: String = arg(&a, "id")?;
                db!(move |r: &RealmStore| r.delete_rule(&id))
            }
            "rules_set_spending" => {
                let usd: Option<f64> = arg(&a, "usdPerDay")?;
                db!(move |r: &RealmStore| r.set_spending_limit(usd))
            }

            // ── Appearance ───────────────────────────────────────────────
            "appearance_get" => db!(|r: &RealmStore| r.appearance()),
            "appearance_set" => {
                let (patch, note): (Value, Option<String>) = (arg(&a, "patch")?, arg(&a, "note")?);
                let out = db!(move |r: &RealmStore| r.set_appearance(&patch, note.as_deref().unwrap_or("")));
                self.emit("kestrel:appearance", ());
                out
            }
            "appearance_undo" => {
                let out = db!(|r: &RealmStore| r.undo_appearance());
                self.emit("kestrel:appearance", ());
                out
            }
            "appearance_history" => db!(|r: &RealmStore| r.appearance_history()),

            // ── Docs ─────────────────────────────────────────────────────
            "docs_list" => db!(|r: &RealmStore| r.docs()),
            "docs_save" => {
                let (id, body): (String, String) = (arg(&a, "id")?, arg(&a, "body")?);
                db!(move |r: &RealmStore| r.save_doc(&id, &body))
            }
            "docs_delete" => {
                let id: String = arg(&a, "id")?;
                db!(move |r: &RealmStore| r.delete_doc(&id))
            }

            // ── Tasks ────────────────────────────────────────────────────
            "task_list" => db!(|r: &RealmStore| r.tasks(12 * 3600 * 1000)),
            "task_add" => {
                let (realm, title, due): (String, String, String) =
                    (arg(&a, "realmId")?, arg(&a, "title")?, arg(&a, "due")?);
                db!(move |r: &RealmStore| r.add_task(&realm, &title, &due, "", "you"))
            }
            "task_edit" => {
                let id: String = arg(&a, "id")?;
                let title: Option<String> = arg(&a, "title").ok();
                let due: Option<String> = arg(&a, "due").ok();
                db!(move |r: &RealmStore| r.edit_task(&id, title.as_deref(), due.as_deref()))
            }
            "task_done" => {
                let (id, done): (String, bool) = (arg(&a, "id")?, arg(&a, "done")?);
                db!(move |r: &RealmStore| r.set_task_done(&id, done))
            }
            "task_delete" => {
                let id: String = arg(&a, "id")?;
                db!(move |r: &RealmStore| r.delete_task(&id))
            }

            // ── Memory ───────────────────────────────────────────────────
            "memory_list" => {
                let id: String = arg(&a, "realmId")?;
                db!(move |r: &RealmStore| r.memories(&id))
            }
            "memory_add" => {
                let (id, k, c): (String, String, String) = (arg(&a, "realmId")?, arg(&a, "kind")?, arg(&a, "content")?);
                db!(move |r: &RealmStore| r.remember(&id, &k, &c, "operator"))
            }
            "memory_forget" => {
                let (id, m): (String, i64) = (arg(&a, "realmId")?, arg(&a, "id")?);
                db!(move |r: &RealmStore| r.forget(&id, m))
            }
            "memory_pin" => {
                let (id, m, p): (String, i64, bool) = (arg(&a, "realmId")?, arg(&a, "id")?, arg(&a, "pinned")?);
                db!(move |r: &RealmStore| r.set_pinned(&id, m, p))
            }
            "memory_semantic_status" => {
                let id: String = arg(&a, "realmId")?;
                db!(move |r: &RealmStore| r.semantic_status(&id))
            }
            "memory_semantic_set" => {
                let (p, model): (String, Option<String>) = (arg(&a, "provider")?, arg(&a, "model")?);
                let cfg = if p == "off" {
                    None
                } else {
                    let p = Provider::parse(&p).ok_or("Unknown provider.")?;
                    let model = model
                        .filter(|m| !m.trim().is_empty())
                        .or_else(|| default_model(p).map(str::to_string))
                        .ok_or("That provider can't make embeddings — use OpenAI or Google.")?;
                    Some(EmbedConfig {
                        provider: p,
                        model: model.trim().to_string(),
                    })
                };
                db!(move |r: &RealmStore| r.set_embed_config(cfg.as_ref()))
            }
            "memory_semantic_index" => self.semantic_index(arg(&a, "realmId")?).await,

            // ── Live Mutation Engine & App Forge ─────────────────────────
            "widget_list" => db!(|r: &RealmStore| r.widgets()),
            "widget_rendered" => {
                let (n, t): (String, String) = (arg(&a, "name")?, arg(&a, "text")?);
                db!(move |r: &RealmStore| r.set_widget_text(&n, &t))
            }
            "widget_remove" => {
                let n: String = arg(&a, "name")?;
                let out = db!(move |r: &RealmStore| r.remove_widget(&n));
                self.emit("kestrel:widgets", ());
                out
            }
            "mutation_revert_last" => {
                let out = db!(|r: &RealmStore| r.revert_last_mutation());
                self.emit("kestrel:widgets", ());
                out
            }
            "mutation_history" => {
                let l: Option<u32> = arg(&a, "limit")?;
                db!(move |r: &RealmStore| r.mutations(l.unwrap_or(50)))
            }
            "mutation_detail" => {
                let id: i64 = arg(&a, "id")?;
                db!(move |r: &RealmStore| r.mutation_detail(id))
            }
            "mutation_undo" => {
                let id: i64 = arg(&a, "id")?;
                let out = db!(move |r: &RealmStore| r.undo_mutation(id));
                self.emit("kestrel:widgets", ());
                out
            }
            "forge_list" => db!(|r: &RealmStore| r.apps()),
            "forge_undo" => {
                let n: String = arg(&a, "name")?;
                let out = db!(move |r: &RealmStore| r.undo_app(&n));
                self.emit("kestrel:apps", json!({ "open": false }));
                out
            }
            "forge_remove" => {
                let n: String = arg(&a, "name")?;
                let out = db!(move |r: &RealmStore| r.remove_app(&n));
                self.emit("kestrel:apps", json!({ "open": false }));
                out
            }
            "forge_data" => {
                let n: String = arg(&a, "name")?;
                db!(move |r: &RealmStore| r.app_data(&n))
            }
            "forge_data_set" => {
                let (n, k, v): (String, String, Option<String>) = (arg(&a, "name")?, arg(&a, "key")?, arg(&a, "value")?);
                db!(move |r: &RealmStore| r.set_app_data(&n, &k, v.as_deref()))
            }

            // ── Claude connector ─────────────────────────────────────────
            "claude_import" => {
                let (st, data): (_, String) = (self.store.clone(), arg(&a, "dataBase64")?);
                to_value(blocking(move || st.import_claude_export_base64(&data)).await?.map_err(s)?)
            }
            // A big export arrives in pieces (each under the request limit), then is read once.
            "claude_import_part" => {
                use base64::Engine;
                let (id, index, data, last): (String, u32, String, bool) =
                    (arg(&a, "uploadId")?, arg(&a, "index")?, arg(&a, "dataBase64")?, arg(&a, "last")?);
                if id.len() != 16 || !id.chars().all(|c| c.is_ascii_hexdigit()) {
                    return Err("Bad upload id.".into());
                }
                let root = self.files.as_ref().ok_or("Files aren't available here.")?.root().to_path_buf();
                let st = self.store.clone();
                to_value(
                    blocking(move || -> Result<Option<kestrel_core::chats_import::ImportSummary>, String> {
                        let dir = root.join(".kestrel-imports");
                        std::fs::create_dir_all(&dir).map_err(s)?;
                        let path = dir.join(format!("{id}.part"));
                        let bytes = base64::engine::general_purpose::STANDARD
                            .decode(data.trim())
                            .map_err(|_| "That upload was damaged — try again.".to_string())?;
                        let have = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                        if index == 0 && have > 0 {
                            std::fs::remove_file(&path).map_err(s)?;
                        } else if index > 0 && have == 0 {
                            return Err("That upload lost a piece — start again.".into());
                        }
                        if have + bytes.len() as u64 > 200 * 1024 * 1024 {
                            let _ = std::fs::remove_file(&path);
                            return Err("Exports up to 200 MB can be brought in. Open the zip and pick just conversations.json.".into());
                        }
                        use std::io::Write;
                        std::fs::OpenOptions::new()
                            .create(true)
                            .append(true)
                            .open(&path)
                            .and_then(|mut f| f.write_all(&bytes))
                            .map_err(s)?;
                        if !last {
                            return Ok(None);
                        }
                        let all = std::fs::read(&path).map_err(s);
                        let _ = std::fs::remove_file(&path);
                        let realm = st.list().map_err(s)?.into_iter().next().ok_or("No space yet.")?;
                        st.import_claude_export(&all?, &realm.id).map(Some).map_err(s)
                    })
                    .await??,
                )
            }
            // The device's time zone: routines and the daytime window follow it.
            "set_timezone" => {
                let tz: String = arg(&a, "tz")?;
                db!(move |r: &RealmStore| -> Result<bool, kestrel_core::realms::RealmError> {
                    let changed = r.set_zone(&tz)?;
                    if changed {
                        r.reschedule_routines()?;
                    }
                    Ok(changed)
                })
            }
            "usage_month" => db!(|r: &RealmStore| r.usage_this_month()),
            // Setup is per account, not per browser: a new iPad or a password reset doesn't
            // start the setup guide over (and build everything twice).
            "onboarding_state" => db!(|r: &RealmStore| -> Result<Value, kestrel_core::realms::RealmError> {
                // "Run setup again" ("0") wins; with no answer yet, things already built count.
                let done = match r.setting("onboarding.done")?.as_deref() {
                    Some("1") => true,
                    Some("0") => false,
                    // A build that stopped partway isn't set up yet: the guide offers "Keep going".
                    _ => (!r.routines(None)?.is_empty() || !r.apps()?.is_empty()) && !r.build_paused()?,
                };
                Ok(json!({ "done": done }))
            }),
            "onboarding_set" => {
                let done: bool = arg(&a, "done")?;
                db!(move |r: &RealmStore| r.set_setting("onboarding.done", if done { "1" } else { "0" }))
            }
            "chat_live" => {
                let live = self.live.lock().unwrap_or_else(|p| p.into_inner()).clone();
                let waiting: Vec<Value> =
                    self.waiting.lock().unwrap_or_else(|p| p.into_inner()).values().cloned().collect();
                to_value(
                    live.into_iter()
                        .map(|(id, (realm, text))| {
                            let approvals: Vec<&Value> =
                                waiting.iter().filter(|w| w["requestId"] == json!(id)).collect();
                            json!({ "requestId": id, "realmId": realm, "text": text, "approvals": approvals })
                        })
                        .collect::<Vec<_>>(),
                )
            }
            "initiative_status" => {
                let mut st = blocking({
                    let r = r.clone();
                    move || r.initiative_status(true)
                })
                .await?
                .map_err(s)?;
                st.running |= self.initiative_busy.load(std::sync::atomic::Ordering::SeqCst);
                to_value(st)
            }
            "initiative_set" => {
                let on: bool = arg(&a, "enabled")?;
                db!(move |r: &RealmStore| r.set_initiative(on))
            }
            "initiative_resolve" => {
                let id: i64 = arg(&a, "id")?;
                let text: String = arg(&a, "text")?;
                db!(move |r: &RealmStore| r.resolve_need(id, &text))
            }
            "initiative_run_now" => {
                let rr = r.clone();
                blocking(move || rr.initiative_soon()).await?.map_err(s)?;
                self.initiative();
                Ok(Value::Null)
            }
            "connector_token" => {
                let rotate: bool = arg(&a, "rotate").unwrap_or(false);
                to_value(self.connector_token(rotate)?)
            }

            // ── Calendars (private iCal links) ───────────────────────────
            "calendar_list" => {
                let st = self.store.clone();
                to_value(blocking(move || kestrel_core::calendar::feeds(&st)).await?)
            }
            "calendar_add" => {
                let (name, url): (String, String) = (arg(&a, "name")?, arg(&a, "url")?);
                to_value(kestrel_core::calendar::add(&self.vault, &self.store, &name, &url).await?)
            }
            "calendar_remove" => {
                let name: String = arg(&a, "name")?;
                let (v, st) = (self.vault.clone(), self.store.clone());
                to_value(blocking(move || kestrel_core::calendar::remove(&v, &st, &name)).await??)
            }
            "calendar_events" => {
                let (from, to): (i64, i64) = (arg(&a, "from")?, arg(&a, "to")?);
                to_value(kestrel_core::calendar::events(&self.vault, &self.store, from, to).await)
            }

            // ── Email triggers ───────────────────────────────────────────
            "mail_status" => {
                let (v, st) = (self.vault.clone(), self.store.clone());
                to_value(blocking(move || kestrel_core::mail::status(&v, &st)).await?)
            }
            "mail_connect" => {
                let (email, password, host): (String, String, Option<String>) =
                    (arg(&a, "email")?, arg(&a, "password")?, arg(&a, "host").unwrap_or(None));
                to_value(
                    kestrel_core::mail::connect(&self.vault, &self.store, &email, &password, host.as_deref())
                        .await?,
                )
            }
            "mail_disconnect" => {
                let (v, st) = (self.vault.clone(), self.store.clone());
                to_value(blocking(move || kestrel_core::mail::disconnect(&v, &st)).await??)
            }

            // ── Email sending and Stripe (secrets stay in the vault) ─────
            "mail_send_status" => {
                let v = self.vault.clone();
                to_value(blocking(move || kestrel_core::smtp::status(&v)).await?)
            }
            "mail_send_connect" => {
                let (address, password): (String, String) = (arg(&a, "address")?, arg(&a, "password")?);
                let host: Option<String> = arg(&a, "host").unwrap_or(None);
                let port: Option<u16> = arg(&a, "port").unwrap_or(None);
                to_value(
                    kestrel_core::smtp::connect(&self.vault, &address, &password, host.as_deref(), port)
                        .await?,
                )
            }
            "mail_send_disconnect" => {
                let v = self.vault.clone();
                to_value(blocking(move || kestrel_core::smtp::disconnect(&v)).await??)
            }
            "stripe_status" => {
                let v = self.vault.clone();
                to_value(blocking(move || kestrel_core::payments::status(&v)).await?)
            }
            "stripe_connect" => {
                let key: String = arg(&a, "key")?;
                to_value(kestrel_core::payments::connect(&self.vault, &key).await?)
            }
            "stripe_disconnect" => {
                let v = self.vault.clone();
                to_value(blocking(move || kestrel_core::payments::disconnect(&v)).await??)
            }

            // ── Routines ─────────────────────────────────────────────────
            "routine_list" => {
                let id: Option<String> = arg(&a, "realmId")?;
                db!(move |r: &RealmStore| r.routines(id.as_deref()))
            }
            "routine_save" => {
                let d: RoutineDraft = arg(&a, "draft")?;
                db!(move |r: &RealmStore| r.save_routine(&d))
            }
            "routine_delete" => {
                let id: String = arg(&a, "id")?;
                db!(move |r: &RealmStore| r.delete_routine(&id))
            }
            "routine_run_now" => {
                let id: String = arg(&a, "id")?;
                let rr = r.clone();
                blocking(move || rr.run_routine_soon(&id)).await?.map_err(s)?;
                let me = self.clone();
                tokio::spawn(async move {
                    me.tick().await;
                });
                Ok(Value::Null)
            }

            // ── Search, audit, seeds ─────────────────────────────────────
            "search_all" => {
                let (id, q): (String, String) = (arg(&a, "realmId")?, arg(&a, "query")?);
                let idx = self.file_index.clone();
                if let Some(i) = idx.as_ref().filter(|i| i.is_stale()) {
                    let i = i.clone();
                    std::thread::spawn(move || i.rebuild());
                }
                db!(move |r: &RealmStore| r.search_all(&id, &q, idx.as_deref()))
            }
            "audit_list" => {
                let (id, l): (Option<String>, Option<u32>) = (arg(&a, "realmId")?, arg(&a, "limit")?);
                db!(move |r: &RealmStore| r.audit_entries(id.as_deref(), l.unwrap_or(200)))
            }
            "audit_verify" => db!(|r: &RealmStore| r.verify_audit()),
            "seed_preview" => {
                let raw: String = arg(&a, "raw")?;
                let r = r.clone();
                to_value(
                    blocking(move || -> Result<_, String> { Ok(r.plan_seed(&parse_seed(&raw).map_err(s)?)) })
                        .await??,
                )
            }
            "seed_import" => {
                let raw: String = arg(&a, "raw")?;
                let r = r.clone();
                let plan = blocking(move || -> Result<_, String> {
                    r.import_seed(&parse_seed(&raw).map_err(s)?).map_err(s)
                })
                .await??;
                if !plan.widgets.is_empty() {
                    self.emit("kestrel:widgets", ());
                }
                if !plan.apps.is_empty() {
                    self.emit("kestrel:apps", json!({ "open": false }));
                }
                to_value(plan)
            }
            "seed_export" => self.seed_export(&a).await,

            // ── MCP servers (owner only: they're programs on the server) ─
            "mcp_list" => {
                if self.mcp.is_none() {
                    return Ok(json!([]));
                }
                let configs = db!(|r: &RealmStore| r.mcp_servers());
                let configs: Vec<McpServerConfig> = serde_json::from_value(configs?).map_err(s)?;
                let live = self.mcp.as_ref().map(|m| m.statuses()).unwrap_or_default();
                let out: Vec<Value> = configs
                    .into_iter()
                    .map(|c| {
                        let env_present = self.vault.mcp_env_present(&c.name, &c.env_keys);
                        let status = live.iter().find(|st| st.config.name == c.name).cloned().unwrap_or(McpServerStatus {
                            config: c,
                            state: "off".into(),
                            error: None,
                            server_name: None,
                            tools: vec![],
                        });
                        let mut v = serde_json::to_value(status).unwrap_or(Value::Null);
                        v["envPresent"] = json!(env_present);
                        v
                    })
                    .collect();
                Ok(Value::Array(out))
            }
            "mcp_save" => {
                let config: McpServerConfig = arg(&a, "config")?;
                if !self.owner && config.url.trim().is_empty() {
                    return Err(LOCAL_CONNECTOR_OWNER_ONLY.into());
                }
                let env: std::collections::BTreeMap<String, String> = arg(&a, "env")?;
                let (r, v, c) = (r.clone(), self.vault.clone(), config.clone());
                blocking(move || -> Result<(), String> {
                    r.save_mcp_server(&c).map_err(s)?;
                    for (k, val) in env {
                        let val = zeroize::Zeroizing::new(val);
                        if !val.is_empty() && c.env_keys.contains(&k) {
                            v.set_mcp_env(&c.name, &k, &val).map_err(s)?;
                        }
                    }
                    Ok(())
                })
                .await??;
                to_value(self.connect_mcp(config).await)
            }
            "mcp_remove" => {
                let name: String = arg(&a, "name")?;
                if let Some(m) = &self.mcp {
                    m.disconnect(&name);
                }
                let (r, v) = (r.clone(), self.vault.clone());
                to_value(
                    blocking(move || {
                        if let Ok(list) = r.mcp_servers() {
                            if let Some(c) = list.iter().find(|c| c.name == name) {
                                v.clear_mcp_env(&c.name, &c.env_keys);
                                v.clear_oauth(&format!("tokens.{}", c.name));
                            }
                        }
                        r.delete_mcp_server(&name)
                    })
                    .await?
                    .map_err(s)?,
                )
            }
            "connector_catalog" => Ok(json!({
                "entries": kestrel_core::catalog::CATALOG,
                "indirect": kestrel_core::catalog::INDIRECT,
            })),
            // One step from the catalog: save it, keep the key (if any) in the vault, connect.
            // A sign-in connector comes back with the page to open.
            "connector_add" => {
                let (id, key): (String, Option<String>) = (arg(&a, "id")?, arg(&a, "key")?);
                self.add_connector(&id, key).await
            }
            "openrouter_signin" => to_value(self.openrouter_start().await?),
            "mcp_oauth_start" => {
                let name: String = arg(&a, "name")?;
                to_value(self.oauth_start(&name).await?)
            }
            "mcp_reconnect" => {
                let name: String = arg(&a, "name")?;
                let cfg = r
                    .mcp_servers()
                    .map_err(s)?
                    .into_iter()
                    .find(|c| c.name == name)
                    .ok_or("That server isn't configured.")?;
                to_value(self.connect_mcp(cfg).await)
            }

            // ── Not on a server, said honestly ───────────────────────────
            "ghost_status" => Ok(match &self.ghost {
                Some(g) => json!({ "browser": GhostManager::browser_path(), "active": g.active() }),
                None => json!({ "browser": null, "active": 0 }),
            }),
            "ghost_recipes" => {
                let id: String = arg(&a, "realmId")?;
                db!(move |r: &RealmStore| r.recipes(&id))
            }
            "ghost_recipe_delete" => {
                let (id, n): (String, String) = (arg(&a, "realmId")?, arg(&a, "name")?);
                db!(move |r: &RealmStore| r.delete_recipe(&id, &n))
            }
            "ghost_stop" => to_value(
                self.ghost
                    .as_ref()
                    .is_some_and(|g| g.stop(&arg::<String>(&a, "id").unwrap_or_default())),
            ),
            "ghost_run" => {
                let g = self.ghost.clone().ok_or(NO_GHOST)?;
                let (realm, name, inputs): (String, String, std::collections::HashMap<String, String>) =
                    (arg(&a, "realmId")?, arg(&a, "name")?, arg(&a, "inputs")?);
                let (rr, rid, n) = (r.clone(), realm.clone(), name.clone());
                let recipe = blocking(move || rr.recipe(&rid, &n))
                    .await?
                    .map_err(s)?
                    .ok_or_else(|| format!("No Ghost-Tab named '{name}'."))?;
                g.run_recipe(&realm, &recipe, &inputs, None).await
            }
            "ghost_browse" => {
                let g = self.ghost.clone().ok_or(NO_GHOST)?;
                g.browse(&arg::<String>(&a, "realmId")?, &arg::<String>(&a, "url")?, None)
                    .await
            }
            // A server has no screen: the window runs headless and the shell shows it
            // through ghost_remote_frame / ghost_remote_input.
            "ghost_window_open" => {
                let g = self.ghost.clone().ok_or(NO_GHOST)?;
                g.open_window(
                    &arg::<String>(&a, "realmId")?,
                    &arg::<String>(&a, "url")?,
                    arg(&a, "record")?,
                    true,
                )
                .await?;
                Ok(Value::Null)
            }
            "ghost_window_close" => {
                let g = self.ghost.clone().ok_or(NO_GHOST)?;
                to_value(g.close_window(&arg::<String>(&a, "realmId")?).await?)
            }
            "ghost_remote_frame" => {
                let g = self.ghost.clone().ok_or(NO_GHOST)?;
                to_value(g.remote_frame(&arg::<String>(&a, "realmId")?).await?)
            }
            "ghost_remote_input" => {
                let g = self.ghost.clone().ok_or(NO_GHOST)?;
                g.remote_input(&arg::<String>(&a, "realmId")?, arg(&a, "input")?)
                    .await?;
                Ok(Value::Null)
            }
            "ghost_recipe_save" => {
                let (realm, name, desc, inputs, steps): (String, String, String, Vec<String>, Vec<Step>) = (
                    arg(&a, "realmId")?,
                    arg(&a, "name")?,
                    arg(&a, "description")?,
                    arg(&a, "inputs")?,
                    arg(&a, "steps")?,
                );
                db!(move |r: &RealmStore| {
                    let props: serde_json::Map<String, Value> =
                        inputs.into_iter().map(|n| (n, json!({ "type": "string" }))).collect();
                    r.save_recipe(&realm, &name, &desc, &json!({ "type": "object", "properties": props }), &steps)
                })
            }
            "sync_status" | "sync_set_folder" | "sync_set_passphrase" | "sync_forget_passphrase" | "sync_now" => {
                Err(NO_SYNC.into())
            }
            "update_check" => Ok(Value::Null),
            "update_install" => Err(NO_UPDATE.into()),
            _ => Err(format!("Unknown command '{cmd}'.")),
        }
    }

    async fn chat_start(self: &Arc<Self>, args: ChatStartArgs) -> Res {
        if !valid_request_id(&args.request_id) {
            return Err("Invalid request id.".into());
        }
        let text = args.text.trim().to_string();
        if text.is_empty() || text.len() > 200_000 {
            return Err("Message is empty or too large.".into());
        }
        if self.streams.active() >= MAX_STREAMS {
            return Err(
                "Kestrel is already working on a few things — wait for one to finish.".into(),
            );
        }
        let agent = match args.agent_id.as_deref().filter(|x| !x.is_empty()) {
            Some(id) => Some(
                self.store
                    .team_agent(id)
                    .map_err(s)?
                    .ok_or("That agent isn't on your team anymore.")?,
            ),
            None => None,
        };
        // A bare "yes" after the setup was built must not build it all again (free models do).
        let mut built_already = false;
        // The setup interview always lands in memory, whatever the model remembers to save:
        // each real answer ("I design logos for small businesses…") is kept as said.
        if agent
            .as_ref()
            .is_some_and(|a| a.id == kestrel_core::team::SETUP_AGENT_ID)
        {
            // Their words, without the "(A file about me in Context…)" note the screen adds.
            let t = text.split("\n\n(").next().unwrap_or("").trim().to_string();
            let words = t.split_whitespace().count();
            let lower = t.to_lowercase();
            let just_yes = [
                "yes",
                "yep",
                "sure",
                "go",
                "do it",
                "build it",
                "ok",
                "okay",
                "sounds good",
            ]
            .iter()
            .any(|y| lower.trim_end_matches(['.', '!']) == *y);
            let go_ahead = [
                "build it",
                "go ahead",
                "yes,",
                "yes ",
                "sounds good",
                "do it",
                "looks good",
            ]
            .iter()
            .any(|p| lower.starts_with(p));
            // A yes to the guide's own "Build it?" is the build itself, even when something
            // (an app from the first reply) already exists. Only a yes after a finished build
            // is a repeat.
            let (st, rid) = (self.store.clone(), args.realm_id.clone());
            let asked_to_build = blocking(move || st.messages(&rid, 6))
                .await
                .ok()
                .and_then(|r| r.ok())
                // Oldest first: the last assistant message is the guide's latest reply.
                .and_then(|m| m.into_iter().rev().find(|x| x.role == "assistant"))
                .is_some_and(|m| m.content.trim_end().ends_with('?'));
            if (just_yes || (go_ahead && words <= 6))
                && !asked_to_build
                && self.store.setup_summary().is_some()
            {
                built_already = true;
            }
            if words >= 4
                && !just_yes
                && !go_ahead
                && !t.starts_with("[Kestrel")
                && kestrel_core::memory::setup_line_is_about_them(&t)
            {
                let (st, rid) = (self.store.clone(), args.realm_id.clone());
                let fact: String = format!("From setup: {t}").chars().take(600).collect();
                let _ = blocking(move || st.remember(&rid, "fact", &fact, "operator")).await;
            }
        }
        // "Remind me to … Friday": added in Rust right away, no model call (seconds → instant).
        if agent.is_none() {
            let (st, realm_id, ask, day) = (
                self.store.clone(),
                args.realm_id.clone(),
                text.clone(),
                args.local_day.clone(),
            );
            let made = blocking(move || st.quick_add_task(&realm_id, &ask, day.as_deref())).await?;
            {
                if let Some(reply) = made {
                    let (os, id) = (self.clone(), args.request_id.clone());
                    tokio::spawn(async move {
                        os.emit("kestrel:tasks", ());
                        os.emit(
                            "kestrel:token",
                            TokenEvent {
                                request_id: id,
                                delta: reply,
                                done: true,
                                usage: None,
                                error: None,
                            },
                        );
                    });
                    return Ok(Value::Null);
                }
            }
        }
        let mut args = args;
        if let Some(a) = agent
            .as_ref()
            .filter(|a| !a.provider.is_empty() && !a.model.is_empty())
        {
            args.provider = a.provider.clone();
            args.model = a.model.clone();
        }
        let agent_tools = agent.as_ref().map(|a| {
            let mut t = a.allowed_tools();
            // Already built and this is just another "yes": nothing to build again.
            if built_already {
                const BUILD: &[&str] = &[
                    "create_realm",
                    "set_appearance",
                    "create_widget",
                    "create_app",
                    "create_agent",
                    "schedule_routine",
                    "connect_service",
                    "propose_rule",
                ];
                t.retain(|x| !BUILD.contains(&x.as_str()));
            }
            t
        });
        // Auto (not for a specialist with its own model): the first step's model from the job.
        let specialist_model = agent
            .as_ref()
            .is_some_and(|a| !a.provider.is_empty() && !a.model.is_empty());
        self.refresh_trial().await;
        let auto = if args.auto && !specialist_model {
            let job = kestrel_core::router::job_for(&text);
            let auto = self.auto_for(job, &args.realm_id).await;
            if let Some((p0, m0)) = auto.as_ref().and_then(|a| a.pick(job)) {
                args.provider = p0.id().to_string();
                args.model = m0;
            }
            auto
        } else {
            None
        };
        let p = provider(&args.provider)?;
        if self.vault.is_trial(p) && args.model.contains("opus") {
            return Err("Opus needs your own Claude key (Settings → AI models). The included Claude use covers Sonnet and Haiku — pick one of those, or Auto.".into());
        }
        let v = self.vault.clone();
        let cred = blocking(move || v.credential(p))
            .await?
            .map_err(s)?
            .ok_or_else(|| GatewayError::MissingKey(p).to_string())?;
        let (rb, rid, bm) = (
            self.store.clone(),
            args.realm_id.clone(),
            args.model.clone(),
        );
        let budget_left = blocking(move || rb.budget_left(&rid, p, &bm))
            .await?
            .map_err(s)?;
        let qvec = self.semantic_query(&args.realm_id, &text).await;

        let realms = self.store.clone();
        let (realm_id, user_text) = (args.realm_id.clone(), text.clone());
        let (realm, mut messages, memory) = blocking(move || -> Result<_, String> {
            let realm = realms.get(&realm_id).map_err(s)?;
            let memory = realms
                .memory_context_with(
                    &realm_id,
                    &user_text,
                    qvec.as_ref().map(|(m, v)| (m.as_str(), v.as_slice())),
                )
                .unwrap_or(None);
            let history = realms.history(&realm_id, HISTORY_TURNS).map_err(s)?;
            realms.append_user(&realm_id, &user_text).map_err(s)?;
            Ok((realm, history, memory))
        })
        .await??;
        messages.push(ChatMessage {
            role: kestrel_core::gateway::Role::User,
            content: match memory {
                Some(m) => format!("{m}\n\n---\n\n{text}"),
                None => text,
            },
        });
        let cancel = self
            .streams
            .register(&args.request_id)
            .ok_or("That request is already streaming.")?;
        let req = ChatRequest {
            provider: p,
            model: args.model.clone(),
            system: {
                let mut sys = persona::system_prompt(Some(&realm.name), Some(&realm.system_rules));
                sys.push_str("\n\n");
                sys.push_str(&persona::today_line(args.local_day.as_deref()));
                if let Some(line) = self.store.setup_summary() {
                    sys.push('\n');
                    sys.push_str(&line);
                }
                if let Some(line) = self.store.background_line() {
                    sys.push('\n');
                    sys.push_str(&line);
                }
                if let Some(line) = self.store.open_tasks_line() {
                    sys.push('\n');
                    sys.push_str(&line);
                }
                if let Some(a) = &agent {
                    sys.push_str("\n\n");
                    sys.push_str(&a.prompt());
                    if a.id == kestrel_core::team::SETUP_AGENT_ID && built_already {
                        sys.push_str("\n\nTheir setup is already built (see \"Already set up\"). This yes is not a new build, and the build tools are off for this reply: say in one line that it's all in place and give what they can ask next. If they want something new, it's built when they ask for it by name.");
                    }
                    if a.id == kestrel_core::team::SETUP_AGENT_ID {
                        if let Some(d) = self
                            .files
                            .as_ref()
                            .and_then(|f| kestrel_core::team::context_digest(f.root()))
                        {
                            sys.push_str("\n\n");
                            sys.push_str(&d);
                        }
                    }
                }
                sys
            },
            messages,
        };
        let v = self.vault.clone();
        let secrets = blocking(move || v.secret_values()).await?;
        let autonomy = Autonomy::parse(&realm.autonomy).unwrap_or_default();
        let os = self.clone();
        let today = args
            .local_day
            .as_deref()
            .and_then(kestrel_core::tasks::day_from);
        let (id, provider_id, model) = (args.request_id, args.provider, args.model);

        os.live
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(id.clone(), (realm.id.clone(), String::new()));
        tokio::spawn(async move {
            let mut ev = WebEvents {
                os: os.clone(),
                id: id.clone(),
                pending: String::new(),
                full: String::new(),
                last: Instant::now(),
                steps: Vec::new(),
            };
            let result = if supports_tools(p) {
                let ctx = AgentCtx {
                    files: os.files.clone(),
                    memory: Some((os.store.clone(), realm.id.clone())),
                    ghost: os.ghost.clone(),
                    approvals: os.approvals.clone(),
                    autonomy,
                    unattended: false,
                    // A routine scheduled from an Auto chat runs on Auto too.
                    model: Some(if auto.is_some() {
                        ("kilo".to_string(), "auto".to_string())
                    } else {
                        (provider_id.clone(), model.clone())
                    }),
                    mcp: os.mcp.clone(),
                    tainted: Default::default(),
                    secrets,
                    budget_left,
                    allow_shell: os.owner,
                    wallet: Some(os.vault.clone()),
                    tools: agent_tools,
                    today,
                    connectors: Some(Arc::new(OsConnectors(os.clone()))),
                    auto: auto.clone(),
                };
                let r = agent::run(
                    &os.gateway,
                    p,
                    &req.model,
                    &req.system,
                    req.messages.clone(),
                    &cred,
                    &cancel,
                    &ctx,
                    &mut ev,
                )
                .await
                .map(|(_, u)| u);
                match r {
                    Err(e) if is_no_tools_error(&e) => {
                        let mut on_delta = |d: &str| ev.text(d);
                        os.gateway.stream(&req, &cred, &cancel, &mut on_delta).await
                    }
                    other => other,
                }
            } else {
                let mut on_delta = |d: &str| ev.text(d);
                os.gateway.stream(&req, &cred, &cancel, &mut on_delta).await
            };
            os.streams.finish(&id);
            let (status, err, usage) = match &result {
                Ok(u) => ("done", None, Some(*u)),
                Err(GatewayError::Cancelled) => ("stopped", None, None),
                Err(e) => ("error", Some(e.to_string()), None),
            };
            let content = ev.full.clone();
            let (store, realm_id) = (os.store.clone(), realm.id.clone());
            // Auto used more than one model: each one's tokens are counted under its own name.
            let mut usage = usage;
            let (mut provider_id, mut model) = (provider_id, model);
            if let Some(a) = &auto {
                let used = a.used.lock().unwrap_or_else(|e| e.into_inner()).clone();
                if let Some((lp, lm, _)) = used.last() {
                    provider_id = lp.id().to_string();
                    model = lm.clone();
                }
                let mut names: Vec<(&str, &str)> =
                    used.iter().map(|(p, m, _)| (p.id(), m.as_str())).collect();
                names.dedup();
                if names.len() > 1 {
                    usage = None;
                    let (st, rid) = (store.clone(), realm_id.clone());
                    let _ = tokio::task::spawn_blocking(move || {
                        for (p, m, u) in used {
                            let _ = st.record_usage(&rid, p.id(), &m, u);
                        }
                    })
                    .await;
                }
            }
            let steps: Vec<kestrel_core::realms::StoredTool> =
                ev.steps.iter().map(|(_, t)| t.clone()).collect();
            let _ = tokio::task::spawn_blocking(move || {
                let id = store.append_reply(
                    &realm_id,
                    Reply {
                        content: &content,
                        provider: &provider_id,
                        model: &model,
                        status,
                        error: err.as_deref(),
                        usage,
                    },
                )?;
                store.set_reply_tools(id, &steps)
            })
            .await;
            let tail = std::mem::take(&mut ev.pending);
            os.live
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .remove(&id);
            os.waiting
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .retain(|_, w| w["requestId"] != json!(id));
            // 80% of this space's monthly budget: say so once, before the brake.
            {
                let (st, rid) = (os.store.clone(), realm.id.clone());
                if let Ok(Some(w)) = blocking(move || st.budget_warning_once(&rid)).await {
                    os.notify("Budget almost used", &w, "budget");
                    os.emit("kestrel:tasks", ());
                }
            }
            // Nobody watching (the app is closed): tell their devices it's done.
            if !os.watched() && status != "stopped" {
                let preview: String = ev.full.chars().take(160).collect();
                os.notify(
                    if status == "error" {
                        "Kestrel hit a problem"
                    } else {
                        "Kestrel finished"
                    },
                    if preview.trim().is_empty() {
                        "Open Kestrel to see the result."
                    } else {
                        &preview
                    },
                    "turn",
                );
            }
            os.emit(
                "kestrel:token",
                TokenEvent {
                    request_id: id,
                    delta: tail,
                    done: true,
                    usage: result.as_ref().ok().copied(),
                    error: result.err().map(|e| e.to_string()),
                },
            );
        });
        Ok(Value::Null)
    }

    async fn semantic_query(&self, realm_id: &str, text: &str) -> Option<(String, Vec<f32>)> {
        let (realms, vault, rid) = (self.store.clone(), self.vault.clone(), realm_id.to_string());
        let (cfg, cred, missing) = blocking(move || {
            let cfg = realms.embed_config().ok()??;
            let cred = vault.credential(cfg.provider).ok()??;
            let missing = realms.unembedded(&rid, &cfg.model, 32).unwrap_or_default();
            Some((cfg, cred, missing))
        })
        .await
        .ok()??;
        let mut texts: Vec<String> = vec![text.chars().take(4000).collect()];
        texts.extend(missing.iter().map(|(_, c)| c.clone()));
        let mut vecs = self
            .gateway
            .embed_within(
                cfg.provider,
                &cred,
                &cfg.model,
                &texts,
                Duration::from_secs(4),
            )
            .await?
            .into_iter();
        let q = vecs.next()?;
        let items: Vec<(i64, Vec<f32>)> = missing.into_iter().map(|(id, _)| id).zip(vecs).collect();
        if !items.is_empty() {
            let (r, model) = (self.store.clone(), cfg.model.clone());
            let _ = blocking(move || r.store_vectors(&model, &items)).await;
        }
        Some((cfg.model, q))
    }

    async fn semantic_index(&self, realm_id: String) -> Res {
        let (r, v) = (self.store.clone(), self.vault.clone());
        let (cfg, cred) = blocking(move || -> Result<_, String> {
            let cfg = r
                .embed_config()
                .map_err(s)?
                .ok_or("Turn on semantic recall first.")?;
            let cred = v
                .credential(cfg.provider)
                .map_err(s)?
                .ok_or_else(|| GatewayError::MissingKey(cfg.provider).to_string())?;
            Ok((cfg, cred))
        })
        .await??;
        for _ in 0..80 {
            let (r, rid, model) = (self.store.clone(), realm_id.clone(), cfg.model.clone());
            let batch = blocking(move || r.unembedded(&rid, &model, 64))
                .await?
                .map_err(s)?;
            if batch.is_empty() {
                break;
            }
            let texts: Vec<String> = batch.iter().map(|(_, c)| c.clone()).collect();
            let vecs = self
                .gateway
                .embed(cfg.provider, &cred, &cfg.model, &texts)
                .await
                .map_err(s)?;
            let items: Vec<(i64, Vec<f32>)> =
                batch.into_iter().map(|(id, _)| id).zip(vecs).collect();
            let (r, model) = (self.store.clone(), cfg.model.clone());
            blocking(move || r.store_vectors(&model, &items))
                .await?
                .map_err(s)?;
        }
        let r = self.store.clone();
        to_value(
            blocking(move || r.semantic_status(&realm_id))
                .await?
                .map_err(s)?,
        )
    }

    /// Export a scrubbed `.seed` into this account's Downloads folder.
    async fn seed_export(&self, a: &Value) -> Res {
        let (name, author, description, accent): (String, String, String, String) = (
            arg(a, "name")?,
            arg(a, "author")?,
            arg(a, "description")?,
            arg(a, "accent")?,
        );
        let (r, f) = (self.store.clone(), self.files()?);
        blocking(move || -> Res {
            let (seed, report) = r
                .export_seed(&name, &author, &description, &accent)
                .map_err(s)?;
            let text = serde_json::to_string_pretty(&seed).map_err(s)?;
            let dir = f.root().join("Downloads");
            let _ = std::fs::create_dir_all(&dir);
            let stem: String = seed
                .name
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                .collect::<String>()
                .trim_matches('-')
                .to_string();
            let stem = if stem.is_empty() {
                "kestrel".into()
            } else {
                stem
            };
            let mut n = 1;
            loop {
                let file = if n == 1 {
                    format!("{stem}.seed")
                } else {
                    format!("{stem}-{n}.seed")
                };
                let target = dir.join(&file);
                if !target.exists() {
                    let path = f
                        .write_new(&target.display().to_string(), &text)
                        .map_err(s)?;
                    return Ok(json!({
                        "path": path,
                        "report": report,
                        "realms": seed.realms.len(),
                        "widgets": seed.widgets.len(),
                        "recipes": seed.ghost_tab_recipes.len(),
                    }));
                }
                n += 1;
            }
        })
        .await?
    }

    /// Stop everything this account has running (sign-out of the last tab is not a stop).
    pub fn shutdown(&self) {
        self.approvals.deny_all();
        self.waiting
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clear();
        self.streams.cancel_all();
        self.routine_cancel
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .cancel();
        if let Some(p) = &self.pty {
            p.kill_all();
        }
    }
}

fn provider(id: &str) -> Result<Provider, String> {
    Provider::parse(id).ok_or_else(|| format!("Unknown provider '{id}'."))
}

/// Agents connect services through the account's own OS.
pub struct OsConnectors(pub Arc<UserOs>);

impl kestrel_core::agent::Connectors for OsConnectors {
    fn connect(
        &self,
        id: String,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<String, String>> + Send + '_>>
    {
        Box::pin(async move {
            let name = kestrel_core::catalog::entry(&id)
                .map(|e| e.name)
                .ok_or_else(|| format!("“{id}” isn't in the catalog. Ask for one of the services listed in connect_service."))?;
            match self.0.add_connector(&id, None).await {
                Ok(v) => Ok(match v.get("signIn").and_then(Value::as_str) {
                    Some(url) => format!(
                        "{name}: tap to sign in → {url}\n(It opens {name}'s own sign-in page and comes back here when done.){} [Kestrel: give them this link and end your reply here — don't start other work or rebuild anything.]",
                        if id == "zapier" { " — after signing in they choose which apps' actions Kestrel may use at mcp.zapier.com (e.g. Gmail Find Email, Shopify Find Order, Google Calendar Find Events)." } else { "" }
                    ),
                    None => {
                        let tools = v.pointer("/status/tools").and_then(Value::as_array).map(Vec::len).unwrap_or(0);
                        match v.pointer("/status/state").and_then(Value::as_str) {
                            Some("ready") => format!("{name} is connected ({tools} tools). You can use them now."),
                            _ => format!("{name} didn't connect: {}", v.pointer("/status/error").and_then(Value::as_str).unwrap_or("unknown error")),
                        }
                    }
                }),
                Err(e) if e.contains("needs its API key") => Ok(format!("{e} Tell them to paste it in Settings → Connections → {name} (never in chat).")),
                Err(e) => Err(e),
            }
        })
    }

    fn connected(&self) -> Vec<String> {
        self.0
            .mcp
            .as_ref()
            .map(|m| {
                m.statuses()
                    .into_iter()
                    .filter(|s| s.state == "ready")
                    .map(|s| s.config.name)
                    .collect()
            })
            .unwrap_or_default()
    }
}
