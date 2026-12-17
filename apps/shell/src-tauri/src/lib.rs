//! Tauri v2 host. This file only *wires* IPC commands and events to
//! `kestrel-core`; it holds no business logic of its own.
//!
//! Streaming rule: never buffer an LLM response in an `invoke` return value —
//! `chat_stream_start` returns immediately and chunks arrive as
//! `kestrel:token` events.

use kestrel_core::agent::{
    self, AgentCtx, AgentEvents, ApprovalRegistry, ApprovalRequest, ToolEvent,
};
use kestrel_core::audit::{AuditCheck, AuditEntry};
use kestrel_core::embed::{default_model, EmbedConfig, SemanticStatus};
use kestrel_core::files::{Files, Listing, Place, Preview};
use kestrel_core::forge::ForgedApp;
use kestrel_core::gateway::{ChatMessage, ChatRequest, Gateway, GatewayError, Usage};
use kestrel_core::ghost::{GhostEvent, GhostManager, Recipe, Step};
use kestrel_core::mcp::{McpHub, McpServerConfig, McpServerStatus};
use kestrel_core::memory::MemoryItem;
use kestrel_core::mutator::{Mutation, MutationDetail, Widget};
use kestrel_core::pty::PtyManager;
use kestrel_core::realms::{Realm, RealmPatch, RealmStore, Reply, StoredMessage};
use kestrel_core::risk::Autonomy;
use kestrel_core::routines::{Routine, RoutineDraft, RoutineHost};
use kestrel_core::search::{FileIndex, SearchResults};
use kestrel_core::seed::{parse_seed, ScrubReport, SeedPlan};
use kestrel_core::streams::{valid_request_id, StreamRegistry};
use kestrel_core::sync::{SyncOutcome, SyncStatus};
use kestrel_core::turn::{is_no_tools_error, supports_tools};
use kestrel_core::update::{UpdateInfo, Updater};
use kestrel_core::vault::{ProviderStatus, Vault};
use kestrel_core::{persona, BootInfo, Provider};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

struct AppState {
    vault: Arc<Vault>,
    gateway: Arc<Gateway>,
    streams: Arc<StreamRegistry>,
    pty: Arc<PtyManager>,
    realms: Arc<RealmStore>,
    files: Option<Arc<Files>>,
    approvals: Arc<ApprovalRegistry>,
    ghost: Arc<GhostManager>,
    updater: Arc<Updater>,
    mcp: Arc<McpHub>,
    /// Home-folder name index for Spotlight (built in the background).
    file_index: Option<Arc<FileIndex>>,
    /// Cancelled (and replaced) by the Kill Switch: stops every running routine.
    routine_cancel: Arc<std::sync::Mutex<kestrel_core::routines::CancellationToken>>,
    /// The last release Rust itself fetched — downloads only ever use this, never a UI-supplied URL.
    update: Arc<std::sync::Mutex<Option<UpdateInfo>>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GhostStatus {
    browser: Option<String>,
    active: usize,
}

/// Bridges agent events to the WebView: coalesced text, tool cards, approvals.
struct TauriEvents {
    app: AppHandle,
    id: String,
    pending: String,
    full: String,
    last: Instant,
    /// The reply's steps in their final state (call id → step), saved with the reply.
    steps: Vec<(String, kestrel_core::realms::StoredTool)>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct ToolEventOut {
    request_id: String,
    #[serde(flatten)]
    event: ToolEvent,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct ApprovalOut {
    request_id: String,
    #[serde(flatten)]
    request: ApprovalRequest,
}

impl TauriEvents {
    fn flush(&mut self) {
        if !self.pending.is_empty() {
            let delta = std::mem::take(&mut self.pending);
            let _ = self.app.emit(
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

impl AgentEvents for TauriEvents {
    fn text(&mut self, delta: &str) {
        self.pending.push_str(delta);
        self.full.push_str(delta);
        if self.last.elapsed() >= Duration::from_millis(33) {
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
            let _ = self.app.emit("kestrel:widgets", ());
        }
        if event.status == "done" && event.name == "set_appearance" {
            let _ = self.app.emit("kestrel:appearance", ());
        }
        if event.status == "done" && event.name == "propose_rule" {
            let _ = self.app.emit("kestrel:rules", ());
        }
        if event.status == "done"
            && matches!(
                event.name.as_str(),
                "add_task" | "complete_task" | "move_task"
            )
        {
            let _ = self.app.emit("kestrel:tasks", ());
        }
        if event.status == "done" && event.name == "create_realm" {
            let _ = self.app.emit("kestrel:realms", ());
        }
        if event.status == "done" && event.name == "create_agent" {
            let _ = self.app.emit("kestrel:team", ());
        }
        if event.status == "done"
            && matches!(
                event.name.as_str(),
                "add_to_app" | "update_app_item" | "remove_app_item" | "import_into_app"
            )
        {
            let _ = self.app.emit("kestrel:app-data", ());
        }
        if event.status == "done" && event.name == "create_app" {
            // The shell opens the most recently forged app.
            let _ = self
                .app
                .emit("kestrel:apps", serde_json::json!({ "open": true }));
        }
        let _ = self.app.emit(
            "kestrel:tool",
            ToolEventOut {
                request_id: self.id.clone(),
                event,
            },
        );
    }
    fn approval(&mut self, request: ApprovalRequest) {
        self.flush();
        let _ = self.app.emit(
            "kestrel:approval",
            ApprovalOut {
                request_id: self.id.clone(),
                request,
            },
        );
    }
}

impl AppState {
    fn files(&self) -> Result<Arc<Files>, String> {
        self.files
            .clone()
            .ok_or_else(|| "No home folder is available on this system.".to_string())
    }
}

#[derive(Serialize, Clone)]
struct PtyOutput {
    id: u32,
    data: String,
}

#[derive(Serialize, Clone)]
struct PtyExit {
    id: u32,
    code: Option<u32>,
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
struct SetKeyResult {
    ok: bool,
    masked: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct KillResult {
    streams_cancelled: usize,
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
}

const HISTORY_TURNS: u32 = 40;

fn provider(id: &str) -> Result<Provider, String> {
    Provider::parse(id).ok_or_else(|| format!("Unknown provider '{id}'."))
}

/// Keychain calls can block on D-Bus / Security.framework; keep them off the async runtime.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| format!("internal error: {e}"))
}

#[tauri::command]
fn kestrel_boot_info() -> BootInfo {
    kestrel_core::boot_info()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SyncInfo {
    #[serde(flatten)]
    status: SyncStatus,
    has_passphrase: bool,
}

static SYNC_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// One sync round (shared by "Sync now" and the background timer).
fn run_sync(realms: &RealmStore, vault: &Vault) -> Result<SyncOutcome, String> {
    let _one_at_a_time = SYNC_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let folder = realms
        .sync_folder()
        .map_err(|e| e.to_string())?
        .ok_or("Choose a sync folder first.")?;
    let pass = vault
        .sync_passphrase()
        .map_err(|e| e.to_string())?
        .ok_or("Set a sync passphrase first.")?;
    realms
        .sync_folder_now(std::path::Path::new(&folder), &pass)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn sync_status(state: State<'_, AppState>) -> Result<SyncInfo, String> {
    let r = state.realms.clone();
    let v = state.vault.clone();
    blocking(move || {
        Ok(SyncInfo {
            status: r.sync_status().map_err(|e| e.to_string())?,
            has_passphrase: v.sync_passphrase().map_err(|e| e.to_string())?.is_some(),
        })
    })
    .await?
}

/// Folder must be inside the home folder (any synced folder: iCloud Drive, Dropbox, Syncthing…).
#[tauri::command]
async fn sync_set_folder(state: State<'_, AppState>, folder: Option<String>) -> Result<(), String> {
    let r = state.realms.clone();
    let f = state.files()?;
    blocking(move || match folder {
        Some(p) => {
            let abs = f.resolve_existing(&p).map_err(|e| e.to_string())?;
            if !abs.is_dir() {
                return Err(format!("{} isn't a folder.", abs.display()));
            }
            r.set_sync_folder(Some(&abs.display().to_string()))
                .map_err(|e| e.to_string())
        }
        None => r.set_sync_folder(None).map_err(|e| e.to_string()),
    })
    .await?
}

#[tauri::command]
async fn sync_set_passphrase(state: State<'_, AppState>, passphrase: String) -> Result<(), String> {
    let v = state.vault.clone();
    blocking(move || {
        let p = zeroize::Zeroizing::new(passphrase);
        v.set_sync_passphrase(&p)
    })
    .await?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn sync_forget_passphrase(state: State<'_, AppState>) -> Result<(), String> {
    let v = state.vault.clone();
    blocking(move || v.clear_sync_passphrase())
        .await?
        .map_err(|e| e.to_string())
}

fn cloud_cache(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    Ok(app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("cloud-sync"))
}

/// One Kestrel Cloud round, then tell the shell what changed.
async fn run_cloud_sync(
    app: &AppHandle,
    realms: Arc<RealmStore>,
    vault: Arc<Vault>,
) -> Result<SyncOutcome, String> {
    let link = {
        let v = vault.clone();
        blocking(move || v.cloud_link())
            .await?
            .map_err(|e| e.to_string())?
    }
    .ok_or("Connect to Kestrel Cloud first.")?;
    let out = kestrel_core::cloud::sync_now(&link, realms, &cloud_cache(app)?).await?;
    let _ = app.emit("kestrel:sync", &out);
    if out.merged.widgets > 0 || out.merged.deleted > 0 {
        let _ = app.emit("kestrel:widgets", ());
    }
    if out.merged.apps > 0 || out.merged.deleted > 0 {
        let _ = app.emit("kestrel:apps", serde_json::json!({ "open": false }));
    }
    Ok(out)
}

#[tauri::command]
async fn cloud_status(
    state: State<'_, AppState>,
) -> Result<kestrel_core::cloud::CloudStatus, String> {
    let v = state.vault.clone();
    blocking(move || v.cloud_status()).await
}

/// Sign in to the operator's Kestrel server and do a first sync round.
#[tauri::command]
async fn cloud_connect(
    app: AppHandle,
    state: State<'_, AppState>,
    url: String,
    username: String,
    password: String,
) -> Result<SyncOutcome, String> {
    let password = zeroize::Zeroizing::new(password);
    let link = kestrel_core::cloud::connect(&url, &username, &password).await?;
    let v = state.vault.clone();
    blocking(move || v.set_cloud_link(&link))
        .await?
        .map_err(|e| e.to_string())?;
    run_cloud_sync(&app, state.realms.clone(), state.vault.clone()).await
}

#[tauri::command]
async fn cloud_sync_now(app: AppHandle, state: State<'_, AppState>) -> Result<SyncOutcome, String> {
    run_cloud_sync(&app, state.realms.clone(), state.vault.clone()).await
}

#[tauri::command]
async fn cloud_disconnect(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let v = state.vault.clone();
    blocking(move || v.clear_cloud_link())
        .await?
        .map_err(|e| e.to_string())?;
    if let Ok(dir) = cloud_cache(&app) {
        let _ = std::fs::remove_dir_all(dir);
    }
    Ok(())
}

#[tauri::command]
async fn sync_now(app: AppHandle, state: State<'_, AppState>) -> Result<SyncOutcome, String> {
    let r = state.realms.clone();
    let v = state.vault.clone();
    let out = blocking(move || run_sync(&r, &v)).await??;
    let _ = app.emit("kestrel:sync", &out);
    if out.merged.widgets > 0 || out.merged.deleted > 0 {
        let _ = app.emit("kestrel:widgets", ());
    }
    if out.merged.apps > 0 || out.merged.deleted > 0 {
        let _ = app.emit("kestrel:apps", serde_json::json!({ "open": false }));
    }
    Ok(out)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct McpEntry {
    #[serde(flatten)]
    status: McpServerStatus,
    /// Which env variables have a value in the keychain (values never cross IPC).
    env_present: Vec<String>,
}

async fn connect_mcp(state: &AppState, cfg: McpServerConfig) -> McpServerStatus {
    let v = state.vault.clone();
    let (name, keys) = (cfg.name.clone(), cfg.env_keys.clone());
    let env = blocking(move || v.mcp_env(&name, &keys).unwrap_or_default())
        .await
        .unwrap_or_default();
    state.mcp.connect(cfg, env).await
}

#[tauri::command]
async fn mcp_list(state: State<'_, AppState>) -> Result<Vec<McpEntry>, String> {
    let r = state.realms.clone();
    let configs = blocking(move || r.mcp_servers())
        .await?
        .map_err(|e| e.to_string())?;
    let live = state.mcp.statuses();
    Ok(configs
        .into_iter()
        .map(|c| {
            let env_present = state.vault.mcp_env_present(&c.name, &c.env_keys);
            let status = live
                .iter()
                .find(|s| s.config.name == c.name)
                .cloned()
                .unwrap_or(McpServerStatus {
                    config: c,
                    state: "off".into(),
                    error: None,
                    server_name: None,
                    tools: vec![],
                });
            McpEntry {
                status,
                env_present,
            }
        })
        .collect())
}

/// Save a server and (re)connect it. `env` values go straight to the keychain;
/// an empty value keeps what's stored.
#[tauri::command]
async fn mcp_save(
    state: State<'_, AppState>,
    config: McpServerConfig,
    env: std::collections::BTreeMap<String, String>,
) -> Result<McpServerStatus, String> {
    let (r, v, c) = (state.realms.clone(), state.vault.clone(), config.clone());
    blocking(move || -> Result<(), String> {
        r.save_mcp_server(&c).map_err(|e| e.to_string())?;
        for (k, val) in env {
            let val = zeroize::Zeroizing::new(val);
            if !val.is_empty() && c.env_keys.contains(&k) {
                v.set_mcp_env(&c.name, &k, &val)
                    .map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    })
    .await??;
    Ok(connect_mcp(&state, config).await)
}

#[tauri::command]
async fn usage_month(
    state: State<'_, AppState>,
) -> Result<Vec<kestrel_core::budget::ModelUsage>, String> {
    let r = state.realms.clone();
    blocking(move || r.usage_this_month())
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn connector_catalog() -> serde_json::Value {
    serde_json::json!({
        "entries": kestrel_core::catalog::CATALOG,
        "indirect": kestrel_core::catalog::INDIRECT,
    })
}

/// One step from the catalog. Sign-in (OAuth) connectors need a public address to come
/// back to, which the desktop app doesn't have: those are added from Kestrel on a server.
#[tauri::command]
async fn connector_add(
    state: State<'_, AppState>,
    id: String,
    key: Option<String>,
) -> Result<serde_json::Value, String> {
    let entry = kestrel_core::catalog::entry(&id).ok_or("That connector isn't in the catalog.")?;
    if entry.auth == "oauth" {
        return Err(format!(
            "{} signs in through a web page that comes back to Kestrel's public address. Add it from Kestrel in your browser (your server), or connect it through Zapier.",
            entry.name
        ));
    }
    if entry.auth == "bearer" && key.as_deref().is_none_or(|k| k.trim().is_empty()) {
        return Err(format!(
            "{} needs its API key: {}",
            entry.name, entry.key_help
        ));
    }
    let cfg = kestrel_core::catalog::config_for(entry);
    let (r, v, c) = (state.realms.clone(), state.vault.clone(), cfg.clone());
    blocking(move || -> Result<(), String> {
        r.save_mcp_server(&c).map_err(|e| e.to_string())?;
        if let (Some(k), Some(name)) = (key.filter(|k| !k.trim().is_empty()), c.env_keys.first()) {
            v.set_mcp_env(&c.name, name, k.trim())
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    })
    .await??;
    let st = connect_mcp(&state, cfg).await;
    Ok(serde_json::json!({ "status": st }))
}

#[tauri::command]
async fn mcp_remove(state: State<'_, AppState>, name: String) -> Result<bool, String> {
    state.mcp.disconnect(&name);
    let (r, v) = (state.realms.clone(), state.vault.clone());
    blocking(move || {
        if let Ok(list) = r.mcp_servers() {
            if let Some(c) = list.iter().find(|c| c.name == name) {
                v.clear_mcp_env(&c.name, &c.env_keys);
            }
        }
        r.delete_mcp_server(&name)
    })
    .await?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn mcp_reconnect(
    state: State<'_, AppState>,
    name: String,
) -> Result<McpServerStatus, String> {
    let r = state.realms.clone();
    let cfg = blocking(move || r.mcp_servers())
        .await?
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|c| c.name == name)
        .ok_or("That server isn't configured.")?;
    Ok(connect_mcp(&state, cfg).await)
}

fn dirs_home() -> Option<std::path::PathBuf> {
    Files::home().ok().map(|f| f.root().to_path_buf())
}

#[tauri::command]
async fn audit_list(
    state: State<'_, AppState>,
    realm_id: Option<String>,
    limit: Option<u32>,
) -> Result<Vec<AuditEntry>, String> {
    let r = state.realms.clone();
    blocking(move || r.audit_entries(realm_id.as_deref(), limit.unwrap_or(200)))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn audit_verify(state: State<'_, AppState>) -> Result<AuditCheck, String> {
    let r = state.realms.clone();
    blocking(move || r.verify_audit())
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn realm_budget(
    state: State<'_, AppState>,
    realm_id: String,
) -> Result<kestrel_core::budget::BudgetStatus, String> {
    let r = state.realms.clone();
    blocking(move || r.budget_status(&realm_id))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn realm_budget_set(
    state: State<'_, AppState>,
    realm_id: String,
    monthly_tokens: i64,
) -> Result<(), String> {
    let r = state.realms.clone();
    blocking(move || r.set_token_budget(&realm_id, monthly_tokens))
        .await?
        .map_err(|e| e.to_string())
}

/// Spotlight: files by name (home), plus this realm's chats and memory.
#[tauri::command]
async fn search_all(
    state: State<'_, AppState>,
    realm_id: String,
    query: String,
) -> Result<SearchResults, String> {
    let idx = state.file_index.clone();
    if let Some(i) = idx.as_ref().filter(|i| i.is_stale()) {
        let i = i.clone();
        std::thread::spawn(move || i.rebuild());
    }
    let r = state.realms.clone();
    blocking(move || r.search_all(&realm_id, &query, idx.as_deref()))
        .await?
        .map_err(|e| e.to_string())
}

fn routine_host(state: &AppState) -> RoutineHost {
    RoutineHost {
        store: state.realms.clone(),
        vault: state.vault.clone(),
        gateway: state.gateway.clone(),
        ghost: Some(state.ghost.clone()),
        files: state.files.clone(),
        mcp: Some(state.mcp.clone()),
        allow_shell: true,
        cancel: state
            .routine_cancel
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone(),
    }
}

/// Run this computer's due routines and report each finished run.
async fn run_desktop_routines(app: &AppHandle) {
    let host = routine_host(&app.state::<AppState>());
    for run in host.tick("desktop").await {
        let _ = app.emit("kestrel:routine", &run);
    }
}

#[tauri::command]
async fn routine_list(
    state: State<'_, AppState>,
    realm_id: Option<String>,
) -> Result<Vec<Routine>, String> {
    let r = state.realms.clone();
    blocking(move || r.routines(realm_id.as_deref()))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn calendar_list(
    state: State<'_, AppState>,
) -> Result<Vec<kestrel_core::calendar::Feed>, String> {
    let st = state.realms.clone();
    blocking(move || kestrel_core::calendar::feeds(&st)).await
}

#[tauri::command]
async fn calendar_add(
    state: State<'_, AppState>,
    name: String,
    url: String,
) -> Result<Vec<kestrel_core::calendar::Feed>, String> {
    kestrel_core::calendar::add(&state.vault, &state.realms, &name, &url).await
}

#[tauri::command]
async fn calendar_remove(
    state: State<'_, AppState>,
    name: String,
) -> Result<Vec<kestrel_core::calendar::Feed>, String> {
    let (v, st) = (state.vault.clone(), state.realms.clone());
    blocking(move || kestrel_core::calendar::remove(&v, &st, &name)).await?
}

#[tauri::command]
async fn calendar_events(
    state: State<'_, AppState>,
    from: i64,
    to: i64,
) -> Result<kestrel_core::calendar::Events, String> {
    Ok(kestrel_core::calendar::events(&state.vault, &state.realms, from, to).await)
}

#[tauri::command]
async fn mail_status(state: State<'_, AppState>) -> Result<kestrel_core::mail::MailStatus, String> {
    let (v, st) = (state.vault.clone(), state.realms.clone());
    blocking(move || kestrel_core::mail::status(&v, &st)).await
}

#[tauri::command]
async fn mail_connect(
    state: State<'_, AppState>,
    email: String,
    password: String,
    host: Option<String>,
) -> Result<kestrel_core::mail::MailStatus, String> {
    kestrel_core::mail::connect(
        &state.vault,
        &state.realms,
        &email,
        &password,
        host.as_deref(),
    )
    .await
}

#[tauri::command]
async fn mail_disconnect(state: State<'_, AppState>) -> Result<(), String> {
    let (v, st) = (state.vault.clone(), state.realms.clone());
    blocking(move || kestrel_core::mail::disconnect(&v, &st)).await?
}

#[tauri::command]
async fn mail_send_status(
    state: State<'_, AppState>,
) -> Result<kestrel_core::smtp::SendingStatus, String> {
    let v = state.vault.clone();
    blocking(move || kestrel_core::smtp::status(&v)).await
}

#[tauri::command]
async fn mail_send_connect(
    state: State<'_, AppState>,
    address: String,
    password: String,
    host: Option<String>,
    port: Option<u16>,
) -> Result<kestrel_core::smtp::SendingStatus, String> {
    kestrel_core::smtp::connect(&state.vault, &address, &password, host.as_deref(), port).await
}

#[tauri::command]
async fn mail_send_disconnect(state: State<'_, AppState>) -> Result<(), String> {
    let v = state.vault.clone();
    blocking(move || kestrel_core::smtp::disconnect(&v)).await?
}

#[tauri::command]
async fn stripe_status(
    state: State<'_, AppState>,
) -> Result<kestrel_core::payments::StripeStatus, String> {
    let v = state.vault.clone();
    blocking(move || kestrel_core::payments::status(&v)).await
}

#[tauri::command]
async fn stripe_connect(
    state: State<'_, AppState>,
    key: String,
) -> Result<kestrel_core::payments::StripeStatus, String> {
    kestrel_core::payments::connect(&state.vault, &key).await
}

#[tauri::command]
async fn stripe_disconnect(state: State<'_, AppState>) -> Result<(), String> {
    let v = state.vault.clone();
    blocking(move || kestrel_core::payments::disconnect(&v)).await?
}

#[tauri::command]
async fn routine_save(state: State<'_, AppState>, draft: RoutineDraft) -> Result<Routine, String> {
    let r = state.realms.clone();
    blocking(move || r.save_routine(&draft))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn routine_delete(state: State<'_, AppState>, id: String) -> Result<bool, String> {
    let r = state.realms.clone();
    blocking(move || r.delete_routine(&id))
        .await?
        .map_err(|e| e.to_string())
}

/// Desktop routines start right away; Metal ones are flagged due and synced to the runner.
#[tauri::command]
async fn routine_run_now(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    let r = state.realms.clone();
    let rid = id.clone();
    let routine = blocking(move || -> Result<Routine, String> {
        r.run_routine_soon(&rid).map_err(|e| e.to_string())?;
        r.routine(&rid)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "That routine is gone.".to_string())
    })
    .await??;
    if routine.runner == "desktop" {
        tauri::async_runtime::spawn(async move { run_desktop_routines(&app).await });
    } else {
        let (r, v) = (state.realms.clone(), state.vault.clone());
        let synced = blocking(move || run_sync(&r, &v)).await?;
        if let Err(e) = synced {
            return Err(format!(
                "Queued for Metal, but couldn't sync to the runner yet: {e}"
            ));
        }
    }
    Ok(())
}

/// Ask GitHub Releases for the newest Kestrel. `None` = nothing published yet.
#[tauri::command]
async fn update_check(state: State<'_, AppState>) -> Result<Option<UpdateInfo>, String> {
    let info = state
        .updater
        .check(env!("CARGO_PKG_VERSION"))
        .await
        .map_err(|e| e.to_string())?;
    *state.update.lock().unwrap_or_else(|p| p.into_inner()) = info.clone();
    Ok(info)
}

/// Download the installer for the release found by `update_check`, verify it
/// against SHA256SUMS, then hand it to the OS (opens the .dmg/.exe/.msi, or
/// reveals the AppImage). Returns the verified file's path.
#[tauri::command]
async fn update_install(state: State<'_, AppState>) -> Result<String, String> {
    let info = state
        .update
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone()
        .ok_or("Check for updates first.")?;
    if !info.newer {
        return Err("You're already on the newest version.".into());
    }
    let dir = state
        .files
        .as_ref()
        .map(|f| f.root().join("Downloads"))
        .filter(|d| d.is_dir())
        .unwrap_or_else(std::env::temp_dir);
    let path = state
        .updater
        .download_verified(&info, &dir)
        .await
        .map_err(|e| e.to_string())?;
    let shown = path.display().to_string();
    blocking(move || kestrel_core::update::hand_to_os(&path))
        .await?
        .map_err(|e| e.to_string())?;
    Ok(shown)
}

#[tauri::command]
async fn vault_status(state: State<'_, AppState>) -> Result<Vec<ProviderStatus>, String> {
    let vault = state.vault.clone();
    blocking(move || vault.status()).await
}

#[tauri::command]
async fn vault_set_key(
    state: State<'_, AppState>,
    provider_id: String,
    api_key: String,
) -> Result<SetKeyResult, String> {
    let p = provider(&provider_id)?;
    let vault = state.vault.clone();
    let masked = blocking(move || {
        let key = zeroize::Zeroizing::new(api_key);
        vault.set(p, &key)
    })
    .await?
    .map_err(|e| e.to_string())?;
    Ok(SetKeyResult { ok: true, masked })
}

#[tauri::command]
async fn vault_delete_key(state: State<'_, AppState>, provider_id: String) -> Result<(), String> {
    let p = provider(&provider_id)?;
    let vault = state.vault.clone();
    blocking(move || vault.delete(p))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn gateway_list_models(
    state: State<'_, AppState>,
    provider_id: String,
) -> Result<Vec<String>, String> {
    let p = provider(&provider_id)?;
    let vault = state.vault.clone();
    let cred = blocking(move || vault.credential(p))
        .await?
        .map_err(|e| e.to_string())?
        .ok_or_else(|| GatewayError::MissingKey(p).to_string())?;
    state
        .gateway
        .list_models(p, &cred)
        .await
        .map_err(|e| e.to_string())
}

/// Embed `text` with the operator's chosen embedder, backfilling up to 32
/// unindexed memories of this realm in the same call. Never blocks a chat for
/// long and never fails one: any problem means FTS5-only recall.
async fn semantic_query(
    state: &State<'_, AppState>,
    realm_id: &str,
    text: &str,
) -> Option<(String, Vec<f32>)> {
    let realms = state.realms.clone();
    let vault = state.vault.clone();
    let rid = realm_id.to_string();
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
    let gw = state.gateway.clone();
    let mut vecs = gw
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
        let realms = state.realms.clone();
        let model = cfg.model.clone();
        let _ = blocking(move || realms.store_vectors(&model, &items)).await;
    }
    Some((cfg.model, q))
}

#[tauri::command]
async fn chat_stream_start(
    app: AppHandle,
    state: State<'_, AppState>,
    args: ChatStartArgs,
) -> Result<(), String> {
    if !valid_request_id(&args.request_id) {
        return Err("Invalid request id.".into());
    }
    let text = args.text.trim().to_string();
    if text.is_empty() || text.len() > 1_000_000 {
        return Err("Message is empty or too large.".into());
    }
    let agent = match args.agent_id.as_deref().filter(|x| !x.is_empty()) {
        Some(id) => Some(
            state
                .realms
                .team_agent(id)
                .map_err(|e| e.to_string())?
                .ok_or("That agent isn't on your team anymore.")?,
        ),
        None => None,
    };
    // "Remind me to … Friday": added in Rust right away, no model call.
    if agent.is_none() {
        let (st, realm_id, ask, day) = (
            state.realms.clone(),
            args.realm_id.clone(),
            text.clone(),
            args.local_day.clone(),
        );
        if let Some(reply) =
            blocking(move || st.quick_add_task(&realm_id, &ask, day.as_deref())).await?
        {
            let id = args.request_id.clone();
            tauri::async_runtime::spawn(async move {
                let _ = app.emit("kestrel:tasks", ());
                let _ = app.emit(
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
            return Ok(());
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
    let agent_tools = agent.as_ref().map(|a| a.allowed_tools());
    let p = provider(&args.provider)?;
    let vault = state.vault.clone();
    let cred = blocking(move || vault.credential(p))
        .await?
        .map_err(|e| e.to_string())?
        .ok_or_else(|| GatewayError::MissingKey(p).to_string())?;

    // Monthly token budget: checked in Rust before anything paid leaves the machine.
    let (rb, rid, bm) = (
        state.realms.clone(),
        args.realm_id.clone(),
        args.model.clone(),
    );
    let budget_left = blocking(move || rb.budget_left(&rid, p, &bm)).await??;

    // Semantic memory (opt-in): embed the message (and backfill a few memories) within 4s, else plain FTS5.
    let qvec = semantic_query(&state, &args.realm_id, &text).await;

    // History comes from this realm's rows only — isolation is enforced here, not in the UI.
    let realms = state.realms.clone();
    let (realm_id, user_text) = (args.realm_id.clone(), text.clone());
    let (realm, mut messages, memory) = blocking(
        move || -> Result<(Realm, Vec<ChatMessage>, Option<String>), String> {
            let realm = realms.get(&realm_id).map_err(|e| e.to_string())?;
            // Pinned + relevant memories ride along with the message (keeps the system prefix cacheable).
            let memory = realms
                .memory_context_with(
                    &realm_id,
                    &user_text,
                    qvec.as_ref().map(|(m, v)| (m.as_str(), v.as_slice())),
                )
                .unwrap_or(None);
            let history = realms
                .history(&realm_id, HISTORY_TURNS)
                .map_err(|e| e.to_string())?;
            realms
                .append_user(&realm_id, &user_text)
                .map_err(|e| e.to_string())?;
            Ok((realm, history, memory))
        },
    )
    .await??;
    messages.push(ChatMessage {
        role: kestrel_core::gateway::Role::User,
        content: match memory {
            Some(m) => format!("{m}\n\n---\n\n{text}"),
            None => text,
        },
    });

    let cancel = state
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
            if let Some(line) = state.realms.setup_summary() {
                sys.push('\n');
                sys.push_str(&line);
            }
            if let Some(line) = state.realms.background_line() {
                sys.push('\n');
                sys.push_str(&line);
            }
            if let Some(line) = state.realms.open_tasks_line() {
                sys.push('\n');
                sys.push_str(&line);
            }
            if let Some(a) = &agent {
                sys.push_str("\n\n");
                sys.push_str(&a.prompt());
            }
            sys
        },
        messages,
    };
    let gateway = state.gateway.clone();
    let streams = state.streams.clone();
    let realms = state.realms.clone();
    let today = args
        .local_day
        .as_deref()
        .and_then(kestrel_core::tasks::day_from);
    let id = args.request_id;
    let (provider_id, model) = (args.provider, args.model);

    let approvals = state.approvals.clone();
    let files = state.files.clone();
    let ghost = state.ghost.clone();
    let mcp = state.mcp.clone();
    let autonomy = Autonomy::parse(&realm.autonomy).unwrap_or_default();
    let vault_for_secrets = state.vault.clone();
    let secrets = blocking(move || vault_for_secrets.secret_values()).await?;
    let vault = state.vault.clone();

    tauri::async_runtime::spawn(async move {
        let mut ev = TauriEvents {
            app: app.clone(),
            id: id.clone(),
            pending: String::new(),
            full: String::new(),
            last: Instant::now(),
            steps: Vec::new(),
        };
        let result = if supports_tools(p) {
            let ctx = AgentCtx {
                files,
                memory: Some((realms.clone(), realm.id.clone())),
                ghost: Some(ghost.clone()),
                approvals,
                autonomy,
                unattended: false,
                model: Some((provider_id.clone(), model.clone())),
                mcp: Some(mcp.clone()),
                tainted: Default::default(),
                secrets,
                budget_left,
                allow_shell: true,
                wallet: Some(vault.clone()),
                tools: agent_tools,
                today,
                connectors: None,
                auto: None,
            };
            let r = agent::run(
                &gateway,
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
                // Local models without tool support: answer as a plain chat instead of failing.
                Err(e) if is_no_tools_error(&e) => {
                    let mut on_delta = |d: &str| ev.text(d);
                    gateway.stream(&req, &cred, &cancel, &mut on_delta).await
                }
                other => other,
            }
        } else {
            let mut on_delta = |d: &str| ev.text(d);
            gateway.stream(&req, &cred, &cancel, &mut on_delta).await
        };
        // Offline mode: the cloud model was unreachable before saying anything →
        // answer with the local model instead, and say so.
        let (mut provider_id, mut model) = (provider_id, model);
        let result = match result {
            Err(GatewayError::Network { .. })
                if p != Provider::Ollama && ev.full.is_empty() && !cancel.is_cancelled() =>
            {
                let local = match vault.credential(Provider::Ollama) {
                    Ok(Some(c)) => gateway.local_model(&c).await.map(|m| (c, m)),
                    _ => None,
                };
                match local {
                    Some((lcred, lmodel)) => {
                        ev.text(&format!(
                            "_Offline — {p} couldn't be reached, so your local model **{lmodel}** answered. Nothing left this machine._\n\n"
                        ));
                        let local_req = ChatRequest {
                            provider: Provider::Ollama,
                            model: lmodel.clone(),
                            ..req.clone()
                        };
                        let mut on_delta = |d: &str| ev.text(d);
                        let r = gateway
                            .stream(&local_req, &lcred, &cancel, &mut on_delta)
                            .await;
                        provider_id = "ollama".into();
                        model = lmodel;
                        r
                    }
                    None => result,
                }
            }
            other => other,
        };
        streams.finish(&id);
        let (status, err, usage) = match &result {
            Ok(u) => ("done", None, Some(*u)),
            Err(GatewayError::Cancelled) => ("stopped", None, None),
            Err(e) => ("error", Some(e.to_string()), None),
        };
        let content = ev.full.clone();
        let realm_id = realm.id.clone();
        let steps: Vec<kestrel_core::realms::StoredTool> =
            ev.steps.iter().map(|(_, t)| t.clone()).collect();
        let _ = tauri::async_runtime::spawn_blocking(move || {
            let id = realms.append_reply(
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
            realms.set_reply_tools(id, &steps)
        })
        .await;
        let tail = std::mem::take(&mut ev.pending);
        let _ = app.emit(
            "kestrel:token",
            TokenEvent {
                request_id: id.clone(),
                delta: tail,
                done: true,
                usage: result.as_ref().ok().copied(),
                error: result.err().map(|e| e.to_string()),
            },
        );
    });
    Ok(())
}

#[tauri::command]
fn approval_respond(state: State<'_, AppState>, approval_id: String, allow: bool) -> bool {
    state.approvals.respond(&approval_id, allow)
}

#[tauri::command]
async fn files_places(state: State<'_, AppState>) -> Result<Vec<Place>, String> {
    let f = state.files()?;
    blocking(move || f.places()).await
}

#[tauri::command]
async fn files_list(state: State<'_, AppState>, path: String) -> Result<Listing, String> {
    let f = state.files()?;
    blocking(move || f.list(&path))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn files_preview(state: State<'_, AppState>, path: String) -> Result<Preview, String> {
    let f = state.files()?;
    blocking(move || f.preview(&path))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn initiative_status(
    state: State<'_, AppState>,
) -> Result<kestrel_core::initiative::InitiativeStatus, String> {
    let r = state.realms.clone();
    blocking(move || r.initiative_status(false))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn initiative_set(state: State<'_, AppState>, enabled: bool) -> Result<(), String> {
    let r = state.realms.clone();
    blocking(move || r.set_initiative(enabled))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn initiative_resolve(
    state: State<'_, AppState>,
    id: i64,
    text: String,
) -> Result<(), String> {
    let r = state.realms.clone();
    blocking(move || r.resolve_need(id, &text))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn initiative_run_now() -> Result<(), String> {
    Err("On the desktop app, Kestrel works on its own from your Kestrel server (kestrel-runner --serve). The desktop runner ships in sprint 13.".into())
}

#[tauri::command]
async fn claude_import(
    state: State<'_, AppState>,
    data_base64: String,
) -> Result<kestrel_core::chats_import::ImportSummary, String> {
    let r = state.realms.clone();
    blocking(move || r.import_claude_export_base64(&data_base64))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn files_upload(
    state: State<'_, AppState>,
    folder: Option<String>,
    name: String,
    data_base64: String,
) -> Result<String, String> {
    let f = state.files()?;
    let folder = folder.unwrap_or_else(|| "Context".into());
    blocking(move || f.upload_base64(&folder, &name, &data_base64))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn wallet_breached(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let v = state.vault.clone();
    let hashes = blocking(move || v.wallet_breach_hashes())
        .await?
        .map_err(|e| e.to_string())?;
    kestrel_core::wallet::breached(hashes).await
}

#[tauri::command]
async fn wallet_list(
    state: State<'_, AppState>,
) -> Result<Vec<kestrel_core::wallet::WalletEntry>, String> {
    let v = state.vault.clone();
    blocking(move || v.wallet_list())
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn wallet_save_login(
    state: State<'_, AppState>,
    id: Option<String>,
    label: String,
    site: String,
    username: String,
    password: String,
    totp: Option<String>,
) -> Result<kestrel_core::wallet::WalletEntry, String> {
    let v = state.vault.clone();
    let password = zeroize::Zeroizing::new(password);
    let totp = zeroize::Zeroizing::new(totp);
    blocking(move || {
        v.wallet_save_login(kestrel_core::wallet::LoginInput {
            id: id.as_deref(),
            label: &label,
            site: &site,
            username: &username,
            password: &password,
            totp: totp.as_deref(),
        })
    })
    .await?
    .map_err(|e| e.to_string())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn wallet_save_card(
    state: State<'_, AppState>,
    id: Option<String>,
    label: String,
    name: String,
    number: String,
    exp: String,
    cvc: String,
    zip: String,
) -> Result<kestrel_core::wallet::WalletEntry, String> {
    let v = state.vault.clone();
    let (number, cvc) = (
        zeroize::Zeroizing::new(number),
        zeroize::Zeroizing::new(cvc),
    );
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
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn wallet_delete(state: State<'_, AppState>, id: String) -> Result<bool, String> {
    let v = state.vault.clone();
    blocking(move || v.wallet_delete(&id))
        .await?
        .map_err(|e| e.to_string())
}

/// A saved login's password, to show or copy. On the desktop the person at the computer is
/// the owner (the OS account guards the keychain); a server asks for the account password.
#[tauri::command]
async fn wallet_reveal(state: State<'_, AppState>, id: String) -> Result<String, String> {
    let v = state.vault.clone();
    blocking(move || v.wallet_reveal(&id).map(|p| p.to_string()))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn wallet_import(
    state: State<'_, AppState>,
    csv: String,
) -> Result<kestrel_core::wallet::ImportResult, String> {
    let v = state.vault.clone();
    let csv = zeroize::Zeroizing::new(csv);
    blocking(move || v.wallet_import(&csv))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn wallet_generate(length: Option<usize>) -> String {
    kestrel_core::passwords::generate(length.unwrap_or(20)).to_string()
}

#[tauri::command]
async fn wallet_for_page(
    state: State<'_, AppState>,
    realm_id: String,
) -> Result<Vec<kestrel_core::wallet::WalletEntry>, String> {
    kestrel_core::wallet::for_page(&state.vault, &state.ghost, &realm_id).await
}

#[tauri::command]
async fn wallet_fill(
    state: State<'_, AppState>,
    realm_id: String,
    id: String,
) -> Result<String, String> {
    kestrel_core::wallet::fill(&state.vault, &state.ghost, &realm_id, &id).await
}

#[tauri::command]
async fn wallet_code(
    state: State<'_, AppState>,
    id: String,
) -> Result<kestrel_core::wallet::TotpNow, String> {
    let v = state.vault.clone();
    blocking(move || v.wallet_code(&id))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn wallet_fill_code(
    state: State<'_, AppState>,
    realm_id: String,
    id: String,
) -> Result<String, String> {
    kestrel_core::wallet::fill_code(&state.vault, &state.ghost, &realm_id, &id).await
}

#[tauri::command]
async fn wallet_login_offer(
    state: State<'_, AppState>,
    realm_id: String,
) -> Result<Option<kestrel_core::wallet::LoginOfferInfo>, String> {
    kestrel_core::wallet::login_offer(&state.vault, &state.ghost, &realm_id)
}

#[tauri::command]
async fn wallet_answer_login_offer(
    state: State<'_, AppState>,
    realm_id: String,
    save: bool,
) -> Result<String, String> {
    kestrel_core::wallet::answer_login_offer(&state.vault, &state.ghost, &realm_id, save)
}

#[tauri::command]
async fn files_mkdir(
    state: State<'_, AppState>,
    parent: String,
    name: String,
) -> Result<String, String> {
    let f = state.files()?;
    blocking(move || f.mkdir(&parent, &name))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn files_rename(
    state: State<'_, AppState>,
    path: String,
    new_name: String,
) -> Result<String, String> {
    let f = state.files()?;
    blocking(move || f.rename(&path, &new_name))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn files_trash(state: State<'_, AppState>, path: String) -> Result<(), String> {
    let f = state.files()?;
    blocking(move || f.trash(&path))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn files_untrash(state: State<'_, AppState>, path: String) -> Result<(), String> {
    let f = state.files()?;
    blocking(move || f.untrash(&path))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn files_open(state: State<'_, AppState>, path: String) -> Result<(), String> {
    let f = state.files()?;
    blocking(move || f.open(&path))
        .await?
        .map_err(|e| e.to_string())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SeedExportResult {
    path: String,
    report: ScrubReport,
    realms: usize,
    widgets: usize,
    recipes: usize,
}

/// Export every realm's rules, widgets and recipes as a scrubbed `.seed`
/// into ~/Downloads (or home). Never overwrites; chats, memory and keys are never included.
#[tauri::command]
async fn seed_export(
    state: State<'_, AppState>,
    name: String,
    author: String,
    description: String,
    accent: String,
) -> Result<SeedExportResult, String> {
    let r = state.realms.clone();
    let f = state.files()?;
    blocking(move || {
        let (seed, report) = r
            .export_seed(&name, &author, &description, &accent)
            .map_err(|e| e.to_string())?;
        let json = serde_json::to_string_pretty(&seed).map_err(|e| e.to_string())?;
        let dir = if f.root().join("Downloads").is_dir() {
            f.root().join("Downloads")
        } else {
            f.root().to_path_buf()
        };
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
                    .write_new(&target.display().to_string(), &json)
                    .map_err(|e| e.to_string())?;
                return Ok(SeedExportResult {
                    path,
                    report,
                    realms: seed.realms.len(),
                    widgets: seed.widgets.len(),
                    recipes: seed.ghost_tab_recipes.len(),
                });
            }
            n += 1;
        }
    })
    .await?
}

/// Dry run: what importing this seed would add (and skip).
#[tauri::command]
async fn seed_preview(state: State<'_, AppState>, raw: String) -> Result<SeedPlan, String> {
    let r = state.realms.clone();
    blocking(move || {
        let seed = parse_seed(&raw).map_err(|e| e.to_string())?;
        Ok(r.plan_seed(&seed))
    })
    .await?
}

#[tauri::command]
async fn seed_import(
    app: AppHandle,
    state: State<'_, AppState>,
    raw: String,
) -> Result<SeedPlan, String> {
    let r = state.realms.clone();
    let plan = blocking(move || {
        let seed = parse_seed(&raw).map_err(|e| e.to_string())?;
        r.import_seed(&seed).map_err(|e| e.to_string())
    })
    .await??;
    if !plan.widgets.is_empty() {
        let _ = app.emit("kestrel:widgets", ());
    }
    if !plan.apps.is_empty() {
        let _ = app.emit("kestrel:apps", serde_json::json!({ "open": false }));
    }
    Ok(plan)
}

#[tauri::command]
async fn ghost_status(state: State<'_, AppState>) -> Result<GhostStatus, String> {
    let browser = blocking(GhostManager::browser_path).await?;
    Ok(GhostStatus {
        browser,
        active: state.ghost.active(),
    })
}

#[tauri::command]
async fn ghost_recipes(
    state: State<'_, AppState>,
    realm_id: String,
) -> Result<Vec<Recipe>, String> {
    let r = state.realms.clone();
    blocking(move || r.recipes(&realm_id))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn ghost_recipe_delete(
    state: State<'_, AppState>,
    realm_id: String,
    name: String,
) -> Result<bool, String> {
    let r = state.realms.clone();
    blocking(move || r.delete_recipe(&realm_id, &name))
        .await?
        .map_err(|e| e.to_string())
}

/// Operator-initiated run from Ghost-Tab Studio (the operator *is* the approval).
#[tauri::command]
async fn ghost_run(
    state: State<'_, AppState>,
    realm_id: String,
    name: String,
    inputs: std::collections::HashMap<String, String>,
) -> Result<serde_json::Value, String> {
    let r = state.realms.clone();
    let (rid, n) = (realm_id.clone(), name.clone());
    let recipe = blocking(move || r.recipe(&rid, &n))
        .await?
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("No Ghost-Tab named '{name}'."))?;
    state
        .ghost
        .run_recipe(&realm_id, &recipe, &inputs, None)
        .await
}

#[tauri::command]
async fn ghost_browse(
    state: State<'_, AppState>,
    realm_id: String,
    url: String,
) -> Result<serde_json::Value, String> {
    state.ghost.browse(&realm_id, &url, None).await
}

/// Open a visible window on the realm's browser profile (sign in, or record a recipe).
#[tauri::command]
async fn ghost_window_open(
    state: State<'_, AppState>,
    realm_id: String,
    url: String,
    record: bool,
) -> Result<(), String> {
    state
        .ghost
        .open_window(&realm_id, &url, record, false)
        .await
}

#[tauri::command]
async fn ghost_window_close(
    state: State<'_, AppState>,
    realm_id: String,
) -> Result<Vec<Step>, String> {
    state.ghost.close_window(&realm_id).await
}

/// Operator saves a recorded (and reviewed) recipe.
#[tauri::command]
async fn ghost_recipe_save(
    state: State<'_, AppState>,
    realm_id: String,
    name: String,
    description: String,
    inputs: Vec<String>,
    steps: Vec<Step>,
) -> Result<Recipe, String> {
    let r = state.realms.clone();
    blocking(move || {
        let props: serde_json::Map<String, serde_json::Value> = inputs
            .into_iter()
            .map(|n| (n, serde_json::json!({ "type": "string" })))
            .collect();
        r.save_recipe(
            &realm_id,
            &name,
            &description,
            &serde_json::json!({ "type": "object", "properties": props }),
            &steps,
        )
    })
    .await?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn team_list(
    state: State<'_, AppState>,
) -> Result<Vec<kestrel_core::team::TeamAgent>, String> {
    let r = state.realms.clone();
    blocking(move || r.team()).await?.map_err(|e| e.to_string())
}

#[tauri::command]
async fn team_save(
    state: State<'_, AppState>,
    name: String,
    role: String,
    tools: Vec<String>,
    provider: Option<String>,
    model: Option<String>,
) -> Result<kestrel_core::team::TeamAgent, String> {
    let r = state.realms.clone();
    blocking(move || {
        r.save_team_agent(
            &name,
            &role,
            &tools,
            provider.as_deref().unwrap_or(""),
            model.as_deref().unwrap_or(""),
        )
    })
    .await?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn team_delete(state: State<'_, AppState>, id: String) -> Result<bool, String> {
    let r = state.realms.clone();
    blocking(move || r.delete_team_agent(&id))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn rules_list(
    state: State<'_, AppState>,
) -> Result<Vec<kestrel_core::rules::RuleCard>, String> {
    let r = state.realms.clone();
    blocking(move || r.rule_cards())
        .await?
        .map_err(|e| e.to_string())
}

/// Only the operator, from the UI, activates or pauses a card (agents can only draft).
#[tauri::command]
async fn rules_set_status(
    state: State<'_, AppState>,
    id: String,
    status: String,
) -> Result<(), String> {
    let r = state.realms.clone();
    blocking(move || r.set_rule_status(&id, &status))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn rules_delete(state: State<'_, AppState>, id: String) -> Result<bool, String> {
    let r = state.realms.clone();
    blocking(move || r.delete_rule(&id))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn rules_set_spending(
    state: State<'_, AppState>,
    usd_per_day: Option<f64>,
) -> Result<(), String> {
    let r = state.realms.clone();
    blocking(move || r.set_spending_limit(usd_per_day))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn appearance_get(
    state: State<'_, AppState>,
) -> Result<kestrel_core::appearance::Appearance, String> {
    let r = state.realms.clone();
    blocking(move || r.appearance())
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn appearance_set(
    app: AppHandle,
    state: State<'_, AppState>,
    patch: serde_json::Value,
    note: Option<String>,
) -> Result<kestrel_core::appearance::Appearance, String> {
    let r = state.realms.clone();
    let out = blocking(move || r.set_appearance(&patch, note.as_deref().unwrap_or("")))
        .await?
        .map_err(|e| e.to_string())?;
    let _ = app.emit("kestrel:appearance", ());
    Ok(out)
}

#[tauri::command]
async fn appearance_undo(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<kestrel_core::appearance::Appearance, String> {
    let r = state.realms.clone();
    let out = blocking(move || r.undo_appearance())
        .await?
        .map_err(|e| e.to_string())?;
    let _ = app.emit("kestrel:appearance", ());
    Ok(out)
}

#[tauri::command]
async fn appearance_history(
    state: State<'_, AppState>,
) -> Result<Vec<kestrel_core::appearance::AppearanceChange>, String> {
    let r = state.realms.clone();
    blocking(move || r.appearance_history())
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn docs_list(state: State<'_, AppState>) -> Result<Vec<kestrel_core::docs::Doc>, String> {
    let r = state.realms.clone();
    blocking(move || r.docs()).await?.map_err(|e| e.to_string())
}

#[tauri::command]
async fn docs_save(
    state: State<'_, AppState>,
    id: String,
    body: String,
) -> Result<kestrel_core::docs::Doc, String> {
    let r = state.realms.clone();
    blocking(move || r.save_doc(&id, &body))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn docs_delete(state: State<'_, AppState>, id: String) -> Result<bool, String> {
    let r = state.realms.clone();
    blocking(move || r.delete_doc(&id))
        .await?
        .map_err(|e| e.to_string())
}

type Task = kestrel_core::tasks::Task;

#[tauri::command]
async fn task_list(state: State<'_, AppState>) -> Result<Vec<Task>, String> {
    let r = state.realms.clone();
    blocking(move || r.tasks(12 * 3600 * 1000))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn task_add(
    state: State<'_, AppState>,
    realm_id: String,
    title: String,
    due: String,
) -> Result<Task, String> {
    let r = state.realms.clone();
    blocking(move || r.add_task(&realm_id, &title, &due, "", "you"))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn task_edit(
    state: State<'_, AppState>,
    id: String,
    title: Option<String>,
    due: Option<String>,
) -> Result<Task, String> {
    let r = state.realms.clone();
    blocking(move || r.edit_task(&id, title.as_deref(), due.as_deref()))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn task_done(state: State<'_, AppState>, id: String, done: bool) -> Result<Task, String> {
    let r = state.realms.clone();
    blocking(move || r.set_task_done(&id, done))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn task_delete(state: State<'_, AppState>, id: String) -> Result<bool, String> {
    let r = state.realms.clone();
    blocking(move || r.delete_task(&id))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn ghost_remote_frame(
    state: State<'_, AppState>,
    realm_id: String,
) -> Result<kestrel_core::ghost::RemoteFrame, String> {
    state.ghost.remote_frame(&realm_id).await
}

#[tauri::command]
async fn ghost_remote_input(
    state: State<'_, AppState>,
    realm_id: String,
    input: kestrel_core::ghost::RemoteInput,
) -> Result<(), String> {
    state.ghost.remote_input(&realm_id, input).await
}

#[tauri::command]
fn ghost_stop(state: State<'_, AppState>, id: String) -> bool {
    state.ghost.stop(&id)
}

#[tauri::command]
async fn widget_list(state: State<'_, AppState>) -> Result<Vec<Widget>, String> {
    let r = state.realms.clone();
    blocking(move || r.widgets())
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn widget_rendered(
    state: State<'_, AppState>,
    name: String,
    text: String,
) -> Result<(), String> {
    let r = state.realms.clone();
    blocking(move || r.set_widget_text(&name, &text))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn widget_remove(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
) -> Result<(), String> {
    let r = state.realms.clone();
    blocking(move || r.remove_widget(&name))
        .await?
        .map_err(|e| e.to_string())?;
    let _ = app.emit("kestrel:widgets", ());
    Ok(())
}

#[tauri::command]
async fn mutation_revert_last(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    let r = state.realms.clone();
    let name = blocking(move || r.revert_last_mutation())
        .await?
        .map_err(|e| e.to_string())?;
    let _ = app.emit("kestrel:widgets", ());
    Ok(name)
}

#[tauri::command]
async fn forge_list(state: State<'_, AppState>) -> Result<Vec<ForgedApp>, String> {
    let r = state.realms.clone();
    blocking(move || r.apps()).await?.map_err(|e| e.to_string())
}

#[tauri::command]
async fn forge_undo(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
) -> Result<ForgedApp, String> {
    let r = state.realms.clone();
    let out = blocking(move || r.undo_app(&name))
        .await?
        .map_err(|e| e.to_string())?;
    let _ = app.emit("kestrel:apps", serde_json::json!({ "open": false }));
    Ok(out)
}

#[tauri::command]
async fn forge_remove(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
) -> Result<bool, String> {
    let r = state.realms.clone();
    let out = blocking(move || r.remove_app(&name))
        .await?
        .map_err(|e| e.to_string())?;
    let _ = app.emit("kestrel:apps", serde_json::json!({ "open": false }));
    Ok(out)
}

/// Storage for one app, as JSON text per key (only the sandboxed app's own window asks).
#[tauri::command]
async fn forge_data(
    state: State<'_, AppState>,
    name: String,
) -> Result<std::collections::BTreeMap<String, String>, String> {
    let r = state.realms.clone();
    blocking(move || r.app_data(&name))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn forge_data_set(
    state: State<'_, AppState>,
    name: String,
    key: String,
    value: Option<String>,
) -> Result<(), String> {
    let r = state.realms.clone();
    blocking(move || r.set_app_data(&name, &key, value.as_deref()))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn mutation_detail(state: State<'_, AppState>, id: i64) -> Result<MutationDetail, String> {
    let r = state.realms.clone();
    blocking(move || r.mutation_detail(id))
        .await?
        .map_err(|e| e.to_string())
}

/// Put a widget back the way it was before change `id` (itself revertible).
#[tauri::command]
async fn mutation_undo(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
) -> Result<String, String> {
    let r = state.realms.clone();
    let name = blocking(move || r.undo_mutation(id))
        .await?
        .map_err(|e| e.to_string())?;
    let _ = app.emit("kestrel:widgets", ());
    Ok(name)
}

#[tauri::command]
async fn mutation_history(
    state: State<'_, AppState>,
    limit: Option<u32>,
) -> Result<Vec<Mutation>, String> {
    let r = state.realms.clone();
    blocking(move || r.mutations(limit.unwrap_or(50)))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn memory_list(
    state: State<'_, AppState>,
    realm_id: String,
) -> Result<Vec<MemoryItem>, String> {
    let r = state.realms.clone();
    blocking(move || r.memories(&realm_id))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn memory_semantic_status(
    state: State<'_, AppState>,
    realm_id: String,
) -> Result<SemanticStatus, String> {
    let r = state.realms.clone();
    blocking(move || r.semantic_status(&realm_id))
        .await?
        .map_err(|e| e.to_string())
}

/// `provider` = "off" | "ollama" | "openai" | "google". Model defaults per provider.
#[tauri::command]
async fn memory_semantic_set(
    state: State<'_, AppState>,
    provider: String,
    model: Option<String>,
) -> Result<(), String> {
    let r = state.realms.clone();
    let cfg = if provider == "off" {
        None
    } else {
        let p = Provider::parse(&provider).ok_or("Unknown provider.")?;
        let model = model
            .filter(|m| !m.trim().is_empty())
            .or_else(|| default_model(p).map(str::to_string))
            .ok_or("That provider can't make embeddings — use Ollama, OpenAI or Google.")?;
        Some(EmbedConfig {
            provider: p,
            model: model.trim().to_string(),
        })
    };
    blocking(move || r.set_embed_config(cfg.as_ref()))
        .await?
        .map_err(|e| e.to_string())
}

/// Index every memory in a realm now (batches of 64). Returns the new status.
#[tauri::command]
async fn memory_semantic_index(
    state: State<'_, AppState>,
    realm_id: String,
) -> Result<SemanticStatus, String> {
    let (r, v) = (state.realms.clone(), state.vault.clone());
    let (cfg, cred) = blocking(move || -> Result<_, String> {
        let cfg = r
            .embed_config()
            .map_err(|e| e.to_string())?
            .ok_or("Turn on semantic recall first.")?;
        let cred = v
            .credential(cfg.provider)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| GatewayError::MissingKey(cfg.provider).to_string())?;
        Ok((cfg, cred))
    })
    .await??;
    for _ in 0..80 {
        let (r, rid, model) = (state.realms.clone(), realm_id.clone(), cfg.model.clone());
        let batch = blocking(move || r.unembedded(&rid, &model, 64))
            .await?
            .map_err(|e| e.to_string())?;
        if batch.is_empty() {
            break;
        }
        let texts: Vec<String> = batch.iter().map(|(_, c)| c.clone()).collect();
        let vecs = state
            .gateway
            .embed(cfg.provider, &cred, &cfg.model, &texts)
            .await
            .map_err(|e| e.to_string())?;
        let items: Vec<(i64, Vec<f32>)> = batch.into_iter().map(|(id, _)| id).zip(vecs).collect();
        let (r, model) = (state.realms.clone(), cfg.model.clone());
        blocking(move || r.store_vectors(&model, &items))
            .await?
            .map_err(|e| e.to_string())?;
    }
    let r = state.realms.clone();
    blocking(move || r.semantic_status(&realm_id))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn memory_add(
    state: State<'_, AppState>,
    realm_id: String,
    kind: String,
    content: String,
) -> Result<MemoryItem, String> {
    let r = state.realms.clone();
    blocking(move || r.remember(&realm_id, &kind, &content, "operator"))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn memory_forget(
    state: State<'_, AppState>,
    realm_id: String,
    id: i64,
) -> Result<bool, String> {
    let r = state.realms.clone();
    blocking(move || r.forget(&realm_id, id))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn memory_pin(
    state: State<'_, AppState>,
    realm_id: String,
    id: i64,
    pinned: bool,
) -> Result<bool, String> {
    let r = state.realms.clone();
    blocking(move || r.set_pinned(&realm_id, id, pinned))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn realm_list(state: State<'_, AppState>) -> Result<Vec<Realm>, String> {
    let r = state.realms.clone();
    blocking(move || r.list()).await?.map_err(|e| e.to_string())
}

#[tauri::command]
async fn realm_create(
    state: State<'_, AppState>,
    name: String,
    system_rules: String,
    accent_color: String,
) -> Result<Realm, String> {
    let r = state.realms.clone();
    blocking(move || r.create(&name, &system_rules, &accent_color))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn realm_update(
    state: State<'_, AppState>,
    id: String,
    patch: RealmPatch,
) -> Result<Realm, String> {
    let r = state.realms.clone();
    blocking(move || r.update(&id, patch))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn realm_delete(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let r = state.realms.clone();
    blocking(move || r.delete(&id))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn realm_messages(
    state: State<'_, AppState>,
    realm_id: String,
    limit: Option<u32>,
) -> Result<Vec<StoredMessage>, String> {
    let r = state.realms.clone();
    blocking(move || r.messages(&realm_id, limit.unwrap_or(200)))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn realm_clear(state: State<'_, AppState>, realm_id: String) -> Result<(), String> {
    let r = state.realms.clone();
    blocking(move || r.clear_messages(&realm_id))
        .await?
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn chat_stream_cancel(state: State<'_, AppState>, request_id: String) -> bool {
    state.streams.cancel(&request_id)
}

#[tauri::command]
fn pty_spawn(
    app: AppHandle,
    state: State<'_, AppState>,
    cols: u16,
    rows: u16,
) -> Result<u32, String> {
    // The id is only known after spawn; route output through a shared cell.
    let id_cell = Arc::new(std::sync::OnceLock::<u32>::new());
    let (out_app, out_id) = (app.clone(), id_cell.clone());
    let (exit_app, exit_id) = (app, id_cell.clone());
    let id = state
        .pty
        .spawn(
            cols,
            rows,
            move |data| {
                let id = *out_id.wait();
                let _ = out_app.emit("kestrel:pty", PtyOutput { id, data });
            },
            move |code| {
                let id = *exit_id.wait();
                let _ = exit_app.emit("kestrel:pty_exit", PtyExit { id, code });
            },
        )
        .map_err(|e| e.to_string())?;
    let _ = id_cell.set(id);
    Ok(id)
}

#[tauri::command]
fn pty_write(state: State<'_, AppState>, id: u32, data: String) -> Result<(), String> {
    state.pty.write(id, &data).map_err(|e| e.to_string())
}

#[tauri::command]
fn pty_resize(state: State<'_, AppState>, id: u32, cols: u16, rows: u16) -> Result<(), String> {
    state.pty.resize(id, cols, rows).map_err(|e| e.to_string())
}

#[tauri::command]
fn pty_kill(state: State<'_, AppState>, id: u32) -> bool {
    state.pty.kill(id)
}

#[tauri::command]
async fn kill_switch_trigger(state: State<'_, AppState>) -> Result<KillResult, String> {
    state.approvals.deny_all();
    let streams = state.streams.cancel_all();
    {
        let mut tok = state
            .routine_cancel
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        tok.cancel();
        *tok = kestrel_core::routines::CancellationToken::new();
    }
    let ghosts = state.ghost.stop_all().await;
    Ok(KillResult {
        streams_cancelled: streams + ghosts,
    })
}

/// CSP for sandboxed widget frames: only our runtime + the widget's own blob, no network.
const WIDGET_CSP: &str = "default-src 'none'; script-src kwidget: http://kwidget.localhost blob:; style-src 'unsafe-inline'; img-src data: blob:; font-src data:";

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    kestrel_core::system::mark_boot();
    tauri::Builder::default()
        // The widget sandbox gets its own origin. It serves exactly two files, with
        // CORS for the opaque-origin iframe and a strict CSP of its own.
        .register_uri_scheme_protocol("kwidget", |ctx, request| {
            let path = request.uri().path().to_string();
            let respond = |status: u16, mime: &str, body: Vec<u8>| {
                tauri::http::Response::builder()
                    .status(status)
                    .header("Content-Type", mime)
                    .header("Access-Control-Allow-Origin", "*")
                    .header("X-Content-Type-Options", "nosniff")
                    .header("Content-Security-Policy", WIDGET_CSP)
                    .body(body)
                    .unwrap_or_default()
            };
            if !matches!(
                path.as_str(),
                "/widget-host.html" | "/__generated__/widget-host.js"
            ) {
                return respond(404, "text/plain", b"not found".to_vec());
            }
            match ctx.app_handle().asset_resolver().get(path) {
                Some(asset) => respond(200, &asset.mime_type, asset.bytes),
                None => respond(404, "text/plain", b"missing asset".to_vec()),
            }
        })
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            let realms = RealmStore::open(&dir.join("kestrel_realms.db"))?;
            let _ = realms.drop_setup_chores();
            app.manage(AppState {
                vault: Arc::new(Vault::keychain()),
                gateway: Arc::new(Gateway::new()),
                streams: Arc::new(StreamRegistry::default()),
                pty: Arc::new(PtyManager::default()),
                realms: Arc::new(realms),
                files: Files::home().ok().map(Arc::new),
                approvals: Arc::new(ApprovalRegistry::default()),
                updater: Arc::new(Updater::new()),
                mcp: Arc::new(McpHub::new()),
                file_index: dirs_home().map(|h| Arc::new(FileIndex::new(h))),
                routine_cancel: Arc::new(std::sync::Mutex::new(
                    kestrel_core::routines::CancellationToken::new(),
                )),
                update: Arc::new(std::sync::Mutex::new(None)),
                ghost: {
                    let handle = app.handle().clone();
                    Arc::new(GhostManager::new(
                        dir.join("ghost-profiles"),
                        Arc::new(move |ev: GhostEvent| {
                            let _ = handle.emit("kestrel:ghost", ev);
                        }),
                    ))
                },
            });
            // Check for a newer release once, a minute after launch (read-only; nothing downloads by itself).
            let handle_up = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let _ = tauri::async_runtime::spawn_blocking(|| {
                    std::thread::sleep(Duration::from_secs(60))
                })
                .await;
                let state = handle_up.state::<AppState>();
                if let Ok(Some(info)) = state.updater.check(env!("CARGO_PKG_VERSION")).await {
                    *state.update.lock().unwrap_or_else(|p| p.into_inner()) = Some(info.clone());
                    if info.newer {
                        let _ = handle_up.emit("kestrel:update", &info);
                    }
                }
            });
            // Build Spotlight's file index off the main thread.
            if let Some(idx) = app.state::<AppState>().file_index.clone() {
                std::thread::spawn(move || idx.rebuild());
            }
            // Connect configured MCP servers in the background.
            let handle_mcp = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let state = handle_mcp.state::<AppState>();
                let configs = state.realms.mcp_servers().unwrap_or_default();
                for cfg in configs.into_iter().filter(|c| c.enabled) {
                    connect_mcp(&state, cfg).await;
                }
            });
            // Routines scheduler: this computer's routines, checked every 30 seconds.
            let handle_rt = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    let _ = tauri::async_runtime::spawn_blocking(|| {
                        std::thread::sleep(Duration::from_secs(30))
                    })
                    .await;
                    run_desktop_routines(&handle_rt).await;
                }
            });
            // Background sync every 5 minutes once a folder and passphrase are set.
            let handle = app.handle().clone();
            std::thread::Builder::new()
                .name("kestrel-sync".into())
                .spawn(move || {
                    std::thread::sleep(Duration::from_secs(20));
                    loop {
                        let state = handle.state::<AppState>();
                        if state.realms.sync_folder().ok().flatten().is_some() {
                            if let Ok(out) = run_sync(&state.realms, &state.vault) {
                                let _ = handle.emit("kestrel:sync", &out);
                                if out.merged.widgets > 0 || out.merged.deleted > 0 {
                                    let _ = handle.emit("kestrel:widgets", ());
                                }
                            }
                        }
                        if state.vault.cloud_link().ok().flatten().is_some() {
                            let (r, v) = (state.realms.clone(), state.vault.clone());
                            let _ = tauri::async_runtime::block_on(run_cloud_sync(&handle, r, v));
                        }
                        std::thread::sleep(Duration::from_secs(300));
                    }
                })?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            kestrel_boot_info,
            vault_status,
            vault_set_key,
            vault_delete_key,
            gateway_list_models,
            chat_stream_start,
            chat_stream_cancel,
            kill_switch_trigger,
            pty_spawn,
            pty_write,
            pty_resize,
            pty_kill,
            realm_list,
            realm_create,
            realm_update,
            realm_delete,
            realm_messages,
            realm_clear,
            files_places,
            files_list,
            files_preview,
            files_mkdir,
            files_upload,
            claude_import,
            connector_catalog,
            usage_month,
            connector_add,
            initiative_status,
            initiative_set,
            initiative_run_now,
            initiative_resolve,
            wallet_list,
            wallet_breached,
            wallet_save_login,
            wallet_save_card,
            wallet_delete,
            wallet_for_page,
            wallet_fill,
            wallet_login_offer,
            wallet_code,
            wallet_fill_code,
            wallet_answer_login_offer,
            wallet_reveal,
            wallet_import,
            wallet_generate,
            files_rename,
            files_trash,
            files_untrash,
            files_open,
            approval_respond,
            memory_list,
            memory_add,
            memory_forget,
            memory_pin,
            memory_semantic_status,
            memory_semantic_set,
            memory_semantic_index,
            widget_list,
            widget_remove,
            widget_rendered,
            mutation_revert_last,
            mutation_history,
            mutation_detail,
            forge_list,
            forge_undo,
            forge_remove,
            forge_data,
            forge_data_set,
            mutation_undo,
            ghost_status,
            ghost_recipes,
            ghost_recipe_delete,
            ghost_run,
            ghost_browse,
            ghost_stop,
            ghost_window_open,
            ghost_window_close,
            ghost_recipe_save,
            ghost_remote_frame,
            docs_list,
            task_list,
            task_add,
            task_edit,
            task_done,
            task_delete,
            appearance_get,
            rules_list,
            team_list,
            team_save,
            team_delete,
            rules_set_status,
            rules_delete,
            rules_set_spending,
            appearance_set,
            appearance_undo,
            appearance_history,
            docs_save,
            docs_delete,
            ghost_remote_input,
            seed_export,
            seed_preview,
            seed_import,
            sync_status,
            sync_set_folder,
            sync_set_passphrase,
            sync_forget_passphrase,
            sync_now,
            cloud_status,
            cloud_connect,
            cloud_sync_now,
            cloud_disconnect,
            update_check,
            update_install,
            routine_list,
            calendar_list,
            calendar_add,
            calendar_remove,
            calendar_events,
            mail_status,
            mail_connect,
            mail_send_status,
            mail_send_connect,
            mail_send_disconnect,
            stripe_status,
            stripe_connect,
            stripe_disconnect,
            mail_disconnect,
            routine_save,
            routine_delete,
            routine_run_now,
            mcp_list,
            mcp_save,
            mcp_remove,
            mcp_reconnect,
            search_all,
            audit_list,
            audit_verify,
            realm_budget,
            realm_budget_set
        ])
        .run(tauri::generate_context!())
        .expect("failed to launch Kestrel OS shell");
}
