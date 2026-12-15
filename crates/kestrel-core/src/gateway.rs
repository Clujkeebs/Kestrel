//! Universal streaming model gateway.
//!
//! One request shape in, token deltas out — for Anthropic, OpenAI, Google
//! Gemini, xAI Grok and local Ollama. All provider HTTP lives here in Rust so
//! the WebView never sees a key and never hits CORS.

use crate::provider::Provider;
use crate::sse::{LineBuffer, SseParser};
use crate::vault::Credential;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;
use thiserror::Error;
use tokio_util::sync::CancellationToken;

/// Anthropic API version header value.
pub const ANTHROPIC_VERSION: &str = "2026-10-21";
const ANTHROPIC_MAX_TOKENS: u32 = 64_000;
/// Models that support the server-side refusal fallback (`fallbacks: "default"`).
const ANTHROPIC_FALLBACK_MODELS: &[&str] = &[
    "claude-opus-5-5",
    "claude-sonnet-5-5",
    "claude-fable-5-2",
    "claude-fable-5-1",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Assistant,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: Role,
    pub content: String,
}

#[derive(Debug, Clone)]
pub struct ChatRequest {
    pub provider: Provider,
    pub model: String,
    pub system: String,
    pub messages: Vec<ChatMessage>,
}

#[derive(Debug, Clone, Copy, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    pub input_tokens: u64,
    pub cached_tokens: u64,
    pub output_tokens: u64,
}

#[derive(Debug, Error)]
pub enum GatewayError {
    #[error("No {0} key yet. Add one in Settings → AI models and you're live.")]
    MissingKey(Provider),
    #[error("{0}")]
    BadRequest(String),
    /// Kilo's shared free allowance is busy (keyless 429). Worth another free model.
    #[error("{0}")]
    FreeBusy(String),
    #[error("{provider} rejected the key ({status}). Update it in Settings → AI models.")]
    Auth { provider: Provider, status: u16 },
    #[error("{provider} is rate-limiting this key right now ({status}). Give it a moment and retry.{detail}")]
    RateLimited {
        provider: Provider,
        status: u16,
        detail: String,
    },
    #[error("{provider} returned {status}: {message}")]
    Http {
        provider: Provider,
        status: u16,
        message: String,
    },
    #[error("Couldn't reach {provider}: {source}. Check your connection{}.", if *.provider == Provider::Ollama { " and that Ollama is running (ollama serve)" } else { "" })]
    Network {
        provider: Provider,
        #[source]
        source: reqwest::Error,
    },
    #[error("{provider} declined this request{detail}.")]
    Refused { provider: Provider, detail: String },
    #[error("{provider} sent something unexpected: {message}")]
    Protocol { provider: Provider, message: String },
    #[error("Stopped.")]
    Cancelled,
}

impl GatewayError {
    pub(crate) fn retryable(&self) -> bool {
        match self {
            GatewayError::RateLimited { .. } | GatewayError::FreeBusy(_) => true,
            GatewayError::Http { status, .. } => matches!(status, 500 | 502 | 503 | 504 | 529),
            GatewayError::Network { source, .. } => source.is_connect() || source.is_timeout(),
            _ => false,
        }
    }
}

/// The free Kilo models to fall back to, in order, for a keyless request on a free model
/// (empty for anything else: a paid model or your own key fails as itself).
pub(crate) fn free_chain(p: Provider, model: &str, cred: &Credential) -> Vec<&'static str> {
    let keyless = matches!(cred, Credential::ApiKey(k) if k.is_empty());
    if p != Provider::Kilo || !keyless || !Provider::is_kilo_free(model) {
        return Vec::new();
    }
    Provider::KILO_FREE_FALLBACKS
        .iter()
        .copied()
        .filter(|m| *m != model && !is_gone(m))
        .collect()
}

/// Free models Kilo said no longer exist, skipped by every later request on this server
/// (review 114: two retired models were tried on every busy turn for 45 minutes).
static GONE: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

fn is_gone(model: &str) -> bool {
    GONE.lock().is_ok_and(|g| g.iter().any(|m| m == model))
}

/// Remember a free model Kilo answered "does not exist" for.
pub(crate) fn note_gone(model: &str, e: &GatewayError) {
    let missing = match e {
        GatewayError::Http {
            status, message, ..
        } => *status == 404 && message.to_lowercase().contains("does not exist"),
        _ => false,
    };
    if missing && Provider::is_kilo_free(model) && model != Provider::KILO_FREE_DEFAULT {
        if let Ok(mut g) = GONE.lock() {
            if !g.iter().any(|m| m == model) {
                g.push(model.to_string());
            }
        }
    }
}

/// The server's own key for Kilo's free models, for a free model only.
fn shared_free_key(provider: Provider, model: &str) -> Option<String> {
    if provider != Provider::Kilo || !Provider::is_kilo_free(model) {
        return None;
    }
    std::env::var("KESTREL_KILO_FREE_KEY")
        .ok()
        .map(|k| k.trim().to_string())
        .filter(|k| !k.is_empty())
}

/// Which failures move a free request on to the next free model: anything except being
/// stopped or a request that no model could take.
pub(crate) fn switches_free_model(e: &GatewayError) -> bool {
    !matches!(e, GatewayError::Cancelled | GatewayError::MissingKey(_))
}

/// After the free models all failed: report "busy" (with how to get your own key) over
/// whatever the last one said, unless text was already shown or it was stopped.
pub(crate) fn prefer_busy(
    busy: Option<GatewayError>,
    last: GatewayError,
    emitted: bool,
) -> GatewayError {
    match busy {
        Some(b)
            if !emitted && !matches!(last, GatewayError::Cancelled | GatewayError::FreeBusy(_)) =>
        {
            b
        }
        _ => last,
    }
}

/// Base URLs, overridable for tests.
#[derive(Debug, Clone)]
pub struct Endpoints {
    pub anthropic: String,
    pub openai: String,
    pub google: String,
    pub xai: String,
    /// Full API prefix (no /v1): requests go to {kilo}/chat/completions.
    pub kilo: String,
    /// OpenRouter's API prefix: requests go to {openrouter}/chat/completions.
    pub openrouter: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Self {
            anthropic: "https://api.anthropic.com".into(),
            openai: "https://api.openai.com".into(),
            google: "https://generativelanguage.googleapis.com".into(),
            xai: "https://api.x.ai".into(),
            // Overridable for self-hosted/compatible gateways (and tests).
            kilo: std::env::var("KESTREL_KILO_URL")
                .ok()
                .filter(|u| u.starts_with("http"))
                .unwrap_or_else(|| "https://api.kilo.ai/api/gateway".into()),
            openrouter: "https://openrouter.ai/api/v1".into(),
        }
    }
}

pub struct Gateway {
    pub(crate) http: reqwest::Client,
    pub(crate) endpoints: Endpoints,
}

/// Model ids are interpolated into URLs (Gemini), so keep them boring.
pub(crate) fn valid_model(m: &str) -> bool {
    !m.is_empty()
        && m.len() <= 128
        && m.chars()
            .all(|c| c.is_ascii_alphanumeric() || "-._:/@".contains(c))
        && !m.contains("..")
}

/// Strip any occurrence of the secret from text that might be shown to the user.
fn redact(text: &str, cred: &Credential) -> String {
    let mut s: String = text.chars().take(400).collect();
    if let Credential::ApiKey(k) = cred {
        if k.len() >= 8 {
            s = s.replace(k.as_str(), "[redacted]");
        }
    }
    s
}

fn provider_message(body: &str) -> String {
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| {
            v.pointer("/error/message")
                .or_else(|| v.pointer("/message"))
                .or_else(|| v.get("error"))
                .and_then(|m| m.as_str().map(str::to_string))
        })
        .unwrap_or_else(|| body.trim().to_string())
}

impl Gateway {
    pub fn new() -> Self {
        Self::with_endpoints(Endpoints::default())
    }

    pub fn with_endpoints(endpoints: Endpoints) -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            // Per-read idle timeout: a stream that goes silent this long is dead.
            .read_timeout(Duration::from_secs(180))
            .user_agent(concat!("KestrelOS/", env!("CARGO_PKG_VERSION")))
            .build()
            .expect("reqwest client builds with static config");
        Self { http, endpoints }
    }

    /// Stream a chat completion. `on_delta` receives text as it arrives.
    /// Retries transient failures (429/5xx/connect) before the first token.
    pub async fn stream(
        &self,
        req: &ChatRequest,
        cred: &Credential,
        cancel: &CancellationToken,
        on_delta: &mut (dyn FnMut(&str) + Send),
    ) -> Result<Usage, GatewayError> {
        if !valid_model(&req.model) {
            return Err(GatewayError::BadRequest(format!(
                "'{}' isn't a valid model id.",
                req.model
            )));
        }
        if req.messages.is_empty() {
            return Err(GatewayError::BadRequest("Nothing to send.".into()));
        }
        let mut attempt = 0u32;
        let chain = free_chain(req.provider, &req.model, cred);
        let mut next = 0usize;
        // If every free model fails, "busy — here's how to get your own key" beats the last error.
        let mut busy: Option<GatewayError> = None;
        let mut owned;
        let mut req = req;
        loop {
            let mut emitted = false;
            let mut sink = |d: &str| {
                emitted = true;
                on_delta(d);
            };
            let res = tokio::select! {
                _ = cancel.cancelled() => Err(GatewayError::Cancelled),
                r = self.stream_once(req, cred, &mut sink) => r,
            };
            if let Err(e) = &res {
                println!("[gateway] {} {} failed: {e}", req.provider, req.model);
                note_gone(&req.model, e);
            }
            match res {
                // Kilo's free tier: a busy or failing free model hands over to the next one.
                Err(e) if !emitted && next < chain.len() && switches_free_model(&e) => {
                    if busy.is_none() && matches!(e, GatewayError::FreeBusy(_)) {
                        busy = Some(e);
                    }
                    owned = ChatRequest {
                        model: chain[next].to_string(),
                        ..req.clone()
                    };
                    next += 1;
                    req = &owned;
                    tokio::select! {
                        _ = cancel.cancelled() => return Err(GatewayError::Cancelled),
                        _ = tokio::time::sleep(Duration::from_millis(250)) => {}
                    }
                }
                Err(e) if !emitted && e.retryable() && attempt < 2 => {
                    attempt += 1;
                    let wait = Duration::from_millis(600 * 3u64.pow(attempt - 1));
                    tokio::select! {
                        _ = cancel.cancelled() => return Err(GatewayError::Cancelled),
                        _ = tokio::time::sleep(wait) => {}
                    }
                }
                Err(e) => return Err(prefer_busy(busy.take(), e, emitted)),
                ok => return ok,
            }
        }
    }

    pub(crate) async fn send(
        &self,
        provider: Provider,
        rb: reqwest::RequestBuilder,
        cred: &Credential,
    ) -> Result<reqwest::Response, GatewayError> {
        let resp = rb
            .send()
            .await
            .map_err(|source| GatewayError::Network { provider, source })?;
        let status = resp.status().as_u16();
        if resp.status().is_success() {
            return Ok(resp);
        }
        let body = resp.text().await.unwrap_or_default();
        let message = redact(&provider_message(&body), cred);
        let keyless =
            provider == Provider::Kilo && matches!(cred, Credential::ApiKey(k) if k.is_empty());
        Err(match status {
            401 | 403 => GatewayError::Auth { provider, status },
            // Everyone without a key shares Kilo's free allowance: say how to get your own.
            // A 503 there is the same crowding (live check: "Kilo Gateway returned 503" ended
            // setup instead of the busy note that retries on its own).
            429 | 502 | 503 | 504 if keyless => GatewayError::FreeBusy(
                "Kilo's free models are busy right now (that allowance is shared by everyone without a key). Get your own free key at kilo.ai — it takes a minute — and paste it in Settings → AI models → Free models (Kilo). Or try again in a few minutes.".into(),
            ),
            429 => GatewayError::RateLimited {
                provider,
                status,
                detail: if message.is_empty() {
                    String::new()
                } else {
                    format!(" ({message})")
                },
            },
            _ => GatewayError::Http {
                provider,
                status,
                message,
            },
        })
    }

    pub(crate) fn key(provider: Provider, cred: &Credential) -> Result<&str, GatewayError> {
        match cred {
            Credential::ApiKey(k) if !k.is_empty() => Ok(k.as_str()),
            _ => Err(GatewayError::MissingKey(provider)),
        }
    }

    /// Bearer auth for OpenAI-compatible APIs. Kilo's free models need no key, so none is sent,
    /// unless the server has its own Kilo key for them (`KESTREL_KILO_FREE_KEY`): keyless, every
    /// account on a server shares one IP's free allowance, and review 111 found it used up for
    /// 25 minutes. That key is only ever sent for a free model, so it never pays for anything.
    pub(crate) fn bearer(
        provider: Provider,
        model: &str,
        rb: reqwest::RequestBuilder,
        cred: &Credential,
    ) -> Result<reqwest::RequestBuilder, GatewayError> {
        match cred {
            Credential::ApiKey(k) if k.is_empty() && provider.free_without_key() => {
                Ok(match shared_free_key(provider, model) {
                    Some(key) => rb.bearer_auth(key),
                    None => rb,
                })
            }
            _ => Ok(rb.bearer_auth(Self::key(provider, cred)?)),
        }
    }

    /// API prefix for OpenAI-compatible providers, ending where "/chat/completions" goes.
    pub(crate) fn openai_api(&self, p: Provider) -> String {
        match p {
            Provider::Xai => format!("{}/v1", self.endpoints.xai),
            Provider::Kilo => self.endpoints.kilo.trim_end_matches('/').to_string(),
            Provider::Openrouter => self.endpoints.openrouter.trim_end_matches('/').to_string(),
            _ => format!("{}/v1", self.endpoints.openai),
        }
    }

    async fn stream_once(
        &self,
        req: &ChatRequest,
        cred: &Credential,
        on_delta: &mut (dyn FnMut(&str) + Send),
    ) -> Result<Usage, GatewayError> {
        let p = req.provider;
        let rb = match p {
            Provider::Anthropic => {
                let fallbacks = ANTHROPIC_FALLBACK_MODELS.contains(&req.model.as_str());
                let mut body = json!({
                    "model": req.model,
                    "max_tokens": ANTHROPIC_MAX_TOKENS,
                    "stream": true,
                    // Frozen persona + realm rules first, marked cacheable.
                    "system": [{ "type": "text", "text": req.system, "cache_control": { "type": "ephemeral" } }],
                    "messages": req.messages,
                });
                let mut rb = self
                    .http
                    .post(format!("{}/v1/messages", self.endpoints.anthropic))
                    .header("x-api-key", Self::key(p, cred)?)
                    .header("anthropic-version", ANTHROPIC_VERSION);
                if fallbacks {
                    body["fallbacks"] = json!("default");
                    rb = rb.header("anthropic-beta", "server-side-fallback-2026-07-01");
                }
                rb.json(&body)
            }
            Provider::Openai | Provider::Xai | Provider::Kilo | Provider::Openrouter => {
                let mut msgs = vec![json!({ "role": "system", "content": req.system })];
                msgs.extend(
                    req.messages
                        .iter()
                        .map(|m| json!({ "role": m.role, "content": m.content })),
                );
                Self::bearer(p, &req.model, self.http.post(format!("{}/chat/completions", self.openai_api(p))), cred)?
                    .json(&json!({ "model": req.model, "stream": true, "stream_options": { "include_usage": true }, "messages": msgs }))
            }
            Provider::Google => {
                let model = req.model.trim_start_matches("models/");
                let contents: Vec<Value> = req
                    .messages
                    .iter()
                    .map(|m| json!({ "role": if m.role == Role::User { "user" } else { "model" }, "parts": [{ "text": m.content }] }))
                    .collect();
                self.http
                    .post(format!("{}/v1beta/models/{model}:streamGenerateContent?alt=sse", self.endpoints.google))
                    .header("x-goog-api-key", Self::key(p, cred)?)
                    .json(&json!({ "contents": contents, "systemInstruction": { "parts": [{ "text": req.system }] } }))
            }
            Provider::Ollama => {
                let Credential::Endpoint(ep) = cred else {
                    return Err(GatewayError::MissingKey(p));
                };
                let mut msgs = vec![json!({ "role": "system", "content": req.system })];
                msgs.extend(
                    req.messages
                        .iter()
                        .map(|m| json!({ "role": m.role, "content": m.content })),
                );
                self.http
                    .post(format!("{ep}/api/chat"))
                    .json(&json!({ "model": req.model, "stream": true, "messages": msgs }))
            }
        };

        let resp = self.send(p, rb, cred).await?;
        let mut usage = Usage::default();
        let mut body = resp.bytes_stream();

        if p == Provider::Ollama {
            let mut lines = LineBuffer::default();
            let mut handle = |line: &str, usage: &mut Usage| -> Result<bool, GatewayError> {
                if line.trim().is_empty() {
                    return Ok(false);
                }
                let v: Value = serde_json::from_str(line).map_err(|e| GatewayError::Protocol {
                    provider: p,
                    message: e.to_string(),
                })?;
                if let Some(err) = v.get("error").and_then(Value::as_str) {
                    return Err(GatewayError::Http {
                        provider: p,
                        status: 200,
                        message: err.to_string(),
                    });
                }
                if let Some(t) = v.pointer("/message/content").and_then(Value::as_str) {
                    if !t.is_empty() {
                        on_delta(t);
                    }
                }
                if v.get("done").and_then(Value::as_bool) == Some(true) {
                    usage.input_tokens = v
                        .get("prompt_eval_count")
                        .and_then(Value::as_u64)
                        .unwrap_or(0);
                    usage.output_tokens = v.get("eval_count").and_then(Value::as_u64).unwrap_or(0);
                    return Ok(true);
                }
                Ok(false)
            };
            while let Some(chunk) = body.next().await {
                let chunk = chunk.map_err(|source| GatewayError::Network {
                    provider: p,
                    source,
                })?;
                for line in lines.push(&chunk).map_err(|m| GatewayError::Protocol {
                    provider: p,
                    message: m,
                })? {
                    if handle(&line, &mut usage)? {
                        return Ok(usage);
                    }
                }
            }
            if let Some(line) = lines.finish() {
                handle(&line, &mut usage)?;
            }
            return Ok(usage);
        }

        let mut sse = SseParser::default();
        let mut done = false;
        while let Some(chunk) = body.next().await {
            let chunk = chunk.map_err(|source| GatewayError::Network {
                provider: p,
                source,
            })?;
            let events = sse.push(&chunk).map_err(|m| GatewayError::Protocol {
                provider: p,
                message: m,
            })?;
            for ev in events {
                if self.handle_event(p, &ev.data, &mut usage, on_delta)? {
                    done = true;
                }
            }
            if done {
                break;
            }
        }
        if !done {
            for ev in sse.finish() {
                self.handle_event(p, &ev.data, &mut usage, on_delta)?;
            }
        }
        Ok(usage)
    }

    /// Returns Ok(true) when the provider signalled end-of-stream.
    fn handle_event(
        &self,
        p: Provider,
        data: &str,
        usage: &mut Usage,
        on_delta: &mut (dyn FnMut(&str) + Send),
    ) -> Result<bool, GatewayError> {
        if data == "[DONE]" {
            return Ok(true);
        }
        let v: Value = match serde_json::from_str(data) {
            Ok(v) => v,
            Err(_) => return Ok(false), // ignore keep-alives / non-JSON noise
        };
        let num = |ptr: &str| v.pointer(ptr).and_then(Value::as_u64).unwrap_or(0);
        match p {
            Provider::Anthropic => match v.get("type").and_then(Value::as_str).unwrap_or("") {
                "message_start" => {
                    usage.input_tokens = num("/message/usage/input_tokens")
                        + num("/message/usage/cache_creation_input_tokens");
                    usage.cached_tokens = num("/message/usage/cache_read_input_tokens");
                }
                "content_block_delta" => {
                    if v.pointer("/delta/type").and_then(Value::as_str) == Some("text_delta") {
                        if let Some(t) = v.pointer("/delta/text").and_then(Value::as_str) {
                            on_delta(t);
                        }
                    }
                }
                "message_delta" => {
                    usage.output_tokens = num("/usage/output_tokens").max(usage.output_tokens);
                    if v.pointer("/delta/stop_reason").and_then(Value::as_str) == Some("refusal") {
                        let cat = v
                            .pointer("/delta/stop_details/category")
                            .and_then(Value::as_str);
                        return Err(GatewayError::Refused {
                            provider: p,
                            detail: cat.map(|c| format!(" (category: {c})")).unwrap_or_default(),
                        });
                    }
                }
                "message_stop" => return Ok(true),
                "error" => {
                    let msg = v
                        .pointer("/error/message")
                        .and_then(Value::as_str)
                        .unwrap_or("stream error");
                    let kind = v
                        .pointer("/error/type")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let status = if kind == "overloaded_error" { 529 } else { 500 };
                    return Err(GatewayError::Http {
                        provider: p,
                        status,
                        message: msg.to_string(),
                    });
                }
                _ => {}
            },
            Provider::Openai | Provider::Xai | Provider::Kilo | Provider::Openrouter => {
                if let Some(msg) = v.pointer("/error/message").and_then(Value::as_str) {
                    return Err(GatewayError::Http {
                        provider: p,
                        status: 200,
                        message: msg.to_string(),
                    });
                }
                if let Some(t) = v
                    .pointer("/choices/0/delta/content")
                    .and_then(Value::as_str)
                {
                    on_delta(t);
                }
                if v.get("usage").is_some_and(|u| !u.is_null()) {
                    usage.cached_tokens = num("/usage/prompt_tokens_details/cached_tokens");
                    usage.input_tokens =
                        num("/usage/prompt_tokens").saturating_sub(usage.cached_tokens);
                    usage.output_tokens = num("/usage/completion_tokens");
                }
            }
            Provider::Google => {
                if let Some(msg) = v.pointer("/error/message").and_then(Value::as_str) {
                    return Err(GatewayError::Http {
                        provider: p,
                        status: 200,
                        message: msg.to_string(),
                    });
                }
                if let Some(parts) = v
                    .pointer("/candidates/0/content/parts")
                    .and_then(Value::as_array)
                {
                    for part in parts {
                        // Skip model "thought" parts; only surface answer text.
                        if part.get("thought").and_then(Value::as_bool) == Some(true) {
                            continue;
                        }
                        if let Some(t) = part.get("text").and_then(Value::as_str) {
                            on_delta(t);
                        }
                    }
                }
                if v.pointer("/candidates/0/finishReason")
                    .and_then(Value::as_str)
                    == Some("SAFETY")
                {
                    return Err(GatewayError::Refused {
                        provider: p,
                        detail: " (safety filter)".into(),
                    });
                }
                if v.get("usageMetadata").is_some() {
                    usage.cached_tokens = num("/usageMetadata/cachedContentTokenCount");
                    usage.input_tokens =
                        num("/usageMetadata/promptTokenCount").saturating_sub(usage.cached_tokens);
                    usage.output_tokens = num("/usageMetadata/candidatesTokenCount");
                }
            }
            Provider::Ollama => {}
        }
        Ok(false)
    }

    /// Offline fallback: the first chat model a local Ollama has, if it answers within 3s.
    pub async fn local_model(&self, cred: &Credential) -> Option<String> {
        let list = tokio::time::timeout(
            Duration::from_secs(3),
            self.list_models(Provider::Ollama, cred),
        )
        .await
        .ok()?
        .ok()?;
        list.into_iter().find(|m| !m.contains("embed"))
    }

    /// Ask the provider which models this key can use. No guessing model ids.
    pub async fn list_models(
        &self,
        provider: Provider,
        cred: &Credential,
    ) -> Result<Vec<String>, GatewayError> {
        let rb = match provider {
            Provider::Anthropic => self
                .http
                .get(format!("{}/v1/models?limit=100", self.endpoints.anthropic))
                .header("x-api-key", Self::key(provider, cred)?)
                .header("anthropic-version", ANTHROPIC_VERSION),
            Provider::Openai | Provider::Xai | Provider::Kilo | Provider::Openrouter => {
                Self::bearer(
                    provider,
                    "",
                    self.http
                        .get(format!("{}/models", self.openai_api(provider))),
                    cred,
                )?
            }
            Provider::Google => self
                .http
                .get(format!(
                    "{}/v1beta/models?pageSize=200",
                    self.endpoints.google
                ))
                .header("x-goog-api-key", Self::key(provider, cred)?),
            Provider::Ollama => {
                let Credential::Endpoint(ep) = cred else {
                    return Err(GatewayError::MissingKey(provider));
                };
                self.http.get(format!("{ep}/api/tags"))
            }
        }
        .timeout(Duration::from_secs(20));

        let resp = self.send(provider, rb, cred).await?;
        let v: Value = resp
            .json()
            .await
            .map_err(|source| GatewayError::Network { provider, source })?;
        let ids = |arr: Option<&Vec<Value>>, field: &str| -> Vec<String> {
            arr.map(|a| {
                a.iter()
                    .filter_map(|m| m.get(field).and_then(Value::as_str).map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
        };
        let mut models = match provider {
            Provider::Anthropic => ids(v.get("data").and_then(Value::as_array), "id"),
            Provider::Openai | Provider::Xai | Provider::Kilo | Provider::Openrouter => {
                ids(v.get("data").and_then(Value::as_array), "id")
                    .into_iter()
                    .filter(|id| {
                        ![
                            "embedding",
                            "whisper",
                            "tts",
                            "dall-e",
                            "moderation",
                            "transcribe",
                            "image",
                            "audio",
                            "realtime",
                            "search",
                        ]
                        .iter()
                        .any(|bad| id.contains(bad))
                    })
                    .collect()
            }
            Provider::Google => v
                .get("models")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter(|m| {
                            m.get("supportedGenerationMethods")
                                .and_then(Value::as_array)
                                .is_some_and(|g| {
                                    g.iter().any(|x| x.as_str() == Some("generateContent"))
                                })
                        })
                        .filter_map(|m| {
                            m.get("name")
                                .and_then(Value::as_str)
                                .map(|n| n.trim_start_matches("models/").to_string())
                        })
                        .collect()
                })
                .unwrap_or_default(),
            Provider::Ollama => ids(v.get("models").and_then(Value::as_array), "name"),
        };
        if provider != Provider::Anthropic {
            models.sort();
        }
        models.dedup();
        Ok(models)
    }
}

impl Default for Gateway {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn the_servers_free_key_only_goes_to_free_models() {
        std::env::set_var("KESTREL_KILO_FREE_KEY", "sk-test-free");
        assert_eq!(
            shared_free_key(Provider::Kilo, Provider::KILO_FREE_TOOL_MODEL).as_deref(),
            Some("sk-test-free")
        );
        assert!(shared_free_key(Provider::Kilo, "anthropic/claude-sonnet-4").is_none());
        assert!(shared_free_key(Provider::Openai, Provider::KILO_FREE_TOOL_MODEL).is_none());
        std::env::remove_var("KESTREL_KILO_FREE_KEY");
        assert!(shared_free_key(Provider::Kilo, Provider::KILO_FREE_TOOL_MODEL).is_none());
    }
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use zeroize::Zeroizing;

    /// Minimal one-shot HTTP server: returns `status` + `body` (chunked into tiny pieces)
    /// and hands back the raw request it received.
    async fn serve(
        status: u16,
        ctype: &'static str,
        body: String,
    ) -> (String, tokio::task::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 64 * 1024];
            let mut req = Vec::new();
            loop {
                let n = sock.read(&mut buf).await.unwrap();
                req.extend_from_slice(&buf[..n]);
                let s = String::from_utf8_lossy(&req);
                if let Some(h) = s.find("\r\n\r\n") {
                    let len = s[..h]
                        .lines()
                        .find_map(|l| {
                            l.to_ascii_lowercase()
                                .strip_prefix("content-length: ")
                                .map(|v| v.trim().parse::<usize>().unwrap())
                        })
                        .unwrap_or(0);
                    if req.len() >= h + 4 + len {
                        break;
                    }
                }
                if n == 0 {
                    break;
                }
            }
            let head = format!("HTTP/1.1 {status} X\r\ncontent-type: {ctype}\r\ntransfer-encoding: chunked\r\nconnection: close\r\n\r\n");
            sock.write_all(head.as_bytes()).await.unwrap();
            for piece in body.as_bytes().chunks(7) {
                sock.write_all(format!("{:x}\r\n", piece.len()).as_bytes())
                    .await
                    .unwrap();
                sock.write_all(piece).await.unwrap();
                sock.write_all(b"\r\n").await.unwrap();
            }
            sock.write_all(b"0\r\n\r\n").await.unwrap();
            String::from_utf8_lossy(&req).into_owned()
        });
        (format!("http://{addr}"), handle)
    }

    fn gw(base: &str) -> Gateway {
        Gateway::with_endpoints(Endpoints {
            anthropic: base.into(),
            openai: base.into(),
            google: base.into(),
            xai: base.into(),
            kilo: base.into(),
            openrouter: base.into(),
        })
    }

    fn req(p: Provider, model: &str) -> ChatRequest {
        ChatRequest {
            provider: p,
            model: model.into(),
            system: "sys".into(),
            messages: vec![ChatMessage {
                role: Role::User,
                content: "hi".into(),
            }],
        }
    }

    fn key() -> Credential {
        Credential::ApiKey(Zeroizing::new("sk-test-SECRETKEY-1234".into()))
    }

    async fn collect(
        g: &Gateway,
        r: &ChatRequest,
        c: &Credential,
    ) -> (Result<Usage, GatewayError>, String) {
        let mut out = String::new();
        let cancel = CancellationToken::new();
        let res = g
            .stream(r, c, &cancel, &mut |d: &str| out.push_str(d))
            .await;
        (res, out)
    }

    #[tokio::test]
    async fn anthropic_stream_text_usage_cache_and_headers() {
        let body = concat!(
            "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":12,\"cache_creation_input_tokens\":0,\"cache_read_input_tokens\":900}}}\n\n",
            "event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"thinking\",\"thinking\":\"\"}}\n\n",
            "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"thinking_delta\",\"thinking\":\"hidden\"}}\n\n",
            "event: ping\ndata: {\"type\":\"ping\"}\n\n",
            "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"text_delta\",\"text\":\"Hello\"}}\n\n",
            "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"text_delta\",\"text\":\", world 🦅\"}}\n\n",
            "event: message_delta\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"},\"usage\":{\"output_tokens\":7}}\n\n",
            "event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n"
        );
        let (base, srv) = serve(200, "text/event-stream", body.into()).await;
        let (res, text) = collect(
            &gw(&base),
            &req(Provider::Anthropic, "claude-opus-5-5"),
            &key(),
        )
        .await;
        let usage = res.unwrap();
        assert_eq!(text, "Hello, world 🦅");
        assert_eq!(
            usage,
            Usage {
                input_tokens: 12,
                cached_tokens: 900,
                output_tokens: 7
            }
        );
        let raw = srv.await.unwrap().to_ascii_lowercase();
        assert!(raw.contains("x-api-key: sk-test-secretkey-1234"));
        assert!(raw.contains(&format!("anthropic-version: {ANTHROPIC_VERSION}")));
        assert!(raw.contains("anthropic-beta: server-side-fallback-2026-07-01"));
        assert!(raw.contains("\"cache_control\":{\"type\":\"ephemeral\"}"));
        assert!(raw.contains("\"fallbacks\":\"default\""));
    }

    #[tokio::test]
    async fn anthropic_refusal_is_an_error() {
        let body = "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"refusal\",\"stop_details\":{\"category\":\"cyber\"}},\"usage\":{\"output_tokens\":1}}\n\n";
        let (base, _srv) = serve(200, "text/event-stream", body.into()).await;
        let (res, _) = collect(
            &gw(&base),
            &req(Provider::Anthropic, "claude-haiku-5-5"),
            &key(),
        )
        .await;
        assert!(matches!(res, Err(GatewayError::Refused { .. })));
    }

    #[tokio::test]
    async fn openai_compatible_stream_and_usage() {
        let body = concat!(
            "data: {\"choices\":[{\"delta\":{\"role\":\"assistant\"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\" there\"}}]}\n\n",
            "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":50,\"completion_tokens\":3,\"prompt_tokens_details\":{\"cached_tokens\":40}}}\n\n",
            "data: [DONE]\n\n"
        );
        let (base, srv) = serve(200, "text/event-stream", body.into()).await;
        let (res, text) = collect(&gw(&base), &req(Provider::Xai, "grok-x"), &key()).await;
        assert_eq!(text, "Hi there");
        assert_eq!(
            res.unwrap(),
            Usage {
                input_tokens: 10,
                cached_tokens: 40,
                output_tokens: 3
            }
        );
        assert!(srv
            .await
            .unwrap()
            .to_ascii_lowercase()
            .contains("authorization: bearer sk-test-secretkey-1234"));
    }

    #[tokio::test]
    async fn gemini_stream_skips_thoughts() {
        let body = concat!(
            "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"plan\",\"thought\":true},{\"text\":\"Answer\"}]}}]}\n\n",
            "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"!\"}]},\"finishReason\":\"STOP\"}],\"usageMetadata\":{\"promptTokenCount\":9,\"candidatesTokenCount\":2}}\n\n"
        );
        let (base, srv) = serve(200, "text/event-stream", body.into()).await;
        let (res, text) = collect(
            &gw(&base),
            &req(Provider::Google, "models/gemini-test"),
            &key(),
        )
        .await;
        assert_eq!(text, "Answer!");
        assert_eq!(res.unwrap().output_tokens, 2);
        assert!(srv
            .await
            .unwrap()
            .contains("/v1beta/models/gemini-test:streamGenerateContent?alt=sse"));
    }

    #[tokio::test]
    async fn ollama_ndjson_stream() {
        let body = concat!(
            "{\"message\":{\"role\":\"assistant\",\"content\":\"Lo\"},\"done\":false}\n",
            "{\"message\":{\"role\":\"assistant\",\"content\":\"cal\"},\"done\":false}\n",
            "{\"message\":{\"role\":\"assistant\",\"content\":\"\"},\"done\":true,\"prompt_eval_count\":5,\"eval_count\":2}\n"
        );
        let (base, _srv) = serve(200, "application/x-ndjson", body.into()).await;
        let cred = Credential::Endpoint(base.clone());
        let (res, text) = collect(
            &gw("http://unused"),
            &req(Provider::Ollama, "llama3.2:latest"),
            &cred,
        )
        .await;
        assert_eq!(text, "Local");
        assert_eq!(
            res.unwrap(),
            Usage {
                input_tokens: 5,
                cached_tokens: 0,
                output_tokens: 2
            }
        );
    }

    #[tokio::test]
    async fn auth_errors_are_friendly_and_never_echo_the_key() {
        let body =
            "{\"error\":{\"message\":\"invalid x-api-key sk-test-SECRETKEY-1234\"}}".to_string();
        let (base, _srv) = serve(401, "application/json", body).await;
        let (res, _) = collect(
            &gw(&base),
            &req(Provider::Anthropic, "claude-opus-5-5"),
            &key(),
        )
        .await;
        let msg = res.unwrap_err().to_string();
        assert!(msg.contains("rejected the key"), "{msg}");
        assert!(!msg.contains("SECRETKEY"));
    }

    #[tokio::test]
    async fn http_error_body_is_redacted() {
        let body =
            "{\"error\":{\"message\":\"bad model for key sk-test-SECRETKEY-1234\"}}".to_string();
        let (base, _srv) = serve(404, "application/json", body).await;
        let (res, _) = collect(&gw(&base), &req(Provider::Openai, "nope"), &key()).await;
        let msg = res.unwrap_err().to_string();
        assert!(
            msg.contains("[redacted]") && !msg.contains("SECRETKEY"),
            "{msg}"
        );
    }

    /// Serves one response per connection, in order, and reports the model each request asked for.
    async fn serve_seq(
        responses: Vec<(u16, &'static str)>,
    ) -> (String, tokio::task::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            let mut models = Vec::new();
            for (status, body) in responses {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut buf = vec![0u8; 256 * 1024];
                let mut req = Vec::new();
                loop {
                    let n = sock.read(&mut buf).await.unwrap();
                    req.extend_from_slice(&buf[..n]);
                    let s = String::from_utf8_lossy(&req);
                    if let Some(h) = s.find("\r\n\r\n") {
                        let len = s[..h]
                            .lines()
                            .find_map(|l| {
                                l.to_ascii_lowercase()
                                    .strip_prefix("content-length: ")
                                    .map(|v| v.trim().parse::<usize>().unwrap())
                            })
                            .unwrap_or(0);
                        if req.len() >= h + 4 + len {
                            let b: Value = serde_json::from_str(&s[h + 4..]).unwrap_or(Value::Null);
                            models.push(b["model"].as_str().unwrap_or("").to_string());
                            break;
                        }
                    }
                    if n == 0 {
                        break;
                    }
                }
                // 0 = a model that takes the request and never says anything.
                if status == 0 {
                    tokio::spawn(async move {
                        let _held = sock;
                        tokio::time::sleep(Duration::from_secs(30)).await;
                    });
                    continue;
                }
                let ctype = if status == 200 {
                    "text/event-stream"
                } else {
                    "application/json"
                };
                let resp = format!(
                    "HTTP/1.1 {status} X\r\ncontent-type: {ctype}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                sock.write_all(resp.as_bytes()).await.unwrap();
            }
            models
        });
        (format!("http://{addr}"), handle)
    }

    const OK_SSE: &str =
        "data: {\"choices\":[{\"delta\":{\"content\":\"Hi there\"}}]}\n\ndata: [DONE]\n\n";
    const BUSY: &str = r#"{"error":{"message":"slow down"}}"#;

    fn anon() -> Credential {
        Credential::ApiKey(Zeroizing::new(String::new()))
    }

    #[test]
    fn a_retired_free_model_is_skipped_from_then_on() {
        let gone = GatewayError::Http {
            provider: Provider::Kilo,
            status: 404,
            message: "The requested model 'test/retired:free' does not exist.".into(),
        };
        note_gone("test/retired:free", &gone);
        assert!(is_gone("test/retired:free"));
        // A busy model or the auto-router is never written off.
        note_gone("test/busy:free", &GatewayError::FreeBusy("busy".into()));
        assert!(!is_gone("test/busy:free"));
        note_gone(Provider::KILO_FREE_DEFAULT, &gone);
        assert!(!is_gone(Provider::KILO_FREE_DEFAULT));
    }

    #[tokio::test]
    async fn busy_free_model_hands_over_to_the_next_free_one() {
        let (base, srv) = serve_seq(vec![(429, BUSY), (502, "{}"), (200, OK_SSE)]).await;
        let (res, out) = collect(&gw(&base), &req(Provider::Kilo, "kilo-auto/free"), &anon()).await;
        res.unwrap();
        assert_eq!(out, "Hi there");
        let models = srv.await.unwrap();
        assert_eq!(models[0], "kilo-auto/free");
        assert_eq!(&models[1..], &Provider::KILO_FREE_FALLBACKS[..2]);
    }

    #[tokio::test]
    async fn every_free_model_unavailable_reads_as_busy_not_a_raw_503() {
        let n = 1 + Provider::KILO_FREE_FALLBACKS.len();
        let (base, _srv) = serve_seq(vec![(503, "{}"); n * 3]).await;
        let (res, _) = collect(&gw(&base), &req(Provider::Kilo, "kilo-auto/free"), &anon()).await;
        let e = res.unwrap_err();
        assert!(matches!(e, GatewayError::FreeBusy(_)), "{e}");
        assert!(e.to_string().contains("free models are busy"));
    }

    #[tokio::test]
    async fn agent_turn_survives_a_busy_free_model_and_keeps_the_one_that_answered() {
        let (base, srv) = serve_seq(vec![(503, "{}"), (200, OK_SSE)]).await;
        let mut out = String::new();
        let (turn, used) = gw(&base)
            .turn_resilient(
                Provider::Kilo,
                Provider::KILO_FREE_TOOL_MODEL,
                "sys",
                &[json!({ "role": "user", "content": "hi" })],
                &[],
                &anon(),
                &mut |d: &str| out.push_str(d),
            )
            .await
            .unwrap();
        assert_eq!(turn.text, "Hi there");
        assert_eq!(used, Provider::KILO_FREE_FALLBACKS[1]);
        assert_eq!(srv.await.unwrap()[0], Provider::KILO_FREE_TOOL_MODEL);
    }

    #[tokio::test]
    async fn a_silent_free_model_hands_over_instead_of_hanging() {
        let (base, srv) = serve_seq(vec![(0, ""), (200, OK_SSE)]).await;
        let mut out = String::new();
        let started = std::time::Instant::now();
        let (turn, used) = gw(&base)
            .turn_resilient(
                Provider::Kilo,
                Provider::KILO_FREE_TOOL_MODEL,
                "sys",
                &[json!({ "role": "user", "content": "hi" })],
                &[],
                &anon(),
                &mut |d: &str| out.push_str(d),
            )
            .await
            .unwrap();
        assert_eq!(turn.text, "Hi there");
        assert_eq!(used, Provider::KILO_FREE_FALLBACKS[1]);
        assert!(started.elapsed() < Duration::from_secs(5));
        srv.await.unwrap();
    }

    #[tokio::test]
    async fn agent_turn_retries_a_hiccup_on_your_own_key_without_switching_models() {
        let (base, srv) = serve_seq(vec![(502, "{}"), (200, OK_SSE)]).await;
        let (turn, used) = gw(&base)
            .turn_resilient(
                Provider::Kilo,
                "anthropic/claude-sonnet-5-5",
                "sys",
                &[json!({ "role": "user", "content": "hi" })],
                &[],
                &key(),
                &mut |_: &str| {},
            )
            .await
            .unwrap();
        assert_eq!(turn.text, "Hi there");
        assert_eq!(used, "anthropic/claude-sonnet-5-5");
        assert_eq!(srv.await.unwrap(), vec!["anthropic/claude-sonnet-5-5"; 2]);
    }

    #[tokio::test]
    async fn keyless_kilo_rate_limit_says_how_to_get_your_own_key() {
        let (base, _srv) = serve(
            429,
            "application/json",
            r#"{"error":{"message":"slow down"}}"#.into(),
        )
        .await;
        let anon = Credential::ApiKey(Zeroizing::new(String::new()));
        let (res, _) = collect(&gw(&base), &req(Provider::Kilo, "kilo-auto/free"), &anon).await;
        let msg = res.unwrap_err().to_string();
        assert!(
            msg.contains("kilo.ai") && msg.contains("Settings → AI models"),
            "{msg}"
        );
    }

    #[tokio::test]
    async fn rejects_hostile_model_ids_before_any_request() {
        let g = gw("http://127.0.0.1:9");
        for bad in ["", "../../etc", "a b", "x?y=1"] {
            let (res, _) = collect(&g, &req(Provider::Google, bad), &key()).await;
            assert!(matches!(res, Err(GatewayError::BadRequest(_))), "{bad}");
        }
    }

    #[tokio::test]
    async fn cancellation_stops_the_stream() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            let (_sock, _) = listener.accept().await.unwrap();
            tokio::time::sleep(Duration::from_secs(30)).await; // never answers
        });
        let g = gw(&base);
        let cancel = CancellationToken::new();
        let c2 = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(100)).await;
            c2.cancel();
        });
        let r = req(Provider::Openai, "m");
        let res = tokio::time::timeout(
            Duration::from_secs(5),
            g.stream(&r, &key(), &cancel, &mut |_: &str| {}),
        )
        .await
        .unwrap();
        assert!(matches!(res, Err(GatewayError::Cancelled)));
    }

    #[tokio::test]
    async fn missing_key_for_cloud_provider() {
        let g = gw("http://127.0.0.1:9");
        let (res, _) = collect(
            &g,
            &req(Provider::Openai, "m"),
            &Credential::Endpoint("x".into()),
        )
        .await;
        assert!(matches!(
            res,
            Err(GatewayError::MissingKey(Provider::Openai))
        ));
    }

    #[tokio::test]
    async fn lists_models() {
        let body =
            "{\"data\":[{\"id\":\"claude-opus-5-5\"},{\"id\":\"claude-haiku-5-5\"}]}".to_string();
        let (base, _srv) = serve(200, "application/json", body).await;
        let models = gw(&base)
            .list_models(Provider::Anthropic, &key())
            .await
            .unwrap();
        assert_eq!(models, vec!["claude-opus-5-5", "claude-haiku-5-5"]);
    }

    #[tokio::test]
    async fn embeddings_parse_for_each_provider() {
        let texts = vec!["a".to_string(), "b".to_string()];
        let (base, req) = serve(
            200,
            "application/json",
            r#"{"embeddings":[[0.1,0.2],[0.3,0.4]]}"#.into(),
        )
        .await;
        let v = gw(&base)
            .embed(
                Provider::Ollama,
                &Credential::Endpoint(base.clone()),
                "nomic-embed-text",
                &texts,
            )
            .await
            .unwrap();
        assert_eq!(v, vec![vec![0.1, 0.2], vec![0.3, 0.4]]);
        assert!(req.await.unwrap().starts_with("POST /api/embed"));

        let (base, req) = serve(
            200,
            "application/json",
            r#"{"data":[{"embedding":[1.0]},{"embedding":[2.0]}]}"#.into(),
        )
        .await;
        let v = gw(&base)
            .embed(Provider::Openai, &key(), "text-embedding-3-small", &texts)
            .await
            .unwrap();
        assert_eq!(v, vec![vec![1.0], vec![2.0]]);
        let raw = req.await.unwrap();
        assert!(raw.starts_with("POST /v1/embeddings"));
        assert!(raw
            .to_ascii_lowercase()
            .contains("authorization: bearer sk-test"));

        let (base, req) = serve(
            200,
            "application/json",
            r#"{"embeddings":[{"values":[0.5]},{"values":[0.6]}]}"#.into(),
        )
        .await;
        let v = gw(&base)
            .embed(Provider::Google, &key(), "gemini-embedding-001", &texts)
            .await
            .unwrap();
        assert_eq!(v.len(), 2);
        assert!(req
            .await
            .unwrap()
            .starts_with("POST /v1beta/models/gemini-embedding-001:batchEmbedContents"));

        // A short or malformed response is an error, never a silent misalignment.
        let (base, _req) = serve(200, "application/json", r#"{"embeddings":[[0.1]]}"#.into()).await;
        assert!(gw(&base)
            .embed(
                Provider::Ollama,
                &Credential::Endpoint(base.clone()),
                "m",
                &texts
            )
            .await
            .is_err());
        assert!(gw("http://x")
            .embed(Provider::Anthropic, &key(), "m", &texts)
            .await
            .is_err());
        assert!(gw("http://x")
            .embed(Provider::Openai, &key(), "../../x", &texts)
            .await
            .is_err());
    }

    #[tokio::test]
    async fn offline_fallback_picks_a_local_chat_model() {
        let (base, _req) = serve(
            200,
            "application/json",
            r#"{"models":[{"name":"nomic-embed-text:latest"},{"name":"llama3.2:latest"}]}"#.into(),
        )
        .await;
        let m = gw(&base)
            .local_model(&Credential::Endpoint(base.clone()))
            .await;
        assert_eq!(
            m.as_deref(),
            Some("llama3.2:latest"),
            "embedding models are skipped"
        );
        let started = std::time::Instant::now();
        assert_eq!(
            gw("http://127.0.0.1:9")
                .local_model(&Credential::Endpoint("http://127.0.0.1:9".into()))
                .await,
            None
        );
        assert!(
            started.elapsed() < std::time::Duration::from_secs(5),
            "never stalls a chat"
        );
    }

    #[tokio::test]
    async fn kilo_gateway_uses_its_own_paths_and_the_users_key() {
        let (base, mreq) = serve(
            200,
            "application/json",
            r#"{"data":[{"id":"z-ai/glm-5:free"},{"id":"anthropic/claude-sonnet-5-5"}]}"#.into(),
        )
        .await;
        let models = gw(&base).list_models(Provider::Kilo, &key()).await.unwrap();
        assert!(
            models.contains(&"z-ai/glm-5:free".to_string()),
            "{models:?}"
        );
        let raw = mreq.await.unwrap();
        assert!(raw.starts_with("GET /models"), "{raw}");
        assert!(raw
            .to_ascii_lowercase()
            .contains("authorization: bearer sk-test"));
        let sse = "data: {\"choices\":[{\"delta\":{\"content\":\"hi\"}}]}\n\ndata: [DONE]\n\n"
            .to_string();
        let (base, sreq) = serve(200, "text/event-stream", sse).await;
        let (res, text) =
            collect(&gw(&base), &req(Provider::Kilo, "z-ai/glm-5:free"), &key()).await;
        assert!(res.is_ok(), "{res:?}");
        assert_eq!(text, "hi");
        assert!(sreq.await.unwrap().starts_with("POST /chat/completions"));
        assert_eq!(Provider::for_model("z-ai/glm-5:free"), Some(Provider::Kilo));
        assert_eq!(
            Provider::for_model("llama3.2:latest"),
            Some(Provider::Ollama)
        );
    }
}
