//! Remote MCP servers (Streamable HTTP, protocol 2025-06-18): the connectors most services
//! now offer at an https address (Notion, Linear, Stripe, GitHub, Atlassian, Zapier…).
//! Requests are plain HTTPS from Rust; an answer may come back as JSON or as an event
//! stream. Credentials (an API key, or an OAuth access token) are sent as one header and
//! never reach the model.

use serde_json::{json, Value};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

const TIMEOUT: Duration = Duration::from_secs(120);

/// Why a connect failed in a way the person can fix by signing in.
pub const NEEDS_SIGN_IN: &str = "needs sign-in";

pub struct RemoteClient {
    url: String,
    http: reqwest::Client,
    headers: Vec<(String, String)>,
    session: Mutex<Option<String>>,
    next: AtomicI64,
    pub server_name: Option<String>,
    pub tools: Vec<Value>,
    /// The protected-resource metadata address a 401 pointed at (for OAuth sign-in).
    pub auth_hint: Option<String>,
}

/// Pull the JSON-RPC answer with `id` out of a JSON or event-stream body.
pub fn answer_in(body: &str, content_type: &str, id: i64) -> Option<Value> {
    let pick = |v: Value| -> Option<Value> {
        match v {
            Value::Array(a) => a
                .into_iter()
                .find(|m| m.get("id").and_then(Value::as_i64) == Some(id)),
            m if m.get("id").and_then(Value::as_i64) == Some(id) => Some(m),
            _ => None,
        }
    };
    if content_type.contains("text/event-stream") {
        // Events are separated by a blank line; a data field may span several lines.
        for event in body.replace("\r\n", "\n").split("\n\n") {
            let data: Vec<&str> = event
                .lines()
                .filter_map(|l| l.strip_prefix("data:"))
                .map(str::trim_start)
                .collect();
            if data.is_empty() {
                continue;
            }
            if let Ok(v) = serde_json::from_str::<Value>(&data.join("\n")) {
                if let Some(m) = pick(v) {
                    return Some(m);
                }
            }
        }
        None
    } else {
        serde_json::from_str::<Value>(body).ok().and_then(pick)
    }
}

/// The `resource_metadata` address in a `WWW-Authenticate: Bearer …` header.
pub fn resource_metadata(www_auth: &str) -> Option<String> {
    let at = www_auth.find("resource_metadata=")? + "resource_metadata=".len();
    let rest = &www_auth[at..];
    let v = if let Some(r) = rest.strip_prefix('"') {
        r.split('"').next()?
    } else {
        rest.split([',', ' ']).next()?
    };
    v.starts_with("https://").then(|| v.to_string())
}

impl RemoteClient {
    /// Connect: initialize, then list the tools. `headers` carries the credential.
    pub async fn start(url: &str, headers: Vec<(String, String)>) -> Result<Self, String> {
        let http = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .build()
            .map_err(|e| e.to_string())?;
        let mut c = Self {
            url: url.to_string(),
            http,
            headers,
            session: Mutex::new(None),
            next: AtomicI64::new(1),
            server_name: None,
            tools: vec![],
            auth_hint: None,
        };
        let init = c
            .request(
                "initialize",
                json!({ "protocolVersion": crate::mcp::PROTOCOL_VERSION, "capabilities": {}, "clientInfo": { "name": "Kestrel OS", "version": env!("CARGO_PKG_VERSION") } }),
            )
            .await?;
        c.server_name = init
            .pointer("/serverInfo/name")
            .and_then(Value::as_str)
            .map(|s| s.chars().take(80).collect());
        let _ = c.notify("notifications/initialized").await;
        let mut cursor: Option<String> = None;
        for _ in 0..10 {
            let params = match &cursor {
                Some(x) => json!({ "cursor": x }),
                None => json!({}),
            };
            let page = c.request("tools/list", params).await?;
            if let Some(t) = page.get("tools").and_then(Value::as_array) {
                c.tools.extend(t.iter().take(200).cloned());
            }
            cursor = page
                .get("nextCursor")
                .and_then(Value::as_str)
                .map(str::to_string);
            if cursor.is_none() || c.tools.len() >= 200 {
                break;
            }
        }
        Ok(c)
    }

    fn post(&self, body: &Value) -> reqwest::RequestBuilder {
        let mut rb = self
            .http
            .post(&self.url)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream")
            .header("MCP-Protocol-Version", crate::mcp::PROTOCOL_VERSION)
            .json(body);
        for (k, v) in &self.headers {
            rb = rb.header(k.as_str(), v.as_str());
        }
        if let Some(s) = self
            .session
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
        {
            rb = rb.header("Mcp-Session-Id", s);
        }
        rb
    }

    async fn notify(&self, method: &str) -> Result<(), String> {
        self.post(&json!({ "jsonrpc": "2.0", "method": method }))
            .send()
            .await
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    async fn request(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let r = self.request_ref(method, params).await;
        if let Err(e) = &r {
            if e.starts_with(NEEDS_SIGN_IN) {
                self.auth_hint = e.split_once(": ").map(|(_, h)| h.to_string());
            }
        }
        r
    }

    async fn request_ref(&self, method: &str, params: Value) -> Result<Value, String> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let res = self
            .post(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))
            .send()
            .await
            .map_err(|e| format!("couldn't reach the connector: {e}"))?;
        let status = res.status();
        if status.as_u16() == 401 || status.as_u16() == 403 {
            let hint = res
                .headers()
                .get("www-authenticate")
                .and_then(|v| v.to_str().ok())
                .and_then(resource_metadata)
                .unwrap_or_default();
            return Err(format!("{NEEDS_SIGN_IN}: {hint}"));
        }
        if let Some(s) = res
            .headers()
            .get("mcp-session-id")
            .and_then(|v| v.to_str().ok())
        {
            *self.session.lock().unwrap_or_else(|p| p.into_inner()) = Some(s.to_string());
        }
        let ct = res
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        let body = res.text().await.map_err(|e| e.to_string())?;
        if !status.is_success() {
            return Err(format!(
                "the connector answered {status}: {}",
                body.chars().take(200).collect::<String>()
            ));
        }
        let msg = answer_in(&body, &ct, id).ok_or("the connector's answer wasn't readable")?;
        match msg.get("error") {
            Some(e) => Err(e
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("MCP error")
                .chars()
                .take(500)
                .collect()),
            None => Ok(msg.get("result").cloned().unwrap_or(Value::Null)),
        }
    }

    pub async fn call(
        &self,
        tool: &str,
        args: Value,
        cancel: &CancellationToken,
    ) -> Result<Value, String> {
        tokio::select! {
            _ = cancel.cancelled() => Err("Stopped.".into()),
            r = self.request_ref("tools/call", json!({ "name": tool, "arguments": args })) => r,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_json_and_event_stream_answers() {
        let j = r#"{"jsonrpc":"2.0","id":3,"result":{"ok":true}}"#;
        assert_eq!(
            answer_in(j, "application/json", 3).unwrap()["result"]["ok"],
            true
        );
        assert!(answer_in(j, "application/json", 4).is_none());
        let sse = "event: message\r\ndata: {\"jsonrpc\":\"2.0\",\"method\":\"notifications/progress\"}\r\n\r\nevent: message\r\ndata: {\"jsonrpc\":\"2.0\",\"id\":7,\"result\":{\"tools\":[]}}\r\n\r\n";
        assert!(answer_in(sse, "text/event-stream", 7).unwrap()["result"]["tools"].is_array());
        assert_eq!(
            resource_metadata(r#"Bearer error="invalid_token", resource_metadata="https://mcp.example.com/.well-known/oauth-protected-resource""#).as_deref(),
            Some("https://mcp.example.com/.well-known/oauth-protected-resource")
        );
        assert!(resource_metadata("Bearer realm=x").is_none());
    }

    #[tokio::test]
    async fn talks_to_a_streamable_http_server() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/mcp", listener.local_addr().unwrap());
        tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 65536];
                    let mut req = Vec::new();
                    loop {
                        let n = sock.read(&mut buf).await.unwrap_or(0);
                        if n == 0 {
                            return;
                        }
                        req.extend_from_slice(&buf[..n]);
                        let t = String::from_utf8_lossy(&req).to_string();
                        if let Some(h) = t.find("\r\n\r\n") {
                            let len = t[..h]
                                .lines()
                                .find_map(|l| {
                                    l.to_ascii_lowercase()
                                        .strip_prefix("content-length: ")
                                        .map(|v| v.trim().parse::<usize>().unwrap())
                                })
                                .unwrap_or(0);
                            if req.len() >= h + 4 + len {
                                let head = &t[..h];
                                let body: Value = serde_json::from_str(&t[h + 4..h + 4 + len])
                                    .unwrap_or(Value::Null);
                                let authed = head.contains("Bearer good-token");
                                let reply = if !authed {
                                    "HTTP/1.1 401 Unauthorized\r\nwww-authenticate: Bearer resource_metadata=\"https://x.test/.well-known/oauth-protected-resource\"\r\ncontent-length: 0\r\n\r\n".to_string()
                                } else if body.get("id").is_none() {
                                    "HTTP/1.1 202 Accepted\r\ncontent-length: 0\r\n\r\n".to_string()
                                } else {
                                    let id = body["id"].as_i64().unwrap();
                                    let result = match body["method"].as_str().unwrap() {
                                        "initialize" => {
                                            json!({"protocolVersion":"2025-06-18","serverInfo":{"name":"remote-mock"},"capabilities":{"tools":{}}})
                                        }
                                        "tools/list" => {
                                            json!({"tools":[{"name":"search","description":"Find pages","inputSchema":{"type":"object","properties":{"q":{"type":"string"}}}}]})
                                        }
                                        _ => {
                                            json!({"content":[{"type":"text","text": format!("found {}", body["params"]["arguments"]["q"].as_str().unwrap_or(""))}]})
                                        }
                                    };
                                    let b = format!(
                                        "event: message\ndata: {}\n\n",
                                        json!({"jsonrpc":"2.0","id":id,"result":result})
                                    );
                                    format!("HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nmcp-session-id: s1\r\ncontent-length: {}\r\n\r\n{b}", b.len())
                                };
                                let _ = sock.write_all(reply.as_bytes()).await;
                                return;
                            }
                        }
                    }
                });
            }
        });
        let err = RemoteClient::start(&url, vec![]).await.err().unwrap();
        assert!(
            err.starts_with(NEEDS_SIGN_IN) && err.contains("oauth-protected-resource"),
            "{err}"
        );
        let c = RemoteClient::start(
            &url,
            vec![("Authorization".into(), "Bearer good-token".into())],
        )
        .await
        .unwrap();
        assert_eq!(c.server_name.as_deref(), Some("remote-mock"));
        assert_eq!(c.tools.len(), 1);
        let out = c
            .call("search", json!({"q": "roadmap"}), &CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(out["content"][0]["text"], "found roadmap");
    }
}
