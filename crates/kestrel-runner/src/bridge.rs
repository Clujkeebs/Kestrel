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
    /// Browser sessions from the web client: id → expiry (ms). In memory: a restart signs you out.
    pub sessions: std::sync::Mutex<std::collections::HashMap<String, i64>>,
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
    /// `kestrel_session` cookie, if the browser sent one.
    pub session: Option<String>,
    /// The web client adds `X-Kestrel: 1` to every API call: a cross-site page can't
    /// send a custom header without a CORS preflight we never answer (CSRF guard).
    pub csrf_header: bool,
    /// Cookies get `Secure` unless this is plain http on loopback/LAN.
    pub secure_context: bool,
    pub body: Vec<u8>,
}

/// What a route sends back.
pub struct Reply {
    pub status: u16,
    pub content_type: &'static str,
    pub body: Vec<u8>,
    pub set_cookie: Option<String>,
}

impl Reply {
    fn json(status: u16, v: Value) -> Self {
        Self {
            status,
            content_type: "application/json",
            body: v.to_string().into_bytes(),
            set_cookie: None,
        }
    }
}

const SESSION_DAYS: i64 = 30;
const WEB_APP: &str = include_str!("web/index.html");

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
    let mut session = None;
    let mut csrf_header = false;
    let (mut host, mut forwarded_https) = (String::new(), false);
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
            "cookie" => {
                session = v
                    .split(';')
                    .filter_map(|c| c.trim().strip_prefix("kestrel_session="))
                    .map(str::to_string)
                    .next()
            }
            "x-kestrel" => csrf_header = v.trim() == "1",
            "host" => host = v.trim().to_ascii_lowercase(),
            "x-forwarded-proto" => forwarded_https = v.trim().eq_ignore_ascii_case("https"),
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
    let bare = host
        .rsplit_once(':')
        .map(|(h, _)| h)
        .unwrap_or(&host)
        .trim_matches(['[', ']']);
    let private = bare == "localhost"
        || bare == "::1"
        || bare.starts_with("127.")
        || bare.starts_with("10.")
        || bare.starts_with("192.168.");
    let secure_context = forwarded_https || !private;
    Ok(Request {
        method,
        path,
        auth,
        session,
        csrf_header,
        secure_context,
        body,
    })
}

async fn respond(sock: &mut TcpStream, r: Reply) {
    let reason = match r.status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        413 => "Payload Too Large",
        429 => "Too Many Requests",
        _ => "Error",
    };
    let cookie = r
        .set_cookie
        .map(|c| format!("set-cookie: {c}\r\n"))
        .unwrap_or_default();
    let head = format!(
        "HTTP/1.1 {} {reason}\r\ncontent-type: {}\r\ncontent-length: {}\r\ncache-control: no-store\r\nx-content-type-options: nosniff\r\nreferrer-policy: no-referrer\r\nx-frame-options: DENY\r\ncontent-security-policy: default-src 'none'; script-src 'self' 'unsafe-inline'; style-src 'unsafe-inline'; connect-src 'self'; img-src data:; frame-ancestors 'none'; form-action 'none'\r\n{cookie}connection: close\r\n\r\n",
        r.status,
        r.content_type,
        r.body.len()
    );
    let _ = sock.write_all(head.as_bytes()).await;
    let _ = sock.write_all(&r.body).await;
}

fn query_param<'a>(path: &'a str, key: &str) -> Option<&'a str> {
    path.split_once('?')?
        .1
        .split('&')
        .find_map(|kv| kv.strip_prefix(key)?.strip_prefix('='))
}

impl Bridge {
    fn session_ok(&self, id: &str) -> bool {
        let now = kestrel_core::realms::now_ms();
        let mut s = self.sessions.lock().unwrap_or_else(|p| p.into_inner());
        s.retain(|_, exp| *exp > now);
        s.contains_key(id)
    }

    /// Bearer token (apps) or session cookie + X-Kestrel header (the web client).
    fn authorized(&self, req: &Request) -> bool {
        req.auth
            .as_deref()
            .is_some_and(|t| token_ok(t, &self.token))
            || (req.csrf_header && req.session.as_deref().is_some_and(|s| self.session_ok(s)))
    }

    pub async fn handle(&self, req: Request) -> Reply {
        let route = req.path.split('?').next().unwrap_or("").to_string();
        match (req.method.as_str(), route.as_str()) {
            ("GET", "/") | ("GET", "/index.html") => {
                return Reply {
                    status: 200,
                    content_type: "text/html; charset=utf-8",
                    body: WEB_APP.as_bytes().to_vec(),
                    set_cookie: None,
                }
            }
            ("POST", "/v1/login") => {
                if !req.csrf_header {
                    return Reply::json(403, json!({ "error": "missing X-Kestrel header" }));
                }
                let given: String = serde_json::from_slice::<Value>(&req.body)
                    .ok()
                    .and_then(|v| v.get("token").and_then(Value::as_str).map(str::to_string))
                    .unwrap_or_default();
                if !token_ok(given.trim(), &self.token) {
                    tokio::time::sleep(Duration::from_millis(600)).await; // slow guessing down
                    return Reply::json(
                        401,
                        json!({ "error": "That token doesn't match. Run `kestrel-runner pair` on the server for a new one." }),
                    );
                }
                let id = kestrel_core::realms::random_hex(32);
                let exp = kestrel_core::realms::now_ms() + SESSION_DAYS * 86_400_000;
                self.sessions
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .insert(id.clone(), exp);
                let secure = if req.secure_context { "; Secure" } else { "" };
                let mut r = Reply::json(200, json!({ "ok": true }));
                r.set_cookie = Some(format!(
                    "kestrel_session={id}; Path=/; HttpOnly; SameSite=Strict; Max-Age={}{secure}",
                    SESSION_DAYS * 86_400
                ));
                return r;
            }
            ("POST", "/v1/logout") => {
                if let Some(s) = &req.session {
                    self.sessions
                        .lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .remove(s);
                }
                let mut r = Reply::json(200, json!({ "ok": true }));
                r.set_cookie =
                    Some("kestrel_session=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0".into());
                return r;
            }
            _ => {}
        }
        if !self.authorized(&req) {
            return Reply::json(
                401,
                json!({ "error": "Sign in with your token (from `kestrel-runner pair`, KESTREL_PHONE_TOKEN, or your server's first-start log)." }),
            );
        }
        let (code, v) = self.handle_api(req, &route).await;
        Reply::json(code, v)
    }

    async fn handle_api(&self, req: Request, route: &str) -> (u16, Value) {
        let store = &self.host.store;
        match (req.method.as_str(), route) {
            ("GET", "/v1/history") => {
                let Some(realm) = query_param(&req.path, "realmId") else {
                    return (400, json!({ "error": "realmId is required" }));
                };
                let msgs: Vec<Value> = store
                    .messages(realm, 60)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|m| json!({ "role": m.role, "content": m.content, "at": m.at, "status": m.status, "error": m.error }))
                    .collect();
                (200, json!({ "messages": msgs }))
            }
            ("GET", "/v1/routines") => {
                let realm = query_param(&req.path, "realmId");
                let list: Vec<Value> = store
                    .routines(realm)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|r| json!({ "id": r.id, "name": r.name, "schedule": kestrel_core::routines::describe_schedule(&r.schedule), "runner": r.runner, "enabled": r.enabled, "lastStatus": r.last_status, "lastOutput": r.last_output, "lastRunAt": r.last_run_at }))
                    .collect();
                (200, json!({ "routines": list }))
            }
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
                    .or_else(|| {
                        std::env::var("KESTREL_MODEL")
                            .ok()
                            .filter(|m| !m.trim().is_empty())
                    })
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
                            return respond(&mut sock, Reply::json(code, json!({ "error": why })))
                                .await
                        }
                        Err(_) => return,
                    };
                let reply = me.handle(req).await;
                respond(&mut sock, reply).await;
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
