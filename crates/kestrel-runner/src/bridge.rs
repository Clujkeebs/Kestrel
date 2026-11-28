//! Phone bridge: a tiny authenticated HTTP API so the Kestrel Android app (or
//! anything you trust) can ask your always-on runner to do things.
//!
//! - Bearer token, compared in constant time. Created by `kestrel-runner pair`.
//! - Binds to 127.0.0.1 unless you pass another address — put it behind
//!   Tailscale (`tailscale serve`) or a TLS reverse proxy to reach it remotely.
//! - Requests run as *unattended* agent turns: anything that would need your
//!   approval is declined and reported back as "needs you", never auto-approved.
//! - Small, strict HTTP/1.1: 16 KB headers, 64 KB bodies, one request per
//!   connection, 30 s to send it.

use kestrel_core::routines::RoutineHost;
use kestrel_core::Provider;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const MAX_HEAD: usize = 16 * 1024;
const MAX_BODY: usize = 64 * 1024;

pub struct Bridge {
    pub host: RoutineHost,
    pub token: zeroize::Zeroizing<String>,
    /// One phone request at a time keeps a runaway client from fanning out agents.
    pub busy: tokio::sync::Semaphore,
}

/// Constant-time comparison (length is not secret: tokens are fixed-size).
pub fn token_ok(given: &str, want: &str) -> bool {
    let (a, b) = (given.as_bytes(), want.as_bytes());
    if a.len() != b.len() || b.len() < 32 {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

pub struct Request {
    pub method: String,
    pub path: String,
    pub auth: Option<String>,
    pub body: Vec<u8>,
}

/// Parse one HTTP/1.1 request with hard limits. `Err` carries the status to send.
pub async fn read_request(sock: &mut TcpStream) -> Result<Request, (u16, &'static str)> {
    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        if buf.len() > MAX_HEAD {
            return Err((431, "headers too large"));
        }
        let n = sock
            .read(&mut chunk)
            .await
            .map_err(|_| (400, "read error"))?;
        if n == 0 {
            return Err((400, "connection closed"));
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or("").split_whitespace();
    let (method, path) = (
        first.next().unwrap_or("").to_string(),
        first.next().unwrap_or("").to_string(),
    );
    let mut len = 0usize;
    let mut auth = None;
    for l in lines {
        let Some((k, v)) = l.split_once(':') else {
            continue;
        };
        match k.trim().to_ascii_lowercase().as_str() {
            "content-length" => len = v.trim().parse().map_err(|_| (400, "bad content-length"))?,
            "authorization" => {
                auth = v
                    .trim()
                    .strip_prefix("Bearer ")
                    .map(|t| t.trim().to_string())
            }
            "transfer-encoding" => return Err((501, "chunked bodies aren't supported")),
            _ => {}
        }
    }
    if len > MAX_BODY {
        return Err((413, "body too large"));
    }
    let mut body = buf[head_end + 4..].to_vec();
    while body.len() < len {
        let n = sock
            .read(&mut chunk)
            .await
            .map_err(|_| (400, "read error"))?;
        if n == 0 {
            return Err((400, "truncated body"));
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(len);
    Ok(Request {
        method,
        path,
        auth,
        body,
    })
}

async fn respond(sock: &mut TcpStream, status: u16, body: &Value) {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        413 => "Payload Too Large",
        429 => "Too Many Requests",
        _ => "Error",
    };
    let b = body.to_string();
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\ncontent-type: application/json\r\ncontent-length: {}\r\ncache-control: no-store\r\nconnection: close\r\n\r\n",
        b.len()
    );
    let _ = sock.write_all(head.as_bytes()).await;
    let _ = sock.write_all(b.as_bytes()).await;
}

impl Bridge {
    pub async fn handle(&self, req: Request) -> (u16, Value) {
        if !req
            .auth
            .as_deref()
            .is_some_and(|t| token_ok(t, &self.token))
        {
            return (
                401,
                json!({ "error": "Missing or wrong token. Pair again with `kestrel-runner pair`." }),
            );
        }
        let store = &self.host.store;
        match (req.method.as_str(), req.path.as_str()) {
            ("GET", "/v1/status") => {
                let realms: Vec<Value> = store
                    .list()
                    .unwrap_or_default()
                    .into_iter()
                    .map(|r| json!({ "id": r.id, "name": r.name, "model": r.default_brain_model }))
                    .collect();
                let routines = store
                    .routines(None)
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|r| r.runner == "metal")
                    .count();
                (
                    200,
                    json!({ "device": kestrel_core::sync::device_name(), "version": env!("CARGO_PKG_VERSION"), "realms": realms, "metalRoutines": routines }),
                )
            }
            ("POST", "/v1/ask") => {
                let v: Value = match serde_json::from_slice(&req.body) {
                    Ok(v) => v,
                    Err(_) => {
                        return (
                            400,
                            json!({ "error": "Send JSON: {\"text\": \"…\", \"realmId\": \"…\"}" }),
                        )
                    }
                };
                let text = v
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if text.is_empty() || text.len() > 8000 {
                    return (400, json!({ "error": "text must be 1–8000 characters" }));
                }
                let realm = match v.get("realmId").and_then(Value::as_str) {
                    Some(id) => match store.get(id) {
                        Ok(r) => r,
                        Err(_) => return (404, json!({ "error": "No such realm." })),
                    },
                    None => match store.list().ok().and_then(|l| l.into_iter().next()) {
                        Some(r) => r,
                        None => return (404, json!({ "error": "No realms yet." })),
                    },
                };
                let model = v
                    .get("model")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .unwrap_or_else(|| realm.default_brain_model.clone());
                let model = model
                    .strip_prefix("local:")
                    .map(str::to_string)
                    .unwrap_or(model);
                let provider = match v
                    .get("provider")
                    .and_then(Value::as_str)
                    .and_then(Provider::parse)
                    .or_else(|| Provider::for_model(&model))
                {
                    Some(p) => p,
                    None => {
                        return (
                            400,
                            json!({ "error": format!("Can't tell which provider serves {model}; pass \"provider\".") }),
                        )
                    }
                };
                let Ok(_permit) = self.busy.try_acquire() else {
                    return (
                        429,
                        json!({ "error": "Kestrel is already working on a phone request — try again in a moment." }),
                    );
                };
                let context = "This request came from the operator's phone through the Kestrel phone bridge. They can't approve actions from here: anything that needs approval is declined automatically — say what needs them under \"Needs you\" so they can do it on the desktop. Keep the reply short; it's read on a small screen or aloud.";
                match self
                    .host
                    .ask(
                        &realm.id,
                        provider,
                        &model,
                        &text,
                        context,
                        &format!("📱 {text}"),
                    )
                    .await
                {
                    Ok((status, reply)) => (
                        200,
                        json!({ "reply": reply, "status": status, "realm": realm.name }),
                    ),
                    Err(e) => (
                        200,
                        json!({ "reply": "", "status": "error", "error": e, "realm": realm.name }),
                    ),
                }
            }
            _ => (
                404,
                json!({ "error": "Unknown endpoint. Try GET /v1/status or POST /v1/ask." }),
            ),
        }
    }

    pub async fn serve(self: Arc<Self>, listener: TcpListener) {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                continue;
            };
            let me = self.clone();
            tokio::spawn(async move {
                let req =
                    match tokio::time::timeout(Duration::from_secs(30), read_request(&mut sock))
                        .await
                    {
                        Ok(Ok(r)) => r,
                        Ok(Err((code, why))) => {
                            return respond(&mut sock, code, &json!({ "error": why })).await
                        }
                        Err(_) => return,
                    };
                let (code, body) = me.handle(req).await;
                respond(&mut sock, code, &body).await;
            });
        }
    }
}

/// A fresh 32-byte hex token.
pub fn new_token() -> String {
    kestrel_core::realms::random_hex(32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_compare_is_strict() {
        let t = new_token();
        assert_eq!(t.len(), 64);
        assert!(token_ok(&t, &t));
        assert!(!token_ok(&t[..63], &t));
        assert!(
            !token_ok("short", "short"),
            "tokens shorter than 32 never pass"
        );
        let mut wrong = t.clone().into_bytes();
        wrong[10] ^= 1;
        assert!(!token_ok(std::str::from_utf8(&wrong).unwrap_or(""), &t));
    }
}
