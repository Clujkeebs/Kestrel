//! Tauri v2 host. This file only *wires* IPC commands and events to
//! `kestrel-core`; it holds no business logic of its own.
//!
//! Streaming rule: never buffer an LLM response in an `invoke` return value —
//! `chat_stream_start` returns immediately and chunks arrive as
//! `kestrel:token` events.

use kestrel_core::gateway::{ChatMessage, ChatRequest, Gateway, GatewayError, Usage};
use kestrel_core::pty::PtyManager;
use kestrel_core::streams::{valid_request_id, StreamRegistry};
use kestrel_core::vault::{ProviderStatus, Vault};
use kestrel_core::{persona, BootInfo, Provider};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};

struct AppState {
    vault: Arc<Vault>,
    gateway: Arc<Gateway>,
    streams: Arc<StreamRegistry>,
    pty: Arc<PtyManager>,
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
    provider: String,
    model: String,
    realm_name: Option<String>,
    realm_rules: Option<String>,
    messages: Vec<ChatMessage>,
}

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

#[tauri::command]
async fn chat_stream_start(
    app: AppHandle,
    state: State<'_, AppState>,
    args: ChatStartArgs,
) -> Result<(), String> {
    if !valid_request_id(&args.request_id) {
        return Err("Invalid request id.".into());
    }
    if args.messages.len() > 500
        || args.messages.iter().map(|m| m.content.len()).sum::<usize>() > 4_000_000
    {
        return Err("That conversation is too large to send in one request.".into());
    }
    let p = provider(&args.provider)?;
    let vault = state.vault.clone();
    let cred = blocking(move || vault.credential(p))
        .await?
        .map_err(|e| e.to_string())?
        .ok_or_else(|| GatewayError::MissingKey(p).to_string())?;
    let cancel = state
        .streams
        .register(&args.request_id)
        .ok_or("That request is already streaming.")?;

    let req = ChatRequest {
        provider: p,
        model: args.model,
        system: persona::system_prompt(args.realm_name.as_deref(), args.realm_rules.as_deref()),
        messages: args.messages,
    };
    let gateway = state.gateway.clone();
    let streams = state.streams.clone();
    let id = args.request_id;

    tauri::async_runtime::spawn(async move {
        // Coalesce tiny deltas into ~30 fps frames so the UI never drowns in events.
        let mut pending = String::new();
        let mut last = Instant::now();
        let emit = |delta: String, done: bool, usage: Option<Usage>, error: Option<String>| {
            let _ = app.emit(
                "kestrel:token",
                TokenEvent {
                    request_id: id.clone(),
                    delta,
                    done,
                    usage,
                    error,
                },
            );
        };
        let result = {
            let mut on_delta = |d: &str| {
                pending.push_str(d);
                if last.elapsed() >= Duration::from_millis(33) {
                    emit(std::mem::take(&mut pending), false, None, None);
                    last = Instant::now();
                }
            };
            gateway.stream(&req, &cred, &cancel, &mut on_delta).await
        };
        streams.finish(&id);
        match result {
            Ok(usage) => emit(pending, true, Some(usage), None),
            Err(e) => emit(pending, true, None, Some(e.to_string())),
        }
    });
    Ok(())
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
fn kill_switch_trigger(state: State<'_, AppState>) -> KillResult {
    KillResult {
        streams_cancelled: state.streams.cancel_all(),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    kestrel_core::system::mark_boot();
    tauri::Builder::default()
        .manage(AppState {
            vault: Arc::new(Vault::keychain()),
            gateway: Arc::new(Gateway::new()),
            streams: Arc::new(StreamRegistry::default()),
            pty: Arc::new(PtyManager::default()),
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
            pty_kill
        ])
        .run(tauri::generate_context!())
        .expect("failed to launch Kestrel OS shell");
}
