//! One model turn *with tools*: stream text, collect tool calls, and return the
//! provider-native assistant message so the agent loop can append tool results
//! and continue. Anthropic and OpenAI-compatible (OpenAI, xAI) are supported.

use crate::gateway::{valid_model, Gateway, GatewayError, Usage, ANTHROPIC_VERSION};
use crate::provider::Provider;
use crate::sse::SseParser;
use crate::vault::Credential;
use futures_util::StreamExt;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

#[derive(Clone)]
pub struct ToolSpec {
    /// Static for built-in tools, owned for MCP tools discovered at runtime.
    pub name: std::borrow::Cow<'static, str>,
    pub description: std::borrow::Cow<'static, str>,
    pub schema: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub input: Value,
}

pub struct Turn {
    /// Provider-native assistant message to append to the conversation.
    pub assistant: Value,
    pub calls: Vec<ToolCall>,
    pub usage: Usage,
    pub text: String,
}

pub fn supports_tools(p: Provider) -> bool {
    matches!(
        p,
        Provider::Anthropic
            | Provider::Openai
            | Provider::Xai
            | Provider::Kilo
            | Provider::Openrouter
            | Provider::Ollama
    )
}

/// Ollama answers this way for models without tool support; we fall back to plain chat.
pub fn is_no_tools_error(e: &GatewayError) -> bool {
    matches!(e, GatewayError::Http { message, .. } if message.contains("does not support tools"))
}

pub fn text_message(role: &str, text: &str) -> Value {
    json!({ "role": role, "content": text })
}

/// Two message formats travel the agent loop: Anthropic's content blocks and the
/// OpenAI-compatible one (OpenAI, xAI, Kilo, OpenRouter). Ollama has its own and isn't mixed.
pub fn same_format(a: Provider, b: Provider) -> bool {
    let anth = |p: Provider| p == Provider::Anthropic;
    a == b || (anth(a) == anth(b) && a != Provider::Ollama && b != Provider::Ollama)
}

/// A conversation in `from`'s format, rewritten for `to` (so Auto can switch models
/// mid-reply). Text, tool calls and tool results carry over; Anthropic thinking blocks,
/// which only Anthropic can read, are dropped.
pub fn convert_messages(messages: Vec<Value>, from: Provider, to: Provider) -> Vec<Value> {
    if same_format(from, to) {
        return messages;
    }
    let text_of = |v: &Value| -> String {
        match v {
            Value::String(s) => s.clone(),
            Value::Array(a) => a
                .iter()
                .filter_map(|b| match b.get("type").and_then(Value::as_str) {
                    Some("text") => b.get("text").and_then(Value::as_str).map(str::to_string),
                    _ => b.as_str().map(str::to_string),
                })
                .collect::<Vec<_>>()
                .join("\n"),
            Value::Null => String::new(),
            other => other.to_string(),
        }
    };
    let mut out: Vec<Value> = Vec::new();
    if to == Provider::Anthropic {
        // OpenAI-compatible → Anthropic.
        for m in messages {
            let role = m.get("role").and_then(Value::as_str).unwrap_or("user");
            match role {
                "tool" => {
                    let block = json!({
                        "type": "tool_result",
                        "tool_use_id": m.get("tool_call_id").and_then(Value::as_str).unwrap_or(""),
                        "content": text_of(m.get("content").unwrap_or(&Value::Null)),
                    });
                    // Consecutive results go in one user turn.
                    let joined = out.last_mut().is_some_and(|last| {
                        last["role"] == "user"
                            && last["content"].as_array().is_some_and(|a| {
                                a.iter().all(|b| b["type"] == "tool_result")
                            })
                    });
                    if joined {
                        if let Some(a) = out.last_mut().and_then(|l| l["content"].as_array_mut()) {
                            a.push(block);
                        }
                    } else {
                        out.push(json!({ "role": "user", "content": [block] }));
                    }
                }
                "assistant" => {
                    let text = text_of(m.get("content").unwrap_or(&Value::Null));
                    let calls = m.get("tool_calls").and_then(Value::as_array).cloned().unwrap_or_default();
                    if calls.is_empty() {
                        out.push(json!({ "role": "assistant", "content": text }));
                        continue;
                    }
                    let mut blocks = Vec::new();
                    if !text.trim().is_empty() {
                        blocks.push(json!({ "type": "text", "text": text }));
                    }
                    for c in calls {
                        let args = c.pointer("/function/arguments");
                        let input = match args {
                            Some(Value::String(s)) => serde_json::from_str(s).unwrap_or(json!({})),
                            Some(v @ Value::Object(_)) => v.clone(),
                            _ => json!({}),
                        };
                        blocks.push(json!({
                            "type": "tool_use",
                            "id": c.get("id").and_then(Value::as_str).unwrap_or(""),
                            "name": c.pointer("/function/name").and_then(Value::as_str).unwrap_or(""),
                            "input": input,
                        }));
                    }
                    out.push(json!({ "role": "assistant", "content": blocks }));
                }
                _ => out.push(json!({ "role": "user", "content": text_of(m.get("content").unwrap_or(&Value::Null)) })),
            }
        }
    } else {
        // Anthropic → OpenAI-compatible.
        for m in messages {
            let role = m.get("role").and_then(Value::as_str).unwrap_or("user");
            let content = m.get("content").cloned().unwrap_or(Value::Null);
            let Some(blocks) = content.as_array() else {
                out.push(json!({ "role": role, "content": text_of(&content) }));
                continue;
            };
            if role == "assistant" {
                let text = text_of(&content);
                let calls: Vec<Value> = blocks
                    .iter()
                    .filter(|b| b["type"] == "tool_use")
                    .map(|b| json!({
                        "id": b.get("id").and_then(Value::as_str).unwrap_or(""),
                        "type": "function",
                        "function": {
                            "name": b.get("name").and_then(Value::as_str).unwrap_or(""),
                            "arguments": b.get("input").cloned().unwrap_or(json!({})).to_string(),
                        }
                    }))
                    .collect();
                let mut msg = json!({ "role": "assistant", "content": if text.is_empty() { Value::Null } else { json!(text) } });
                if !calls.is_empty() {
                    msg["tool_calls"] = json!(calls);
                }
                out.push(msg);
            } else {
                let mut text = Vec::new();
                for b in blocks {
                    if b["type"] == "tool_result" {
                        out.push(json!({
                            "role": "tool",
                            "tool_call_id": b.get("tool_use_id").and_then(Value::as_str).unwrap_or(""),
                            "content": text_of(b.get("content").unwrap_or(&Value::Null)),
                        }));
                    } else if let Some(t) = b.get("text").and_then(Value::as_str) {
                        text.push(t.to_string());
                    }
                }
                if !text.is_empty() {
                    out.push(json!({ "role": "user", "content": text.join("\n") }));
                }
            }
        }
    }
    out
}

/// Provider-native message(s) carrying tool results.
pub fn tool_results(
    p: Provider,
    results: &[(String, String, bool)],
    names: &[String],
) -> Vec<Value> {
    match p {
        Provider::Ollama => results
            .iter()
            .zip(names)
            .map(|((_, out, _), name)| json!({ "role": "tool", "content": out, "tool_name": name }))
            .collect(),
        Provider::Anthropic => vec![json!({
            "role": "user",
            "content": results.iter().map(|(id, out, err)| json!({
                "type": "tool_result", "tool_use_id": id, "content": out, "is_error": err
            })).collect::<Vec<_>>()
        })],
        _ => results
            .iter()
            .map(|(id, out, _)| json!({ "role": "tool", "tool_call_id": id, "content": out }))
            .collect(),
    }
}

/// How long a keyless free model may stay completely silent before the next free one takes over.
const FREE_SILENCE: std::time::Duration = if cfg!(test) {
    std::time::Duration::from_millis(400)
} else {
    std::time::Duration::from_secs(75)
};

impl Gateway {
    /// [`Gateway::turn`] that rides out a busy provider. Transient failures (429, 5xx, a
    /// dropped connection) are retried before any text is shown; on Kilo's free tier a busy
    /// or failing model hands over to the next free one. Returns the model that answered,
    /// so the rest of the conversation stays on a model that works.
    #[allow(clippy::too_many_arguments)]
    pub async fn turn_resilient(
        &self,
        p: Provider,
        model: &str,
        system: &str,
        messages: &[Value],
        tools: &[ToolSpec],
        cred: &Credential,
        on_delta: &mut (dyn FnMut(&str) + Send),
    ) -> Result<(Turn, String), GatewayError> {
        let chain = crate::gateway::free_chain(p, model, cred);
        let mut current = model.to_string();
        let mut next = 0usize;
        let mut attempt = 0u32;
        let mut busy: Option<GatewayError> = None;
        let mut rounds = 0u32;
        loop {
            let mut emitted = false;
            // Anything at all from the model (text or a tool starting) means it's alive.
            let alive = std::sync::atomic::AtomicBool::new(false);
            let res = {
                let mut sink = |d: &str| {
                    alive.store(true, std::sync::atomic::Ordering::Relaxed);
                    // A tool-start mark isn't text the person saw: a retry stays possible.
                    if parse_tool_mark(d).is_none() {
                        emitted = true;
                    }
                    on_delta(d);
                };
                let fut = self.turn(p, &current, system, messages, tools, cred, &mut sink);
                // A free model that sends nothing for a long time hands over to the next
                // free one instead of leaving the person watching a spinner.
                let silent = async {
                    tokio::time::sleep(FREE_SILENCE).await;
                    if next >= chain.len() || alive.load(std::sync::atomic::Ordering::Relaxed) {
                        std::future::pending::<()>().await;
                    }
                };
                tokio::select! {
                    r = fut => r,
                    _ = silent => Err(GatewayError::FreeBusy(
                        "The free model didn't start answering in time.".into(),
                    )),
                }
            };
            let e = match res {
                Ok(t) => return Ok((t, current)),
                Err(e) => e,
            };
            println!("[gateway] {p} {current} failed: {e}");
            crate::gateway::note_gone(&current, &e);
            if emitted || matches!(e, GatewayError::Cancelled) {
                return Err(e);
            }
            if next < chain.len() && crate::gateway::switches_free_model(&e) {
                if busy.is_none() && matches!(e, GatewayError::FreeBusy(_)) {
                    busy = Some(e);
                }
                current = chain[next].to_string();
                next += 1;
                tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                continue;
            }
            // Every free model was busy: wait a little and go round them again before telling
            // anyone (a first message that fails with "get your own key" loses the customer).
            if !chain.is_empty()
                && rounds < 2
                && (busy.is_some() || matches!(e, GatewayError::FreeBusy(_)))
            {
                rounds += 1;
                tokio::time::sleep(std::time::Duration::from_secs(4 * u64::from(rounds))).await;
                current = model.to_string();
                next = 0;
                continue;
            }
            if e.retryable() && attempt < 2 {
                attempt += 1;
                tokio::time::sleep(std::time::Duration::from_millis(
                    600 * 3u64.pow(attempt - 1),
                ))
                .await;
                continue;
            }
            return Err(crate::gateway::prefer_busy(busy, e, false));
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn turn(
        &self,
        p: Provider,
        model: &str,
        system: &str,
        messages: &[Value],
        tools: &[ToolSpec],
        cred: &Credential,
        on_delta: &mut (dyn FnMut(&str) + Send),
    ) -> Result<Turn, GatewayError> {
        if !valid_model(model) {
            return Err(GatewayError::BadRequest(format!(
                "'{model}' isn't a valid model id."
            )));
        }
        let rb = match p {
            Provider::Anthropic => {
                let tools: Vec<Value> = tools
                    .iter()
                    .map(|t| json!({ "name": t.name, "description": t.description, "input_schema": t.schema }))
                    .collect();
                self.http
                    .post(format!("{}/v1/messages", self.endpoints.anthropic))
                    .header("x-api-key", Self::key(p, cred)?)
                    .header("anthropic-version", ANTHROPIC_VERSION)
                    .json(&json!({
                        "model": model,
                        "max_tokens": 64_000,
                        "stream": true,
                        "system": [{ "type": "text", "text": system, "cache_control": { "type": "ephemeral" } }],
                        "tools": tools,
                        "messages": messages,
                    }))
            }
            Provider::Openai | Provider::Xai | Provider::Kilo | Provider::Openrouter => {
                let tools: Vec<Value> = tools
                    .iter()
                    .map(|t| json!({ "type": "function", "function": { "name": t.name, "description": t.description, "parameters": t.schema } }))
                    .collect();
                let mut msgs = vec![json!({ "role": "system", "content": system })];
                msgs.extend(messages.iter().cloned());
                Self::bearer(p, model, self.http.post(format!("{}/chat/completions", self.openai_api(p))), cred)?
                    .json(&json!({ "model": model, "stream": true, "stream_options": { "include_usage": true }, "messages": msgs, "tools": tools }))
            }
            Provider::Ollama => {
                let Credential::Endpoint(ep) = cred else {
                    return Err(GatewayError::MissingKey(p));
                };
                let tools: Vec<Value> = tools
                    .iter()
                    .map(|t| json!({ "type": "function", "function": { "name": t.name, "description": t.description, "parameters": t.schema } }))
                    .collect();
                let mut msgs = vec![json!({ "role": "system", "content": system })];
                msgs.extend(messages.iter().cloned());
                self.http.post(format!("{ep}/api/chat")).json(
                    &json!({ "model": model, "stream": true, "messages": msgs, "tools": tools }),
                )
            }
            _ => {
                return Err(GatewayError::BadRequest(format!(
                    "{p} models can chat, but tools need Claude, GPT, Grok or Ollama for now."
                )))
            }
        };

        let resp = self.send(p, rb, cred).await?;
        let mut body = resp.bytes_stream();
        let mut st = TurnState::default();
        if p == Provider::Ollama {
            let mut lines = crate::sse::LineBuffer::default();
            'nd: while let Some(chunk) = body.next().await {
                let chunk = chunk.map_err(|source| GatewayError::Network {
                    provider: p,
                    source,
                })?;
                for line in lines.push(&chunk).map_err(|m| GatewayError::Protocol {
                    provider: p,
                    message: m,
                })? {
                    if st.handle_ollama(&line, on_delta)? {
                        break 'nd;
                    }
                }
            }
            if let Some(line) = lines.finish() {
                st.handle_ollama(&line, on_delta)?;
            }
            return st.finish(p);
        }
        let mut sse = SseParser::default();
        'read: while let Some(chunk) = body.next().await {
            let chunk = chunk.map_err(|source| GatewayError::Network {
                provider: p,
                source,
            })?;
            for ev in sse.push(&chunk).map_err(|m| GatewayError::Protocol {
                provider: p,
                message: m,
            })? {
                if st.handle(p, &ev.data, on_delta)? {
                    break 'read;
                }
            }
        }
        for ev in sse.finish() {
            st.handle(p, &ev.data, on_delta)?;
        }
        st.finish(p)
    }
}

/// Sent through `on_delta` (never shown as text) the moment the model starts a tool call:
/// `TOOL_MARK` + id + `TOOL_MARK` + name. Lets the chat show the step while its input is
/// still being written (an app's whole source can take 20+ seconds).
pub const TOOL_MARK: char = '\u{1}';

pub fn tool_mark(id: &str, name: &str) -> String {
    format!("{TOOL_MARK}{id}{TOOL_MARK}{name}")
}

/// (id, name) when `delta` is a tool-start mark rather than text.
pub fn parse_tool_mark(delta: &str) -> Option<(&str, &str)> {
    delta.strip_prefix(TOOL_MARK)?.split_once(TOOL_MARK)
}

#[derive(Default)]
struct TurnState {
    ollama_calls: Vec<Value>,
    usage: Usage,
    text: String,
    // Anthropic: raw content blocks by index (thinking + signatures preserved verbatim).
    blocks: BTreeMap<u64, Value>,
    partial: BTreeMap<u64, String>,
    // OpenAI: tool call fragments by index.
    oa_calls: BTreeMap<u64, (String, String, String)>,
    oa_marked: Vec<u64>,
}

impl TurnState {
    fn handle_ollama(
        &mut self,
        line: &str,
        on_delta: &mut (dyn FnMut(&str) + Send),
    ) -> Result<bool, GatewayError> {
        if line.trim().is_empty() {
            return Ok(false);
        }
        let v: Value = serde_json::from_str(line).map_err(|e| GatewayError::Protocol {
            provider: Provider::Ollama,
            message: e.to_string(),
        })?;
        if let Some(err) = v.get("error").and_then(Value::as_str) {
            return Err(GatewayError::Http {
                provider: Provider::Ollama,
                status: 400,
                message: err.to_string(),
            });
        }
        if let Some(t) = v.pointer("/message/content").and_then(Value::as_str) {
            if !t.is_empty() {
                self.text.push_str(t);
                on_delta(t);
            }
        }
        if let Some(calls) = v.pointer("/message/tool_calls").and_then(Value::as_array) {
            self.ollama_calls.extend(calls.iter().cloned());
        }
        if v.get("done").and_then(Value::as_bool) == Some(true) {
            self.usage.input_tokens = v
                .get("prompt_eval_count")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            self.usage.output_tokens = v.get("eval_count").and_then(Value::as_u64).unwrap_or(0);
            return Ok(true);
        }
        Ok(false)
    }

    fn handle(
        &mut self,
        p: Provider,
        data: &str,
        on_delta: &mut (dyn FnMut(&str) + Send),
    ) -> Result<bool, GatewayError> {
        if data == "[DONE]" {
            return Ok(true);
        }
        let Ok(v) = serde_json::from_str::<Value>(data) else {
            return Ok(false);
        };
        let num = |ptr: &str| v.pointer(ptr).and_then(Value::as_u64).unwrap_or(0);
        if p == Provider::Anthropic {
            let idx = v.get("index").and_then(Value::as_u64).unwrap_or(0);
            match v.get("type").and_then(Value::as_str).unwrap_or("") {
                "message_start" => {
                    self.usage.input_tokens = num("/message/usage/input_tokens")
                        + num("/message/usage/cache_creation_input_tokens");
                    self.usage.cached_tokens = num("/message/usage/cache_read_input_tokens");
                }
                "content_block_start" => {
                    if let Some(b) = v.get("content_block") {
                        if b.get("type").and_then(Value::as_str) == Some("tool_use") {
                            let s = |k: &str| b.get(k).and_then(Value::as_str).unwrap_or("");
                            on_delta(&tool_mark(s("id"), s("name")));
                        }
                        self.blocks.insert(idx, b.clone());
                    }
                }
                "content_block_delta" => {
                    let d = v.get("delta").cloned().unwrap_or(Value::Null);
                    let block = self
                        .blocks
                        .entry(idx)
                        .or_insert_with(|| json!({ "type": "text", "text": "" }));
                    let append = |b: &mut Value, field: &str, s: &str| {
                        let cur = b
                            .get(field)
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        b[field] = Value::String(cur + s);
                    };
                    match d.get("type").and_then(Value::as_str).unwrap_or("") {
                        "text_delta" => {
                            let t = d.get("text").and_then(Value::as_str).unwrap_or("");
                            append(block, "text", t);
                            self.text.push_str(t);
                            on_delta(t);
                        }
                        "thinking_delta" => append(
                            block,
                            "thinking",
                            d.get("thinking").and_then(Value::as_str).unwrap_or(""),
                        ),
                        "signature_delta" => append(
                            block,
                            "signature",
                            d.get("signature").and_then(Value::as_str).unwrap_or(""),
                        ),
                        "input_json_delta" => {
                            self.partial.entry(idx).or_default().push_str(
                                d.get("partial_json").and_then(Value::as_str).unwrap_or(""),
                            )
                        }
                        _ => {}
                    }
                }
                "content_block_stop" => {
                    if let Some(json) = self.partial.remove(&idx) {
                        let input = if json.trim().is_empty() {
                            json!({})
                        } else {
                            serde_json::from_str(&json).unwrap_or(json!({ "_invalid_json": json }))
                        };
                        if let Some(b) = self.blocks.get_mut(&idx) {
                            b["input"] = input;
                        }
                    }
                }
                "message_delta" => {
                    self.usage.output_tokens =
                        num("/usage/output_tokens").max(self.usage.output_tokens);
                    if v.pointer("/delta/stop_reason").and_then(Value::as_str) == Some("refusal") {
                        return Err(GatewayError::Refused {
                            provider: p,
                            detail: String::new(),
                        });
                    }
                }
                "message_stop" => return Ok(true),
                "error" => {
                    let msg = v
                        .pointer("/error/message")
                        .and_then(Value::as_str)
                        .unwrap_or("stream error")
                        .to_string();
                    return Err(GatewayError::Http {
                        provider: p,
                        status: 500,
                        message: msg,
                    });
                }
                _ => {}
            }
        } else {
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
                self.text.push_str(t);
                on_delta(t);
            }
            if let Some(calls) = v
                .pointer("/choices/0/delta/tool_calls")
                .and_then(Value::as_array)
            {
                for c in calls {
                    let i = c.get("index").and_then(Value::as_u64).unwrap_or(0);
                    let e = self.oa_calls.entry(i).or_default();
                    if let Some(id) = c.get("id").and_then(Value::as_str) {
                        e.0 = id.to_string();
                    }
                    if let Some(n) = c.pointer("/function/name").and_then(Value::as_str) {
                        e.1.push_str(n);
                    }
                    if let Some(a) = c.pointer("/function/arguments").and_then(Value::as_str) {
                        e.2.push_str(a);
                    }
                    if !e.0.is_empty() && !e.1.is_empty() && !self.oa_marked.contains(&i) {
                        self.oa_marked.push(i);
                        on_delta(&tool_mark(&e.0, &e.1));
                    }
                }
            }
            if v.get("usage").is_some_and(|u| !u.is_null()) {
                self.usage.cached_tokens = num("/usage/prompt_tokens_details/cached_tokens");
                self.usage.input_tokens =
                    num("/usage/prompt_tokens").saturating_sub(self.usage.cached_tokens);
                self.usage.output_tokens = num("/usage/completion_tokens");
            }
        }
        Ok(false)
    }

    fn finish(self, p: Provider) -> Result<Turn, GatewayError> {
        if p == Provider::Ollama {
            let calls = self
                .ollama_calls
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    let args = c
                        .pointer("/function/arguments")
                        .cloned()
                        .unwrap_or(json!({}));
                    // Some models send arguments as a JSON string instead of an object.
                    let input = match args {
                        Value::String(s) => {
                            serde_json::from_str(&s).unwrap_or(json!({ "_invalid_json": s }))
                        }
                        other => other,
                    };
                    ToolCall {
                        id: format!("ollama_{i}"),
                        name: c
                            .pointer("/function/name")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string(),
                        input,
                    }
                })
                .collect();
            let mut msg = json!({ "role": "assistant", "content": self.text });
            if !self.ollama_calls.is_empty() {
                msg["tool_calls"] = json!(self.ollama_calls);
            }
            return Ok(Turn {
                assistant: msg,
                calls,
                usage: self.usage,
                text: self.text,
            });
        }
        if p == Provider::Anthropic {
            let blocks: Vec<Value> = self.blocks.into_values().collect();
            let calls = blocks
                .iter()
                .filter(|b| b.get("type").and_then(Value::as_str) == Some("tool_use"))
                .map(|b| ToolCall {
                    id: b
                        .get("id")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    name: b
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    input: b.get("input").cloned().unwrap_or(json!({})),
                })
                .collect();
            return Ok(Turn {
                assistant: json!({ "role": "assistant", "content": blocks }),
                calls,
                usage: self.usage,
                text: self.text,
            });
        }
        let calls: Vec<ToolCall> = self
            .oa_calls
            .values()
            .map(|(id, name, args)| ToolCall {
                id: id.clone(),
                name: name.clone(),
                input: serde_json::from_str(if args.trim().is_empty() { "{}" } else { args })
                    .unwrap_or(json!({ "_invalid_json": args })),
            })
            .collect();
        let mut msg = Map::new();
        msg.insert("role".into(), json!("assistant"));
        msg.insert(
            "content".into(),
            if self.text.is_empty() {
                Value::Null
            } else {
                json!(self.text)
            },
        );
        if !calls.is_empty() {
            msg.insert(
                "tool_calls".into(),
                json!(self
                    .oa_calls
                    .values()
                    .map(|(id, name, args)| json!({ "id": id, "type": "function", "function": { "name": name, "arguments": args } }))
                    .collect::<Vec<_>>()),
            );
        }
        Ok(Turn {
            assistant: Value::Object(msg),
            calls,
            usage: self.usage,
            text: self.text,
        })
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn conversations_cross_formats_and_back() {
        let anth = vec![
            json!({ "role": "user", "content": "find suppliers" }),
            json!({ "role": "assistant", "content": [
                { "type": "thinking", "thinking": "hmm", "signature": "s" },
                { "type": "text", "text": "Searching." },
                { "type": "tool_use", "id": "toolu_1", "name": "web_search", "input": { "query": "wax" } }
            ]}),
            json!({ "role": "user", "content": [
                { "type": "tool_result", "tool_use_id": "toolu_1", "content": "3 results", "is_error": false }
            ]}),
        ];
        let oa = convert_messages(anth.clone(), Provider::Anthropic, Provider::Openrouter);
        assert_eq!(oa.len(), 3);
        assert_eq!(oa[1]["content"], "Searching.");
        assert_eq!(oa[1]["tool_calls"][0]["function"]["name"], "web_search");
        assert_eq!(
            oa[1]["tool_calls"][0]["function"]["arguments"],
            "{\"query\":\"wax\"}"
        );
        assert_eq!(
            oa[2],
            json!({ "role": "tool", "tool_call_id": "toolu_1", "content": "3 results" })
        );
        let back = convert_messages(oa, Provider::Openrouter, Provider::Anthropic);
        assert_eq!(
            back[1]["content"][0],
            json!({ "type": "text", "text": "Searching." })
        );
        assert_eq!(back[1]["content"][1]["input"]["query"], "wax");
        assert_eq!(back[2]["content"][0]["tool_use_id"], "toolu_1");
        // Same format: untouched.
        assert_eq!(
            convert_messages(anth.clone(), Provider::Anthropic, Provider::Anthropic),
            anth
        );
        assert!(same_format(Provider::Kilo, Provider::Openrouter));
        assert!(!same_format(Provider::Kilo, Provider::Ollama));
    }

    use super::*;

    fn feed(p: Provider, events: &[&str]) -> Turn {
        let mut st = TurnState::default();
        let mut out = String::new();
        for e in events {
            if st.handle(p, e, &mut |d: &str| out.push_str(d)).unwrap() {
                break;
            }
        }
        st.finish(p).unwrap()
    }

    #[test]
    fn anthropic_preserves_thinking_signature_and_assembles_tool_input() {
        let t = feed(
            Provider::Anthropic,
            &[
                r#"{"type":"message_start","message":{"usage":{"input_tokens":5,"cache_read_input_tokens":100}}}"#,
                r#"{"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":""}}"#,
                r#"{"type":"content_block_delta","index":0,"delta":{"type":"signature_delta","signature":"sig123"}}"#,
                r#"{"type":"content_block_stop","index":0}"#,
                r#"{"type":"content_block_start","index":1,"content_block":{"type":"text","text":""}}"#,
                r#"{"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"Looking."}}"#,
                r#"{"type":"content_block_start","index":2,"content_block":{"type":"tool_use","id":"tu_1","name":"list_files","input":{}}}"#,
                r#"{"type":"content_block_delta","index":2,"delta":{"type":"input_json_delta","partial_json":"{\"pa"}}"#,
                r#"{"type":"content_block_delta","index":2,"delta":{"type":"input_json_delta","partial_json":"th\":\"Documents\"}"}}"#,
                r#"{"type":"content_block_stop","index":2}"#,
                r#"{"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":20}}"#,
                r#"{"type":"message_stop"}"#,
            ],
        );
        assert_eq!(
            t.calls,
            vec![ToolCall {
                id: "tu_1".into(),
                name: "list_files".into(),
                input: json!({ "path": "Documents" })
            }]
        );
        assert_eq!(
            t.assistant["content"][0]["signature"], "sig123",
            "thinking signature preserved verbatim"
        );
        assert_eq!(t.assistant["content"][1]["text"], "Looking.");
        assert_eq!(t.usage.cached_tokens, 100);
    }

    #[test]
    fn openai_assembles_streamed_tool_call_fragments() {
        let t = feed(
            Provider::Openai,
            &[
                r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_1","function":{"name":"read_","arguments":""}}]}}]}"#,
                r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"name":"file","arguments":"{\"path\":"}}]}}]}"#,
                r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"a.md\"}"}}]}}]}"#,
                "[DONE]",
            ],
        );
        assert_eq!(t.calls[0].name, "read_file");
        assert_eq!(t.calls[0].input, json!({ "path": "a.md" }));
        assert_eq!(t.assistant["tool_calls"][0]["id"], "call_1");
        assert!(t.assistant["content"].is_null());
    }

    #[test]
    fn tool_result_shapes() {
        let r = vec![("tu_1".to_string(), "ok".to_string(), false)];
        let n = vec!["read_file".to_string()];
        assert_eq!(
            tool_results(Provider::Anthropic, &r, &n)[0]["content"][0]["type"],
            "tool_result"
        );
        assert_eq!(tool_results(Provider::Openai, &r, &n)[0]["role"], "tool");
        assert_eq!(
            tool_results(Provider::Ollama, &r, &n)[0]["tool_name"],
            "read_file"
        );
    }

    #[test]
    fn ollama_tool_calls_with_object_or_string_arguments() {
        let mut st = TurnState::default();
        let mut sink = |_: &str| {};
        st.handle_ollama(r#"{"message":{"role":"assistant","content":"","tool_calls":[{"function":{"name":"list_files","arguments":{"path":"Docs"}}}]},"done":false}"#, &mut sink).unwrap();
        st.handle_ollama(r#"{"message":{"role":"assistant","content":"","tool_calls":[{"function":{"name":"read_file","arguments":"{\"path\":\"a.md\"}"}}]},"done":false}"#, &mut sink).unwrap();
        assert!(st.handle_ollama(r#"{"message":{"role":"assistant","content":""},"done":true,"prompt_eval_count":3,"eval_count":2}"#, &mut sink).unwrap());
        let t = st.finish(Provider::Ollama).unwrap();
        assert_eq!(t.calls[0].input, json!({ "path": "Docs" }));
        assert_eq!(t.calls[1].input, json!({ "path": "a.md" }));
        assert_eq!(t.assistant["tool_calls"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn detects_models_without_tool_support() {
        let e = GatewayError::Http {
            provider: Provider::Ollama,
            status: 400,
            message: "registry.ollama.ai/library/gemma does not support tools".into(),
        };
        assert!(is_no_tools_error(&e));
    }
}
