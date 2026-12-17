//! The web client and phone API of a Kestrel server.
//!
//! - Accounts: username + password (argon2id). Every account adds its own
//!   model key after signing in — the server never holds a shared key.
//! - Browsers get an HttpOnly, SameSite=Strict session cookie and must send
//!   `X-Kestrel: 1` on API calls (CSRF guard). Apps (Android) get the same
//!   session id back and send it as `Authorization: Bearer <session>`.
//! - Each account has its own realm database, files and keys; the agent's
//!   shell tool is off. Requests run as unattended turns: anything that would
//!   need approval is declined and reported as "needs you".
//! - Small, strict HTTP/1.1: 16 KB headers, 64 KB bodies, one request per
//!   connection, 30 s to send it.

use crate::accounts::{Account, Accounts};
use crate::webos::UserOs;
use kestrel_core::Provider;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const MAX_HEAD: usize = 16 * 1024;
const MAX_BODY: usize = 2 * 1024 * 1024;
/// File uploads (base64 in JSON) get more room: 25 MB files.
const MAX_UPLOAD_BODY: usize = 36 * 1024 * 1024;
/// A desktop's encrypted sync snapshot.
const MAX_SYNC_BODY: usize = 128 * 1024 * 1024;

pub struct Bridge {
    pub accounts: Arc<Accounts>,
    /// One agent turn per account at a time.
    pub busy: Mutex<std::collections::HashSet<String>>,
    /// Each signed-in account's running OS (shared by all its tabs and the phone app).
    oses: Mutex<HashMap<String, Arc<UserOs>>>,
    /// Web push (VAPID key + subscriptions), when the data folder allows it.
    pub push: Option<Arc<crate::push::Push>>,
    /// Plans and Stripe (limits only apply when the operator connected Stripe).
    pub billing: Option<Arc<crate::billing::Billing>>,
    /// The setup gallery everyone on this server shares.
    pub gallery: Option<Arc<crate::gallery::Gallery>>,
    /// Running Telegram bots, per account.
    telegram: Mutex<HashMap<String, tokio_util::sync::CancellationToken>>,
    /// Set once serving starts, so background work (Telegram) can hold the bridge.
    me: std::sync::OnceLock<std::sync::Weak<Bridge>>,
}

/// One Telegram message → one agent turn for the account (approvals wait for the app).
struct TelegramTurn {
    bridge: std::sync::Weak<Bridge>,
    account: String,
}

impl crate::telegram::Turn for TelegramTurn {
    fn run(
        &self,
        text: String,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = String> + Send + '_>> {
        Box::pin(async move {
            let Some(b) = self.bridge.upgrade() else {
                return "Kestrel is restarting — try again in a minute.".into();
            };
            b.ask_for(&self.account, &text, "The operator is texting from Telegram, maybe on the move. Keep replies short: a few lines, no tables. Anything that needs their approval is held for the Kestrel app — say so in one line.").await
        })
    }
}

pub struct Request {
    pub method: String,
    pub path: String,
    pub auth: Option<String>,
    /// `kestrel_session` cookie, if the browser sent one.
    pub session: Option<String>,
    /// `Stripe-Signature` (billing webhooks only).
    pub stripe_signature: Option<String>,
    /// The web client adds `X-Kestrel: 1` to every API call: a cross-site page can't
    /// send a custom header without a CORS preflight we never answer (CSRF guard).
    pub csrf_header: bool,
    /// A web page's fetch (browsers send `Sec-Fetch-Mode`; apps don't). Sign-in answers a
    /// browser with the cookie only, so no script on the page ever holds the session.
    pub from_browser: bool,
    /// `User-Agent`, to name the device in Settings → Account → Signed-in devices.
    pub user_agent: String,
    /// Cookies get `Secure` unless this is plain http on loopback/LAN.
    pub secure_context: bool,
    /// `Host` header and whether the client reached us over https (for the widget sandbox CSP).
    pub host: String,
    pub https: bool,
    pub body: Vec<u8>,
}

/// What a route sends back.
pub struct Reply {
    pub status: u16,
    pub content_type: &'static str,
    pub body: Vec<u8>,
    pub set_cookie: Option<String>,
    /// Page-specific Content-Security-Policy (default: the strict API one).
    pub csp: Option<String>,
    /// Only the widget sandbox may be framed (by Kestrel itself).
    pub frameable: bool,
    /// Content-addressed (hashed) files: cache for a year.
    pub immutable: bool,
}

impl Reply {
    fn json(status: u16, v: Value) -> Self {
        Self::bytes(status, "application/json", v.to_string().into_bytes())
    }

    fn bytes(status: u16, content_type: &'static str, body: Vec<u8>) -> Self {
        Self {
            status,
            content_type,
            body,
            set_cookie: None,
            csp: None,
            frameable: false,
            immutable: false,
        }
    }
}

include!(concat!(env!("OUT_DIR"), "/shell_assets.rs"));

/// The OS page: the desktop shell's own policy (no inline scripts, frames only from us).
const SHELL_CSP: &str = "default-src 'self'; img-src 'self' data: blob:; font-src 'self' data:; style-src 'self' 'unsafe-inline'; script-src 'self' blob:; connect-src 'self'; frame-src 'self'; worker-src 'self' blob:; frame-ancestors 'none'; form-action 'none'; base-uri 'none'";

fn shell_file(path: &str) -> Option<(&'static str, &'static [u8])> {
    SHELL
        .iter()
        .find(|(p, _, _)| *p == path)
        .map(|(_, t, b)| (*t, *b))
}

const SESSION_DAYS: i64 = 30;
const WEB_APP: &str = include_str!("web/index.html");
// Kestrel's own typefaces (Inter / JetBrains Mono forks, OFL), the same files the desktop ships.
const FONT_SANS: &[u8] =
    include_bytes!("../../../apps/shell/src/assets/fonts/KestrelSans-Variable.woff2");
const FONT_SANS_EXT: &[u8] =
    include_bytes!("../../../apps/shell/src/assets/fonts/KestrelSans-Variable-ext.woff2");
const FONT_MONO: &[u8] =
    include_bytes!("../../../apps/shell/src/assets/fonts/KestrelMono-Variable.woff2");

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
    let mut from_browser = false;
    let mut user_agent = String::new();
    let mut stripe_signature = None;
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
            "sec-fetch-mode" => from_browser = true,
            "user-agent" => user_agent = v.trim().chars().take(300).collect(),
            "host" => host = v.trim().to_ascii_lowercase(),
            "x-forwarded-proto" => forwarded_https = v.trim().eq_ignore_ascii_case("https"),
            "stripe-signature" => stripe_signature = Some(v.trim().to_string()),
            "transfer-encoding" => return Err((501, "chunked bodies aren't supported")),
            _ => {}
        }
    }
    let limit = if matches!(
        path.as_str(),
        "/v1/ipc/files_upload" | "/v1/ipc/claude_import" | "/v1/ipc/claude_import_part"
    ) {
        MAX_UPLOAD_BODY
    } else if path.starts_with("/v1/sync/files/") {
        MAX_SYNC_BODY
    } else {
        MAX_BODY
    };
    if len > limit {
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
        stripe_signature,
        csrf_header,
        from_browser,
        user_agent,
        secure_context,
        https: forwarded_https,
        host,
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
    // Fonts and hashed shell assets never change for a build; everything else is never cached.
    let cache = if r.immutable || r.content_type.starts_with("font/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-store"
    };
    let xfo = if r.frameable {
        ""
    } else {
        "x-frame-options: DENY\r\n"
    };
    let csp = r.csp.as_deref().unwrap_or("default-src 'none'; script-src 'self' 'unsafe-inline'; style-src 'unsafe-inline'; font-src 'self'; connect-src 'self'; img-src data:; frame-ancestors 'none'; form-action 'none'");
    let head = format!(
        "HTTP/1.1 {} {reason}\r\ncontent-type: {}\r\ncontent-length: {}\r\ncache-control: {cache}\r\nx-content-type-options: nosniff\r\nreferrer-policy: no-referrer\r\nstrict-transport-security: max-age=31536000; includeSubDomains\r\n{xfo}content-security-policy: {csp}\r\n{cookie}connection: close\r\n\r\n",
        r.status,
        r.content_type,
        r.body.len()
    );
    let _ = sock.write_all(head.as_bytes()).await;
    let _ = sock.write_all(&r.body).await;
}

/// Wrong passwords per username: after 5 in a row, each next try waits longer (30 s, 1 min,
/// 2 min … up to 15 min). Guessing a password from outside stops being practical.
static LOGIN_FAILS: std::sync::OnceLock<
    std::sync::Mutex<std::collections::HashMap<String, (u32, std::time::Instant)>>,
> = std::sync::OnceLock::new();

fn login_fails(
) -> std::sync::MutexGuard<'static, std::collections::HashMap<String, (u32, std::time::Instant)>> {
    LOGIN_FAILS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

fn lockout(fails: u32) -> Duration {
    if fails < 5 {
        return Duration::ZERO;
    }
    Duration::from_secs((30u64 << (fails - 5).min(5)).min(900))
}

/// How long until this username may try again, if it's locked.
fn login_locked(user: &str) -> Option<Duration> {
    let m = login_fails();
    let (n, at) = *m.get(user)?;
    lockout(n)
        .checked_sub(at.elapsed())
        .filter(|d| !d.is_zero())
}

fn login_result(user: &str, ok: bool) {
    let mut m = login_fails();
    if ok {
        m.remove(user);
        return;
    }
    if m.len() > 50_000 {
        m.retain(|_, (_, at)| at.elapsed() < Duration::from_secs(3600));
    }
    let e = m
        .entry(user.to_string())
        .or_insert((0, std::time::Instant::now()));
    // A quiet hour forgives earlier mistakes.
    if e.1.elapsed() > Duration::from_secs(3600) {
        e.0 = 0;
    }
    *e = (e.0 + 1, std::time::Instant::now());
}

fn plain_wait(d: Duration) -> String {
    let s = d.as_secs().max(1);
    if s < 60 {
        format!("{s} seconds")
    } else {
        let m = s.div_ceil(60);
        format!("{m} minute{}", if m == 1 { "" } else { "s" })
    }
}

fn pct_encode(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

fn pct_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn query_param<'a>(path: &'a str, key: &str) -> Option<&'a str> {
    path.split_once('?')?
        .1
        .split('&')
        .find_map(|kv| kv.strip_prefix(key)?.strip_prefix('='))
}

struct BusyGuard<'a>(&'a Mutex<std::collections::HashSet<String>>, String);
impl Drop for BusyGuard<'_> {
    fn drop(&mut self) {
        self.0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(&self.1);
    }
}

fn body_json(req: &Request) -> Value {
    serde_json::from_slice(&req.body).unwrap_or(Value::Null)
}

fn field<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

impl Bridge {
    pub fn new(accounts: Arc<Accounts>) -> Self {
        Self {
            accounts,
            busy: Mutex::new(Default::default()),
            oses: Mutex::new(HashMap::new()),
            push: None,
            billing: None,
            gallery: None,
            telegram: Mutex::new(HashMap::new()),
            me: std::sync::OnceLock::new(),
        }
    }

    /// Run one unattended agent turn for an account (Telegram and other messengers).
    pub async fn ask_for(&self, account: &str, text: &str, context: &str) -> String {
        let Some(acct) = self.accounts.get(account) else {
            return "This account is gone.".into();
        };
        let Ok((host, vault)) = self.accounts.host(account) else {
            return "Kestrel couldn't open this account.".into();
        };
        let Some(realm) = host.store.list().ok().and_then(|l| l.into_iter().next()) else {
            return "There's no realm yet — open Kestrel once first.".into();
        };
        let Some(provider) = Provider::parse(&acct.provider).filter(|_| !acct.model.is_empty())
        else {
            return "Pick a model in Kestrel's Settings first.".into();
        };
        if !matches!(vault.credential(provider), Ok(Some(_))) {
            return format!(
                "Add your {} key in Kestrel's Settings first.",
                provider.label()
            );
        }
        {
            let mut b = self.busy.lock().unwrap_or_else(|p| p.into_inner());
            if !b.insert(acct.id.clone()) {
                return "I'm still working on your last message.".into();
            }
        }
        let _guard = BusyGuard(&self.busy, acct.id.clone());
        match host
            .ask(&realm.id, provider, &acct.model, text, context, text)
            .await
        {
            Ok((_, reply)) => reply,
            Err(e) => format!("That didn't work: {e}"),
        }
    }

    /// Start (or restart) an account's Telegram bot, if it has a token and a link.
    fn start_telegram(&self, account: &str) {
        let Some(me) = self.me.get().cloned() else {
            return;
        };
        let Ok((_, vault)) = self.accounts.host(account) else {
            return;
        };
        let Ok(Some(token)) = vault.named_secret(crate::telegram::TOKEN_NAME) else {
            return;
        };
        let dir = self.accounts.user_dir(account);
        if crate::telegram::load(&dir).is_none() {
            return;
        }
        let cancel = self.accounts.cancel_token().child_token();
        if let Some(old) = self
            .telegram
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(account.to_string(), cancel.clone())
        {
            old.cancel();
        }
        let turn = Arc::new(TelegramTurn {
            bridge: me,
            account: account.to_string(),
        });
        tokio::spawn(crate::telegram::poll(token.to_string(), dir, turn, cancel));
    }

    fn stop_telegram(&self, account: &str) {
        if let Some(c) = self
            .telegram
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(account)
        {
            c.cancel();
        }
    }

    pub fn with_gallery(mut self, gallery: Option<Arc<crate::gallery::Gallery>>) -> Self {
        self.gallery = gallery;
        self
    }

    pub fn with_billing(mut self, billing: Option<Arc<crate::billing::Billing>>) -> Self {
        self.billing = billing;
        self
    }

    fn is_owner(&self, id: &str) -> bool {
        self.accounts.owner_id().as_deref() == Some(id)
    }

    pub fn with_push(mut self, push: Option<Arc<crate::push::Push>>) -> Self {
        self.push = push;
        self
    }

    /// This account's running OS, started on first use.
    pub fn os(&self, acct_id: &str) -> Result<Arc<UserOs>, String> {
        if let Some(os) = self
            .oses
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(acct_id)
        {
            return Ok(os.clone());
        }
        let (host, vault) = self.accounts.host(acct_id)?;
        let owner = self.accounts.owner_id().as_deref() == Some(acct_id);
        if let (Some(acct), Some(files)) = (self.accounts.get(acct_id), host.files.as_ref()) {
            seed_welcome(
                &acct.username,
                owner,
                files,
                &host.store,
                &self.accounts.user_dir(acct_id),
            );
        }
        let os = UserOs::new(
            host.store.clone(),
            vault,
            self.accounts.gateway(),
            host.files.clone(),
            owner,
            self.accounts.cancel_token(),
            self.accounts.user_dir(acct_id),
            self.push.clone().map(|p| (p, acct_id.to_string())),
        );
        Ok(self
            .oses
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .entry(acct_id.to_string())
            .or_insert(os)
            .clone())
    }

    /// Run every account's due routines (the server is always on).
    pub async fn tick_all(&self) -> usize {
        let mut n = 0;
        for a in self.accounts.all() {
            let owner = self.is_owner(&a.id);
            // Free plan, daily runs used up: due routines wait until tomorrow.
            if let Some(b) = &self.billing {
                if b.routine_runs_left(&a.id, owner) == Some(0) {
                    continue;
                }
            }
            if let Ok(os) = self.os(&a.id) {
                os.initiative();
                let ran = os.tick().await;
                if let Some(b) = &self.billing {
                    for _ in 0..ran {
                        b.take_routine_run(&a.id, owner);
                    }
                }
                n += ran;
            }
        }
        n
    }

    /// Live events for one account, as Server-Sent Events. Cookie or bearer auth: an
    /// EventSource can't add headers, and a cross-site page can't read this stream anyway.
    pub async fn events(&self, sock: &mut TcpStream, req: Request) {
        let acct = req
            .auth
            .as_deref()
            .or(req.session.as_deref())
            .and_then(|sid| self.session_account(sid));
        let Some(os) = acct.and_then(|id| self.os(&id).ok()) else {
            return respond(
                sock,
                Reply::json(401, json!({ "error": "Please sign in." })),
            )
            .await;
        };
        let mut rx = os.subscribe();
        let head = "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncache-control: no-store\r\nx-accel-buffering: no\r\nx-content-type-options: nosniff\r\nconnection: keep-alive\r\n\r\nretry: 2000\n\n";
        if sock.write_all(head.as_bytes()).await.is_err() {
            return;
        }
        let mut ping = tokio::time::interval(Duration::from_secs(20));
        loop {
            let chunk = tokio::select! {
                ev = rx.recv() => match ev {
                    Ok((name, data)) => format!("event: {name}\ndata: {data}\n\n"),
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => break,
                },
                _ = ping.tick() => ": ping\n\n".to_string(),
            };
            if sock.write_all(chunk.as_bytes()).await.is_err() || sock.flush().await.is_err() {
                break;
            }
        }
    }

    /// The Browser's live view as Server-Sent Events: `event: frame` with
    /// `{frame, width, height}` whenever the page changes (Chrome's screencast, ≤30 a
    /// second). For any account that has a Browser. `GET /v1/browser/live?realm=<id>`.
    pub async fn browser_live(&self, sock: &mut TcpStream, req: Request) {
        let acct = req
            .auth
            .as_deref()
            .or(req.session.as_deref())
            .and_then(|sid| self.session_account(sid));
        let Some(os) = acct.and_then(|id| self.os(&id).ok()) else {
            return respond(
                sock,
                Reply::json(401, json!({ "error": "Please sign in." })),
            )
            .await;
        };
        let realm: String = req
            .path
            .split_once('?')
            .map(|(_, q)| q)
            .unwrap_or("")
            .split('&')
            .find_map(|kv| kv.strip_prefix("realm="))
            .unwrap_or("")
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .collect();
        // Every account that has a Browser (the owner's, or a shared one) gets its live view:
        // `os.ghost` is only set for accounts allowed one.
        let Some(ghost) = os.ghost.clone() else {
            return respond(
                sock,
                Reply::json(
                    403,
                    json!({ "error": "The Browser isn't turned on for this account." }),
                ),
            )
            .await;
        };
        let mut rx = match ghost.screencast(&realm, 30).await {
            Ok(rx) => rx,
            Err(e) => return respond(sock, Reply::json(404, json!({ "error": e }))).await,
        };
        let head = "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncache-control: no-store\r\nx-accel-buffering: no\r\nx-content-type-options: nosniff\r\nconnection: keep-alive\r\n\r\nretry: 1000\n\n";
        if sock.write_all(head.as_bytes()).await.is_err() {
            return;
        }
        let mut ping = tokio::time::interval(Duration::from_secs(15));
        loop {
            let chunk = tokio::select! {
                f = rx.recv() => match f {
                    Some(f) => format!("event: frame\ndata: {}\n\n", json!(f)),
                    None => "event: closed\ndata: {}\n\n".to_string(),
                },
                _ = ping.tick() => ": ping\n\n".to_string(),
            };
            let done = chunk.starts_with("event: closed");
            if sock.write_all(chunk.as_bytes()).await.is_err()
                || sock.flush().await.is_err()
                || done
            {
                break;
            }
        }
    }

    fn session_account(&self, sid: &str) -> Option<String> {
        self.accounts.session_account(sid)
    }

    /// Bearer session (apps) or cookie + X-Kestrel header (browsers).
    fn account(&self, req: &Request) -> Option<Account> {
        let id = req
            .auth
            .as_deref()
            .and_then(|t| self.session_account(t))
            .or_else(|| {
                if req.csrf_header {
                    req.session.as_deref().and_then(|s| self.session_account(s))
                } else {
                    None
                }
            })?;
        self.accounts.get(&id)
    }

    fn start_session(&self, req: &Request, acct: &Account) -> Reply {
        let sid = kestrel_core::realms::random_hex(32);
        let exp = kestrel_core::realms::now_ms() + SESSION_DAYS * 86_400_000;
        self.accounts.session_put(
            &sid,
            &acct.id,
            exp,
            &crate::accounts::device_label(&req.user_agent),
        );
        let secure = if req.secure_context { "; Secure" } else { "" };
        // Apps keep the session as a bearer token; a browser gets only the HttpOnly cookie.
        let body = if req.from_browser {
            json!({ "ok": true, "username": acct.username })
        } else {
            json!({ "ok": true, "username": acct.username, "session": sid })
        };
        let mut r = Reply::json(200, body);
        r.set_cookie = Some(format!(
            "kestrel_session={sid}; Path=/; HttpOnly; SameSite=Strict; Max-Age={}{secure}",
            SESSION_DAYS * 86_400
        ));
        r
    }

    pub async fn handle(&self, req: Request) -> Reply {
        let route = req.path.split('?').next().unwrap_or("").to_string();
        match (req.method.as_str(), route.as_str()) {
            ("GET", "/") | ("GET", "/index.html") => {
                // Kestrel OS itself when the shell is built in; else the small built-in page.
                return match shell_file("/index.html") {
                    Some((t, html)) => {
                        let html = String::from_utf8_lossy(html).replacen(
                            "<head>",
                            "<head><meta name=\"kestrel-host\" content=\"server\">",
                            1,
                        );
                        let mut r = Reply::bytes(200, t, html.into_bytes());
                        r.csp = Some(SHELL_CSP.into());
                        r
                    }
                    None => {
                        Reply::bytes(200, "text/html; charset=utf-8", WEB_APP.as_bytes().to_vec())
                    }
                };
            }
            ("GET", "/lite") => {
                return Reply::bytes(200, "text/html; charset=utf-8", WEB_APP.as_bytes().to_vec())
            }
            ("GET", "/widget-host.html") => {
                // Agent-built widgets and Forge apps run here, inside <iframe sandbox="allow-scripts">
                // (an opaque origin): only our runtime and the widget's own blob may run, no network.
                let Some((t, b)) = shell_file("/widget-host.html") else {
                    return Reply::json(404, json!({ "error": "Not found." }));
                };
                let origin = format!(
                    "{}://{}",
                    if req.https { "https" } else { "http" },
                    req.host
                );
                let mut r = Reply::bytes(200, t, b.to_vec());
                r.csp = Some(format!(
                    "default-src 'none'; script-src {origin} blob:; style-src 'unsafe-inline'; img-src data: blob:; font-src data:; frame-ancestors {origin}"
                ));
                r.frameable = true;
                return r;
            }
            // The shell's other built files: hashed assets, the widget runtime, icons, manifest.
            ("GET", path) if path != "/index.html" && shell_file(path).is_some() => {
                return match shell_file(path) {
                    Some((t, b)) => {
                        let mut r = Reply::bytes(200, t, b.to_vec());
                        r.immutable = path.starts_with("/assets/");
                        r
                    }
                    None => Reply::json(404, json!({ "error": "Not found." })),
                };
            }
            ("GET", path) if path.starts_with("/fonts/") => {
                let body: &'static [u8] = match path {
                    "/fonts/KestrelSans-Variable.woff2" => FONT_SANS,
                    "/fonts/KestrelSans-Variable-ext.woff2" => FONT_SANS_EXT,
                    "/fonts/KestrelMono-Variable.woff2" => FONT_MONO,
                    _ => return Reply::json(404, json!({ "error": "Not found." })),
                };
                return Reply::bytes(200, "font/woff2", body.to_vec());
            }
            ("GET", "/v1/push/key") => {
                return match &self.push {
                    Some(p) => Reply::json(200, json!({ "key": p.public_key() })),
                    None => Reply::json(
                        404,
                        json!({ "error": "Notifications aren't set up on this server." }),
                    ),
                };
            }
            ("GET", "/v1/server") => {
                let n = self.accounts.count();
                return Reply::json(
                    200,
                    json!({
                        "version": env!("CARGO_PKG_VERSION"),
                        // The git commit this server was built from (Railway passes it to the build),
                        // so a deploy check can tell a stale server from the one just pushed.
                        "commit": option_env!("KESTREL_COMMIT").unwrap_or(""),
                        "signup": n == 0 || self.accounts.open_signup,
                        "firstAccount": n == 0 && std::env::var("KESTREL_OWNER").map(|v| v.trim().is_empty()).unwrap_or(true),
                        // The homepage (terms and privacy live there), if this server has one.
                        "site": std::env::var("KESTREL_SITE").ok().map(|v| v.trim().trim_end_matches('/').to_string()).filter(|v| v.starts_with("https://")),
                    }),
                );
            }
            // No OAuth here: the connector address carries its own key. Clients that look for
            // OpenRouter sends the person back here with a code (no state: it's in the path).
            ("GET", p) if p.starts_with("/v1/oauth/openrouter/") => {
                let tail = p["/v1/oauth/openrouter/".len()..]
                    .split('?')
                    .next()
                    .unwrap_or("")
                    .to_string();
                let code = query_param(p, "code").map(pct_decode).unwrap_or_default();
                let (acct, id) = tail.split_once('.').unwrap_or(("", ""));
                let ok = !code.is_empty() && self.accounts.get(acct).is_some();
                let result = if ok {
                    match self.os(acct) {
                        Ok(os) => os.openrouter_finish(id, &code).await,
                        Err(e) => Err(e),
                    }
                } else {
                    Err("That sign-in link isn't valid.".into())
                };
                let (title, msg) = match &result {
                    Ok(()) => ("Connected", "OpenRouter is connected: pick Claude, GPT, Gemini or any model in Kestrel → Settings → AI models."),
                    Err(e) => ("Not connected", e.as_str()),
                };
                let body = format!("<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'><title>Kestrel</title><body style='margin:0;display:grid;place-items:center;height:100vh;background:#0b0b0e;color:#ece9e2;font:15px -apple-system,system-ui,sans-serif'><div style='max-width:420px;padding:24px;text-align:center'><div style='font-size:28px;color:#FF5500'>{title}</div><p>{}</p><p style='color:#8b8a93'>You can close this tab and go back to Kestrel.</p></div><script>try{{window.opener&&window.opener.postMessage('kestrel:connected','*')}}catch(e){{}}setTimeout(function(){{window.close()}},1500)</script>", msg.replace('<', "&lt;"));
                return Reply {
                    status: 200,
                    content_type: "text/html; charset=utf-8",
                    body: body.into_bytes(),
                    set_cookie: None,
                    csp: Some(
                        "default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'"
                            .into(),
                    ),
                    frameable: false,
                    immutable: false,
                };
            }
            // Who Kestrel is, for sign-in servers that identify apps by an address they can
            // read (Dropbox) instead of letting apps register.
            ("GET", "/v1/oauth/client.json") => {
                return match UserOs::oauth_redirect() {
                    Ok(r) => Reply::json(200, kestrel_core::mcp_oauth::client_document(&r)),
                    Err(e) => Reply::json(404, json!({ "error": e })),
                };
            }
            // A connector's sign-in page sends the person back here with a code.
            ("GET", p) if p.starts_with("/v1/oauth/callback") => {
                let q = |k: &str| query_param(p, k).map(pct_decode).unwrap_or_default();
                let (state, code, err) = (q("state"), q("code"), q("error"));
                let page = |ok: bool, msg: &str| {
                    let body = format!(
                        "<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'><title>Kestrel</title><body style='margin:0;display:grid;place-items:center;height:100vh;background:#0b0b0e;color:#ece9e2;font:15px -apple-system,system-ui,sans-serif'><div style='max-width:420px;padding:24px;text-align:center'><div style='font-size:28px;color:{}'>{}</div><p>{}</p><p style='color:#8b8a93'>You can close this tab and go back to Kestrel.</p></div><script>try{{window.opener&&window.opener.postMessage('kestrel:connected','*')}}catch(e){{}}setTimeout(function(){{window.close()}},1500)</script>",
                        if ok { "#FF5500" } else { "#e5484d" },
                        if ok { "Connected" } else { "Not connected" },
                        msg.replace('<', "&lt;")
                    );
                    Reply {
                        status: 200,
                        content_type: "text/html; charset=utf-8",
                        body: body.into_bytes(),
                        set_cookie: None,
                        csp: Some("default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'".into()),
                        frameable: false,
                        immutable: false,
                    }
                };
                if !err.is_empty() {
                    return page(false, "The sign-in was cancelled or refused.");
                }
                let Some((acct, id)) = state.split_once('.') else {
                    return page(false, "That sign-in link isn't valid.");
                };
                if self.accounts.get(acct).is_none() {
                    return page(false, "That sign-in link isn't valid.");
                }
                return match self.os(acct) {
                    Ok(os) => match os.oauth_finish(id, &code).await {
                        Ok(name) => page(true, &format!("{name} is connected to your Kestrel.")),
                        Err(e) => page(false, &e),
                    },
                    Err(e) => page(false, &e),
                };
            }
            // OAuth metadata first must get "not found", not "sign in".
            ("GET", p) if p.starts_with("/.well-known/oauth") => {
                return Reply::json(404, json!({ "error": "not found" }));
            }
            // Kestrel as a Claude connector (MCP over HTTP): the address's token is the key.
            ("GET", p) if p.starts_with("/v1/mcp/") => {
                return Reply::json(
                    405,
                    json!({ "error": "POST JSON-RPC messages to this address." }),
                );
            }
            ("POST", p) if p.starts_with("/v1/mcp/") => {
                let token: String = p["/v1/mcp/".len()..]
                    .split(['?', '/'])
                    .next()
                    .unwrap_or("")
                    .chars()
                    .filter(|c| c.is_ascii_hexdigit())
                    .collect();
                let Some(os) = self.accounts.all().into_iter().find_map(|a| {
                    self.os(&a.id)
                        .ok()
                        .filter(|os| os.connector_matches(&token))
                }) else {
                    return Reply::json(
                        404,
                        json!({ "error": "This connector address isn't active. Copy it again from Kestrel → Settings → Account." }),
                    );
                };
                let Ok(body) = serde_json::from_slice::<Value>(&req.body) else {
                    return Reply::json(
                        400,
                        json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": "Parse error" } }),
                    );
                };
                let out = match &body {
                    Value::Array(batch) => {
                        let mut v = Vec::new();
                        for m in batch {
                            if let Some(r) = os.connector(m).await {
                                v.push(r);
                            }
                        }
                        (!v.is_empty()).then_some(Value::Array(v))
                    }
                    m => os.connector(m).await,
                };
                return match out {
                    Some(v) => Reply::json(200, v),
                    None => Reply::json(202, json!({})),
                };
            }
            // A routine's private web address ("when something happens"): the long random token
            // is the key, so any service (Zapier, IFTTT, Stripe, a phone shortcut) can call it.
            ("POST", p) | ("GET", p) if p.starts_with("/v1/hooks/") => {
                let token: String = p["/v1/hooks/".len()..]
                    .split(['?', '/'])
                    .next()
                    .unwrap_or("")
                    .chars()
                    .filter(|c| c.is_ascii_hexdigit())
                    .collect();
                for acct in self.accounts.all() {
                    let Ok(os) = self.os(&acct.id) else { continue };
                    let Ok(Some(r)) = os.store.routine_by_hook(&token) else {
                        continue;
                    };
                    let body = String::from_utf8_lossy(&req.body);
                    let payload = format!(
                        "Web address called ({})\n\n{}",
                        req.method,
                        if body.trim().is_empty() {
                            "(no body)"
                        } else {
                            body.trim()
                        }
                    );
                    return match os.store.fire_event(&r.id, &payload) {
                        Ok(true) => Reply::json(202, json!({ "ok": true, "routine": r.name })),
                        Ok(false) => {
                            Reply::json(409, json!({ "error": "That routine is paused." }))
                        }
                        Err(e) => Reply::json(500, json!({ "error": e.to_string() })),
                    };
                }
                return Reply::json(404, json!({ "error": "No routine has this address." }));
            }
            // Stripe calls this; it's authenticated by its signature, not a session.
            ("POST", "/v1/billing/webhook") => {
                let Some(b) = self.billing.clone() else {
                    return Reply::json(404, json!({ "error": "Billing is off." }));
                };
                let sig = req.stripe_signature.clone().unwrap_or_default();
                return match b.webhook(&sig, &req.body) {
                    Ok(what) => {
                        eprintln!("billing: {what}");
                        Reply::json(200, json!({ "received": true }))
                    }
                    Err(e) => Reply::json(400, json!({ "error": e })),
                };
            }
            // Forgot the password: the recovery code sets a new one and signs in.
            ("POST", "/v1/recover") => {
                if !req.csrf_header {
                    return Reply::json(403, json!({ "error": "missing X-Kestrel header" }));
                }
                let v = body_json(&req);
                let (user, code, pass) = (
                    field(&v, "username").to_string(),
                    field(&v, "code").to_string(),
                    field(&v, "password").to_string(),
                );
                let a = self.accounts.clone();
                let res = tokio::task::spawn_blocking(move || a.recover(&user, &code, &pass))
                    .await
                    .unwrap_or_else(|e| Err(e.to_string()));
                return match res {
                    Ok(acct) => {
                        // Anyone else signed in with the old password is signed out.
                        self.accounts.sessions_drop_for(&acct.id);
                        self.start_session(&req, &acct)
                    }
                    Err(e) => {
                        tokio::time::sleep(Duration::from_millis(400)).await;
                        Reply::json(401, json!({ "error": e }))
                    }
                };
            }
            ("POST", "/v1/signup") | ("POST", "/v1/login") => {
                // Every client (browser or app) sends X-Kestrel: 1; a cross-site form can't.
                if !req.csrf_header {
                    return Reply::json(403, json!({ "error": "missing X-Kestrel header" }));
                }
                let v = body_json(&req);
                let (user, pass) = (
                    field(&v, "username").to_string(),
                    field(&v, "password").to_string(),
                );
                let res = if route == "/v1/signup" {
                    let a = self.accounts.clone();
                    tokio::task::spawn_blocking(move || a.sign_up(&user, &pass))
                        .await
                        .unwrap_or_else(|e| Err(e.to_string()))
                } else {
                    let key = user.trim().to_ascii_lowercase();
                    if let Some(wait) = login_locked(&key) {
                        return Reply::json(
                            429,
                            json!({ "error": format!("Too many wrong passwords. Try again in {}.", plain_wait(wait)) }),
                        );
                    }
                    let a = self.accounts.clone();
                    let r = tokio::task::spawn_blocking(move || a.sign_in(&user, &pass))
                        .await
                        .ok()
                        .flatten();
                    match r {
                        // Two-step sign-in: the password was right; now the app's code.
                        Some(acct) if self.accounts.totp_on(&acct.id) => {
                            let code = field(&v, "code").to_string();
                            if code.trim().is_empty() {
                                return Reply::json(
                                    401,
                                    json!({ "error": "Enter the 6-digit code from your authenticator app.", "needCode": true }),
                                );
                            }
                            if self.accounts.totp_check(&acct.id, &code) {
                                login_result(&key, true);
                                Ok(acct)
                            } else {
                                login_result(&key, false);
                                tokio::time::sleep(Duration::from_millis(400)).await;
                                return Reply::json(
                                    401,
                                    json!({ "error": "That code didn't work. Codes change every 30 seconds — use the one showing now.", "needCode": true }),
                                );
                            }
                        }
                        Some(acct) => {
                            login_result(&key, true);
                            Ok(acct)
                        }
                        None => {
                            login_result(&key, false);
                            tokio::time::sleep(Duration::from_millis(400)).await;
                            Err("Wrong username or password.".into())
                        }
                    }
                };
                return match res {
                    Ok(acct) => self.start_session(&req, &acct),
                    Err(e) => Reply::json(401, json!({ "error": e })),
                };
            }
            // Sign in with a passkey: a challenge, then the signed answer.
            ("POST", "/v1/passkey/start") => {
                if !req.csrf_header {
                    return Reply::json(403, json!({ "error": "missing X-Kestrel header" }));
                }
                let rp = crate::passkey::rp_id(&req.host);
                let challenge = crate::passkey::challenge(crate::passkey::Purpose::Login, &rp);
                return Reply::json(200, json!({ "challenge": challenge, "rpId": rp }));
            }
            ("POST", "/v1/passkey/login") => {
                if !req.csrf_header {
                    return Reply::json(403, json!({ "error": "missing X-Kestrel header" }));
                }
                let v = body_json(&req);
                let res = (|| -> Result<Account, String> {
                    let id = field(&v, "id");
                    let (account, alg, spki, stored) = self
                        .accounts
                        .passkey_get(id)
                        .ok_or("That passkey isn't saved on this Kestrel. Sign in with your password, then add it in Settings → Account.")?;
                    let rp = crate::passkey::rp_id(&req.host);
                    let count = crate::passkey::login(
                        &rp,
                        &crate::passkey::origin(&req.host, req.https),
                        &crate::passkey::b64(field(&v, "clientDataJSON"))?,
                        &crate::passkey::b64(field(&v, "authenticatorData"))?,
                        &crate::passkey::b64(field(&v, "signature"))?,
                        alg,
                        &spki,
                        stored,
                    )?;
                    self.accounts.passkey_used(id, count);
                    self.accounts
                        .get(&account)
                        .ok_or_else(|| "That account is gone.".to_string())
                })();
                return match res {
                    Ok(acct) => self.start_session(&req, &acct),
                    Err(e) => {
                        tokio::time::sleep(Duration::from_millis(400)).await;
                        Reply::json(401, json!({ "error": e }))
                    }
                };
            }
            ("POST", "/v1/logout") => {
                for sid in [req.session.as_deref(), req.auth.as_deref()]
                    .into_iter()
                    .flatten()
                {
                    self.accounts.session_drop(sid);
                }
                let mut r = Reply::json(200, json!({ "ok": true }));
                r.set_cookie =
                    Some("kestrel_session=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0".into());
                return r;
            }
            _ => {}
        }
        let Some(acct) = self.account(&req) else {
            return Reply::json(401, json!({ "error": "Please sign in." }));
        };
        // Kestrel OS: every desktop IPC command, for this account.
        if req.method == "POST" {
            if let Some(cmd) = route.strip_prefix("/v1/ipc/") {
                if cmd == "files_upload" {
                    if let Some(limit) = self
                        .billing
                        .as_ref()
                        .and_then(|b| b.storage_limit(&acct.id, self.is_owner(&acct.id)))
                    {
                        let used = dir_size(&self.accounts.user_dir(&acct.id).join("files"));
                        if used + req.body.len() as u64 * 3 / 4 > limit {
                            return Reply::json(
                                400,
                                json!({ "error": format!("Your plan has {} GB for files and it's full. Remove some files, or upgrade in Settings → Account.", limit / (1024 * 1024 * 1024)) }),
                            );
                        }
                    }
                }
                let os = match self.os(&acct.id) {
                    Ok(os) => os,
                    Err(e) => return Reply::json(500, json!({ "error": e })),
                };
                let args = if req.body.is_empty() {
                    json!({})
                } else {
                    match serde_json::from_slice(&req.body) {
                        Ok(v) => v,
                        Err(_) => {
                            return Reply::json(400, json!({ "error": "Arguments must be JSON." }))
                        }
                    }
                };
                // Showing a saved password takes the account password again, whoever holds
                // the session (an unlocked iPad, a stolen cookie).
                let args = if cmd == "wallet_reveal" {
                    let key = acct.username.to_ascii_lowercase();
                    if let Some(wait) = login_locked(&key) {
                        return Reply::json(
                            429,
                            json!({ "error": format!("Too many wrong passwords. Try again in {}.", plain_wait(wait)) }),
                        );
                    }
                    let pass = field(&args, "password").to_string();
                    let (a, user) = (self.accounts.clone(), acct.username.clone());
                    let ok = tokio::task::spawn_blocking(move || a.sign_in(&user, &pass))
                        .await
                        .ok()
                        .flatten()
                        .is_some_and(|a| a.id == acct.id);
                    login_result(&key, ok);
                    if !ok {
                        tokio::time::sleep(Duration::from_millis(400)).await;
                        return Reply::json(
                            403,
                            json!({ "error": "That's not your Kestrel password." }),
                        );
                    }
                    json!({ "id": field(&args, "id"), "verified": true })
                } else {
                    args
                };
                return match os.dispatch(cmd, args).await {
                    Ok(v) => Reply::json(200, json!({ "ok": v })),
                    Err(e) => Reply::json(400, json!({ "error": e })),
                };
            }
        }
        if req.method == "POST" && route.starts_with("/v1/push/") {
            let Some(push) = self.push.clone() else {
                return Reply::json(
                    404,
                    json!({ "error": "Notifications aren't set up on this server." }),
                );
            };
            let v = body_json(&req);
            return match route.as_str() {
                "/v1/push/subscribe" => match serde_json::from_value::<crate::push::Subscription>(
                    v["subscription"].clone(),
                ) {
                    Ok(sub) => match push.subscribe(&acct.id, sub) {
                        Ok(n) => Reply::json(200, json!({ "ok": true, "devices": n })),
                        Err(e) => Reply::json(400, json!({ "error": e })),
                    },
                    Err(_) => {
                        Reply::json(400, json!({ "error": "That isn't a push subscription." }))
                    }
                },
                "/v1/push/unsubscribe" => match push.unsubscribe(&acct.id, field(&v, "endpoint")) {
                    Ok(()) => Reply::json(200, json!({ "ok": true })),
                    Err(e) => Reply::json(400, json!({ "error": e })),
                },
                "/v1/push/test" => {
                    let n = push
                        .notify(
                            &acct.id,
                            "Kestrel notifications are on",
                            "You'll hear from Kestrel here when work finishes or needs you.",
                            "test",
                        )
                        .await;
                    Reply::json(200, json!({ "ok": n > 0, "sent": n }))
                }
                _ => Reply::json(404, json!({ "error": "Unknown endpoint." })),
            };
        }
        // Settings → Account → Signed-in devices.
        if route == "/v1/account/sessions" {
            let current = req.auth.clone().or(req.session.clone()).unwrap_or_default();
            if req.method == "POST" {
                let v = body_json(&req);
                let id = v.get("id").and_then(Value::as_str);
                let n = self.accounts.sessions_end(&acct.id, id, &current);
                return Reply::json(200, json!({ "ended": n }));
            }
            return Reply::json(
                200,
                json!({ "sessions": self.accounts.sessions_list(&acct.id, Some(&current)) }),
            );
        }
        // Two-step sign-in with an authenticator app. Changing it takes the password again.
        if req.method == "POST" && route.starts_with("/v1/account/2fa/") {
            let v = body_json(&req);
            let step = &route["/v1/account/2fa/".len()..];
            if step == "start" || step == "off" {
                let key = acct.username.to_ascii_lowercase();
                if let Some(wait) = login_locked(&key) {
                    return Reply::json(
                        429,
                        json!({ "error": format!("Too many wrong passwords. Try again in {}.", plain_wait(wait)) }),
                    );
                }
                let (a, user, pass) = (
                    self.accounts.clone(),
                    acct.username.clone(),
                    field(&v, "password").to_string(),
                );
                let ok = tokio::task::spawn_blocking(move || a.sign_in(&user, &pass))
                    .await
                    .ok()
                    .flatten()
                    .is_some_and(|a| a.id == acct.id);
                login_result(&key, ok);
                if !ok {
                    tokio::time::sleep(Duration::from_millis(400)).await;
                    return Reply::json(
                        403,
                        json!({ "error": "That's not your Kestrel password." }),
                    );
                }
            }
            return match step {
                "start" => match self.accounts.totp_begin(&acct.id) {
                    Ok(secret) => Reply::json(
                        200,
                        json!({
                            "secret": secret,
                            "uri": format!(
                                "otpauth://totp/Kestrel:{}?secret={secret}&issuer=Kestrel&digits=6&period=30",
                                pct_encode(&acct.username)
                            ),
                        }),
                    ),
                    Err(e) => Reply::json(500, json!({ "error": e })),
                },
                "confirm" => match self.accounts.totp_confirm(&acct.id, field(&v, "code")) {
                    Ok(()) => {
                        // Everyone else signed in has to sign in again, with a code.
                        let current = req.auth.clone().or(req.session.clone()).unwrap_or_default();
                        self.accounts.sessions_end(&acct.id, None, &current);
                        Reply::json(200, json!({ "ok": true }))
                    }
                    Err(e) => Reply::json(400, json!({ "error": e })),
                },
                "off" => {
                    self.accounts.totp_off(&acct.id);
                    Reply::json(200, json!({ "ok": true }))
                }
                _ => Reply::json(404, json!({ "error": "Unknown endpoint." })),
            };
        }
        // Passkeys: list, add (takes the password again), remove.
        if route == "/v1/account/passkeys" && req.method == "GET" {
            return Reply::json(200, json!({ "passkeys": self.accounts.passkeys(&acct.id) }));
        }
        if req.method == "POST" && route.starts_with("/v1/account/passkeys/") {
            let v = body_json(&req);
            let step = &route["/v1/account/passkeys/".len()..];
            let rp = crate::passkey::rp_id(&req.host);
            return match step {
                "start" => {
                    let key = acct.username.to_ascii_lowercase();
                    if let Some(wait) = login_locked(&key) {
                        return Reply::json(
                            429,
                            json!({ "error": format!("Too many wrong passwords. Try again in {}.", plain_wait(wait)) }),
                        );
                    }
                    let (a, user, pass) = (
                        self.accounts.clone(),
                        acct.username.clone(),
                        field(&v, "password").to_string(),
                    );
                    let ok = tokio::task::spawn_blocking(move || a.sign_in(&user, &pass))
                        .await
                        .ok()
                        .flatten()
                        .is_some_and(|a| a.id == acct.id);
                    login_result(&key, ok);
                    if !ok {
                        tokio::time::sleep(Duration::from_millis(400)).await;
                        return Reply::json(
                            403,
                            json!({ "error": "That's not your Kestrel password." }),
                        );
                    }
                    let challenge = crate::passkey::challenge(
                        crate::passkey::Purpose::Register(acct.id.clone()),
                        &rp,
                    );
                    let exclude: Vec<Value> = self
                        .accounts
                        .passkeys(&acct.id)
                        .into_iter()
                        .map(|p| p["id"].clone())
                        .collect();
                    Reply::json(
                        200,
                        json!({
                            "challenge": challenge,
                            "rpId": rp,
                            "userId": base64::Engine::encode(&base64::engine::general_purpose::URL_SAFE_NO_PAD, acct.id.as_bytes()),
                            "userName": acct.username,
                            "exclude": exclude,
                        }),
                    )
                }
                "finish" => {
                    let res = (|| -> Result<(), String> {
                        let key = crate::passkey::register(
                            &rp,
                            &crate::passkey::origin(&req.host, req.https),
                            field(&v, "id"),
                            &crate::passkey::b64(field(&v, "clientDataJSON"))?,
                            &crate::passkey::b64(field(&v, "authenticatorData"))?,
                            &crate::passkey::b64(field(&v, "publicKey"))?,
                            v["alg"].as_i64().unwrap_or(0),
                        )?;
                        if key.account != acct.id {
                            return Err("That passkey request was for another account.".into());
                        }
                        self.accounts.passkey_add(&key, field(&v, "name"))
                    })();
                    match res {
                        Ok(()) => Reply::json(200, json!({ "ok": true })),
                        Err(e) => Reply::json(400, json!({ "error": e })),
                    }
                }
                "remove" => {
                    if self.accounts.passkey_remove(&acct.id, field(&v, "id")) {
                        Reply::json(200, json!({ "ok": true }))
                    } else {
                        Reply::json(404, json!({ "error": "That passkey is already gone." }))
                    }
                }
                _ => Reply::json(404, json!({ "error": "Unknown endpoint." })),
            };
        }
        // A new recovery code (shown once): for a forgotten password, with no email needed.
        if (req.method.as_str(), route.as_str()) == ("POST", "/v1/account/recovery") {
            let (a, id) = (self.accounts.clone(), acct.id.clone());
            return match tokio::task::spawn_blocking(move || a.new_recovery_code(&id))
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
            {
                Ok(code) => Reply::json(200, json!({ "code": code })),
                Err(e) => Reply::json(500, json!({ "error": e })),
            };
        }
        // "Download all my data": everything Kestrel keeps for this account, as one zip.
        if (req.method.as_str(), route.as_str()) == ("POST", "/v1/account/export") {
            let os = match self.os(&acct.id) {
                Ok(os) => os,
                Err(e) => return Reply::json(500, json!({ "error": e })),
            };
            let (store, root) = (
                os.store.clone(),
                os.files.as_ref().map(|f| f.root().to_path_buf()),
            );
            return match tokio::task::spawn_blocking(move || {
                kestrel_core::export::zip_all(&store, root.as_deref())
            })
            .await
            .unwrap_or_else(|e| Err(e.to_string()))
            {
                Ok(bytes) => Reply::bytes(200, "application/zip", bytes),
                Err(e) => Reply::json(500, json!({ "error": e })),
            };
        }
        if (req.method.as_str(), route.as_str()) == ("POST", "/v1/account/delete") {
            let password = field(&body_json(&req), "password").to_string();
            let (a, id) = (self.accounts.clone(), acct.id.clone());
            return match tokio::task::spawn_blocking(move || a.delete(&id, &password))
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
            {
                Ok(()) => {
                    self.stop_telegram(&acct.id);
                    if let Some(os) = self
                        .oses
                        .lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .remove(&acct.id)
                    {
                        os.shutdown();
                    }
                    self.accounts.sessions_drop_for(&acct.id);
                    let mut r = Reply::json(200, json!({ "ok": true }));
                    r.set_cookie = Some(
                        "kestrel_session=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0".into(),
                    );
                    r
                }
                Err(e) => Reply::json(400, json!({ "error": e })),
            };
        }
        // Send feedback (Settings → About): kept on the server for its owner, who gets a push.
        if (req.method.as_str(), route.as_str()) == ("POST", "/v1/feedback") {
            let text: String = field(&body_json(&req), "text")
                .trim()
                .chars()
                .take(4000)
                .collect();
            if text.is_empty() {
                return Reply::json(400, json!({ "error": "Write something first." }));
            }
            let path = self.accounts.data_dir().join("feedback.jsonl");
            let day_ago = kestrel_core::realms::now_ms() - 86_400_000;
            let recent = std::fs::read_to_string(&path)
                .unwrap_or_default()
                .lines()
                .filter_map(|l| serde_json::from_str::<Value>(l).ok())
                .filter(|v| {
                    v["from"] == json!(acct.username) && v["at"].as_i64().unwrap_or(0) > day_ago
                })
                .count();
            if recent >= 20 {
                return Reply::json(
                    429,
                    json!({ "error": "That's a lot of feedback for one day. Thank you! Send more tomorrow." }),
                );
            }
            let line = json!({ "at": kestrel_core::realms::now_ms(), "from": acct.username, "text": text });
            let ok = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)
                .and_then(|mut f| std::io::Write::write_all(&mut f, format!("{line}\n").as_bytes()))
                .is_ok();
            if !ok {
                return Reply::json(
                    500,
                    json!({ "error": "Couldn't save it. Try again in a minute." }),
                );
            }
            if let (Some(push), Some(owner)) = (self.push.clone(), self.accounts.owner_id()) {
                if owner != acct.id {
                    let preview: String = text.chars().take(120).collect();
                    tokio::spawn(async move {
                        push.notify(&owner, "New feedback", &preview, "feedback")
                            .await;
                    });
                }
            }
            return Reply::json(200, json!({ "ok": true }));
        }
        if (req.method.as_str(), route.as_str()) == ("GET", "/v1/feedback") {
            if !self.is_owner(&acct.id) {
                return Reply::json(
                    403,
                    json!({ "error": "Only this server's owner reads feedback." }),
                );
            }
            let mut all: Vec<Value> =
                std::fs::read_to_string(self.accounts.data_dir().join("feedback.jsonl"))
                    .unwrap_or_default()
                    .lines()
                    .filter_map(|l| serde_json::from_str(l).ok())
                    .collect();
            all.reverse();
            all.truncate(200);
            return Reply::json(200, json!({ "feedback": all }));
        }
        if route.starts_with("/v1/gallery") {
            return self.handle_gallery(req, &route, acct).await;
        }
        if route.starts_with("/v1/telegram") {
            return self.handle_telegram(req, &route, acct).await;
        }
        // The owner's key numbers: accounts, sign-ups this week, paying accounts. Counts only.
        if route == "/v1/stats" && req.method == "GET" {
            if !self.is_owner(&acct.id) {
                return Reply::json(
                    403,
                    json!({ "error": "Only the server's owner can see this." }),
                );
            }
            let week = kestrel_core::realms::now_ms() - 7 * 24 * 3600 * 1000;
            return Reply::json(
                200,
                json!({
                    "accounts": self.accounts.count(),
                    "signupsThisWeek": self.accounts.count_since(week),
                    "paying": self.billing.as_ref().map(|b| b.paying()).unwrap_or(0),
                }),
            );
        }
        if route.starts_with("/v1/billing") {
            return self.handle_billing(req, &route, acct).await;
        }
        if route.starts_with("/v1/sync/") {
            return self.handle_cloud_sync(req, &route, acct).await;
        }
        let (code, v) = self.handle_api(req, &route, acct).await;
        Reply::json(code, v)
    }

    async fn handle_gallery(&self, req: Request, route: &str, acct: Account) -> Reply {
        let Some(g) = self.gallery.clone() else {
            return Reply::json(
                404,
                json!({ "error": "The gallery isn't available on this server." }),
            );
        };
        if req.method == "POST" && !req.csrf_header {
            return Reply::json(403, json!({ "error": "missing X-Kestrel header" }));
        }
        let (host, _) = match self.accounts.host(&acct.id) {
            Ok(h) => h,
            Err(e) => return Reply::json(500, json!({ "error": e })),
        };
        let store = host.store.clone();
        let counts = |seed: &kestrel_core::seed::Seed| {
            let v = serde_json::to_value(seed).unwrap_or_default();
            let mut c = serde_json::Map::new();
            for k in ["realms", "widgets", "apps", "recipes", "team", "rules"] {
                let n = v
                    .get(k)
                    .and_then(Value::as_array)
                    .map(|a| {
                        // A plain Home space isn't something you're sharing.
                        a.iter()
                            .filter(|x| {
                                k != "realms"
                                    || x.get("name").and_then(Value::as_str) != Some("Home")
                                    || x.get("system_rules")
                                        .and_then(Value::as_str)
                                        .is_some_and(|r| !r.trim().is_empty())
                            })
                            .count()
                    })
                    .unwrap_or(0);
                if n > 0 {
                    c.insert(k.into(), json!(n));
                }
            }
            Value::Object(c)
        };
        match (req.method.as_str(), route) {
            ("GET", "/v1/gallery") => {
                let list: Vec<Value> = g.list().iter().map(|e| e.public(&acct.id)).collect();
                Reply::json(200, json!({ "setups": list }))
            }
            ("POST", "/v1/gallery/publish") => {
                let v = body_json(&req);
                let (title, blurb, author) = (
                    field(&v, "title").to_string(),
                    field(&v, "blurb").to_string(),
                    field(&v, "author").to_string(),
                );
                let (t2, a2, b2) = (title.clone(), author.clone(), blurb.clone());
                let out = tokio::task::spawn_blocking(move || {
                    store.export_seed(&t2, &a2, &b2, "#FF5500")
                })
                .await
                .map_err(|e| e.to_string())
                .and_then(|r| r.map_err(|e| e.to_string()));
                let (seed, report) = match out {
                    Ok(x) => x,
                    Err(e) => return Reply::json(400, json!({ "error": e })),
                };
                let c = counts(&seed);
                let has_rules = seed
                    .realms
                    .iter()
                    .any(|r| !r.system_rules.trim().is_empty());
                let only_realms = c
                    .as_object()
                    .is_none_or(|m| m.keys().all(|k| k == "realms"));
                if only_realms && !has_rules {
                    return Reply::json(
                        400,
                        json!({ "error": "There's nothing to share yet — build some widgets, apps or rules first." }),
                    );
                }
                let raw = match serde_json::to_string(&seed) {
                    Ok(r) => r,
                    Err(e) => return Reply::json(500, json!({ "error": e.to_string() })),
                };
                match g.publish(&acct.id, &title, &blurb, &author, &raw, c) {
                    Ok(e) => Reply::json(
                        200,
                        json!({ "setup": e.public(&acct.id), "scrubbed": report }),
                    ),
                    Err(e) => Reply::json(400, json!({ "error": e })),
                }
            }
            (method, r) if r.starts_with("/v1/gallery/") => {
                let rest = &r["/v1/gallery/".len()..];
                let (id, action) = rest.split_once('/').unwrap_or((rest, ""));
                let Some(raw) = g.seed(id) else {
                    return Reply::json(404, json!({ "error": "That setup is gone." }));
                };
                match (method, action) {
                    ("GET", "") | ("POST", "preview") => {
                        let plan =
                            kestrel_core::seed::parse_seed(&raw).map(|s| store.plan_seed(&s));
                        match plan {
                            Ok(p) => Reply::json(200, json!({ "plan": p })),
                            Err(e) => Reply::json(400, json!({ "error": e.to_string() })),
                        }
                    }
                    ("POST", "install") => {
                        if g.added(id, &acct.id) {
                            return Reply::json(
                                400,
                                json!({ "error": "You already added this setup." }),
                            );
                        }
                        let s2 = store.clone();
                        let res = tokio::task::spawn_blocking(move || {
                            kestrel_core::seed::parse_seed(&raw).and_then(|s| s2.import_seed(&s))
                        })
                        .await;
                        match res {
                            Ok(Ok(plan)) => {
                                g.count_install(id, &acct.id);
                                if let Ok(os) = self.os(&acct.id) {
                                    if !plan.widgets.is_empty() {
                                        os.emit("kestrel:widgets", ());
                                    }
                                    if !plan.apps.is_empty() {
                                        os.emit("kestrel:apps", json!({ "open": false }));
                                    }
                                    if !plan.realms.is_empty() {
                                        os.emit("kestrel:realms", ());
                                    }
                                    if !plan.team.is_empty() {
                                        os.emit("kestrel:team", ());
                                    }
                                    if !plan.rules.is_empty() {
                                        os.emit("kestrel:rules", ());
                                    }
                                }
                                Reply::json(200, json!({ "plan": plan }))
                            }
                            Ok(Err(e)) => Reply::json(400, json!({ "error": e.to_string() })),
                            Err(e) => Reply::json(500, json!({ "error": e.to_string() })),
                        }
                    }
                    ("POST", "remove") => match g.remove(&acct.id, id) {
                        Ok(()) => Reply::json(200, json!({ "ok": true })),
                        Err(e) => Reply::json(400, json!({ "error": e })),
                    },
                    _ => Reply::json(404, json!({ "error": "Unknown endpoint." })),
                }
            }
            _ => Reply::json(404, json!({ "error": "Unknown endpoint." })),
        }
    }

    async fn handle_telegram(&self, req: Request, route: &str, acct: Account) -> Reply {
        let dir = self.accounts.user_dir(&acct.id);
        let (_, vault) = match self.accounts.host(&acct.id) {
            Ok(h) => h,
            Err(e) => return Reply::json(500, json!({ "error": e })),
        };
        if req.method == "POST" && !req.csrf_header {
            return Reply::json(403, json!({ "error": "missing X-Kestrel header" }));
        }
        let status = |l: Option<crate::telegram::Link>| match l {
            Some(l) => {
                json!({ "connected": true, "bot": l.bot, "linked": l.chat_id.is_some(), "code": l.code })
            }
            None => json!({ "connected": false }),
        };
        match (req.method.as_str(), route) {
            ("GET", "/v1/telegram") => Reply::json(200, status(crate::telegram::load(&dir))),
            ("POST", "/v1/telegram/connect") => {
                let token =
                    zeroize::Zeroizing::new(field(&body_json(&req), "token").trim().to_string());
                let bot = match crate::telegram::check_token(&token).await {
                    Ok(b) => b,
                    Err(e) => return Reply::json(400, json!({ "error": e })),
                };
                if let Err(e) = vault.set_named_secret(crate::telegram::TOKEN_NAME, &token) {
                    return Reply::json(500, json!({ "error": e.to_string() }));
                }
                let link = crate::telegram::Link {
                    bot,
                    chat_id: None,
                    code: Some(crate::telegram::new_code()),
                    offset: 0,
                };
                if let Err(e) = crate::telegram::save(&dir, &link) {
                    return Reply::json(500, json!({ "error": e }));
                }
                self.start_telegram(&acct.id);
                Reply::json(200, status(Some(link)))
            }
            ("POST", "/v1/telegram/disconnect") => {
                self.stop_telegram(&acct.id);
                let _ = vault.clear_named_secret(crate::telegram::TOKEN_NAME);
                crate::telegram::forget(&dir);
                Reply::json(200, json!({ "connected": false }))
            }
            _ => Reply::json(404, json!({ "error": "Unknown endpoint." })),
        }
    }

    async fn handle_billing(&self, req: Request, route: &str, acct: Account) -> Reply {
        let owner = self.is_owner(&acct.id);
        let Some(b) = self.billing.clone() else {
            return Reply::json(
                200,
                json!({ "available": false, "owner": owner, "plans": crate::billing::catalog() }),
            );
        };
        let base = format!(
            "{}://{}",
            if req.https || !req.secure_context {
                "https"
            } else {
                "http"
            },
            req.host
        );
        let base = if req.host.starts_with("localhost") || req.host.starts_with("127.") {
            format!("http://{}", req.host)
        } else {
            base
        };
        match (req.method.as_str(), route) {
            ("GET", "/v1/billing") => Reply::json(
                200,
                json!({
                    "available": b.enabled(),
                    "owner": owner,
                    "plans": crate::billing::catalog(),
                    "state": b.state(&acct.id),
                    "routineRunsLeft": b.routine_runs_left(&acct.id, owner),
                    "storageLimit": b.storage_limit(&acct.id, owner),
                    "storageUsed": dir_size(&self.accounts.user_dir(&acct.id).join("files")),
                }),
            ),
            ("POST", "/v1/billing/checkout") => {
                if !req.csrf_header {
                    return Reply::json(403, json!({ "error": "missing X-Kestrel header" }));
                }
                let plan = crate::billing::Plan::parse(field(&body_json(&req), "plan"))
                    .filter(|p| *p != crate::billing::Plan::Free);
                let Some(plan) = plan else {
                    return Reply::json(400, json!({ "error": "Pick Pro or Max." }));
                };
                match b.checkout(&acct.id, &acct.username, plan, &base).await {
                    Ok(url) => Reply::json(200, json!({ "url": url })),
                    Err(e) => Reply::json(400, json!({ "error": e })),
                }
            }
            ("POST", "/v1/billing/portal") => {
                if !req.csrf_header {
                    return Reply::json(403, json!({ "error": "missing X-Kestrel header" }));
                }
                match b.portal(&acct.id, &base).await {
                    Ok(url) => Reply::json(200, json!({ "url": url })),
                    Err(e) => Reply::json(400, json!({ "error": e })),
                }
            }
            _ => Reply::json(404, json!({ "error": "Unknown endpoint." })),
        }
    }

    /// Kestrel Cloud ⇄ desktop: the same end-to-end encrypted snapshots as folder sync,
    /// through this account's private inbox (`users/<id>/sync`). The account's passphrase
    /// is generated here and lives in its vault; the desktop fetches it once at sign-in.
    async fn handle_cloud_sync(&self, req: Request, route: &str, acct: Account) -> Reply {
        let (host, vault) = match self.accounts.host(&acct.id) {
            Ok(h) => h,
            Err(e) => return Reply::json(500, json!({ "error": e })),
        };
        let dir = self.accounts.user_dir(&acct.id).join("sync");
        if let Err(e) = std::fs::create_dir_all(&dir) {
            return Reply::json(500, json!({ "error": e.to_string() }));
        }
        let passphrase = || -> Result<String, String> {
            if let Some(p) = vault.sync_passphrase().map_err(|e| e.to_string())? {
                return Ok(p.to_string());
            }
            let p = kestrel_core::realms::random_hex(24);
            vault.set_sync_passphrase(&p).map_err(|e| e.to_string())?;
            Ok(p)
        };
        // Merge whatever the desktop sent and refresh this server's own snapshot.
        let round = |store: Arc<kestrel_core::realms::RealmStore>,
                     dir: std::path::PathBuf,
                     pass: String| async move {
            tokio::task::spawn_blocking(move || {
                store
                    .sync_folder_now(&dir, &pass)
                    .map_err(|e| e.to_string())
            })
            .await
            .map_err(|e| e.to_string())?
        };
        let valid = |name: &str| {
            name.strip_suffix(".kestrel-sync").is_some_and(|stem| {
                !stem.is_empty()
                    && stem.len() <= 64
                    && stem
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            })
        };
        match (req.method.as_str(), route) {
            ("GET", "/v1/sync/passphrase") => match passphrase() {
                Ok(p) => Reply::json(200, json!({ "passphrase": p })),
                Err(e) => Reply::json(500, json!({ "error": e })),
            },
            ("GET", "/v1/sync/files") => {
                let pass = match passphrase() {
                    Ok(p) => p,
                    Err(e) => return Reply::json(500, json!({ "error": e })),
                };
                if let Err(e) = round(host.store.clone(), dir.clone(), pass).await {
                    return Reply::json(500, json!({ "error": e }));
                }
                let files: Vec<Value> = std::fs::read_dir(&dir)
                    .map(|rd| {
                        rd.flatten()
                            .filter_map(|e| {
                                let name = e.file_name().to_str()?.to_string();
                                let m = e.metadata().ok()?;
                                valid(&name).then(|| json!({ "name": name, "size": m.len() }))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                Reply::json(200, json!({ "files": files }))
            }
            (method, r) if r.starts_with("/v1/sync/files/") => {
                let name = &r["/v1/sync/files/".len()..];
                if !valid(name) {
                    return Reply::json(400, json!({ "error": "Not a Kestrel sync file name." }));
                }
                let path = dir.join(name);
                match method {
                    "GET" => match std::fs::read(&path) {
                        Ok(bytes) => Reply {
                            status: 200,
                            content_type: "application/octet-stream",
                            body: bytes,
                            set_cookie: None,
                            csp: None,
                            frameable: false,
                            immutable: false,
                        },
                        Err(_) => Reply::json(404, json!({ "error": "No such file." })),
                    },
                    "PUT" => {
                        // Never let a device overwrite the server's own snapshot.
                        let me = host.store.device_id().unwrap_or_default();
                        if name == format!("{me}.kestrel-sync") {
                            return Reply::json(
                                400,
                                json!({ "error": "That name belongs to the server." }),
                            );
                        }
                        let tmp = dir.join(format!(".{name}.part"));
                        if let Err(e) = std::fs::write(&tmp, &req.body)
                            .and_then(|_| std::fs::rename(&tmp, &path))
                        {
                            return Reply::json(500, json!({ "error": e.to_string() }));
                        }
                        let pass = match passphrase() {
                            Ok(p) => p,
                            Err(e) => return Reply::json(500, json!({ "error": e })),
                        };
                        match round(host.store.clone(), dir.clone(), pass).await {
                            Ok(out) => Reply::json(200, json!({ "ok": true, "outcome": out })),
                            Err(e) => Reply::json(400, json!({ "error": e })),
                        }
                    }
                    _ => Reply::json(405, json!({ "error": "Use GET or PUT." })),
                }
            }
            _ => Reply::json(404, json!({ "error": "Unknown endpoint." })),
        }
    }

    async fn handle_api(&self, req: Request, route: &str, acct: Account) -> (u16, Value) {
        let (host, vault) = match self.accounts.host(&acct.id) {
            Ok(h) => h,
            Err(e) => return (500, json!({ "error": e })),
        };
        let store = host.store.clone();
        match (req.method.as_str(), route) {
            ("GET", "/v1/me") => {
                let keys: Vec<Value> = vault
                    .status()
                    .into_iter()
                    .filter(|k| !k.provider.uses_endpoint())
                    .map(|k| json!({ "provider": k.provider.id(), "hasKey": k.has_key, "masked": k.masked }))
                    .collect();
                let owner = self.accounts.owner_id().as_deref() == Some(acct.id.as_str());
                // Same rule as the account's OS (webos): a browser for everyone unless turned off.
                let browser = kestrel_core::ghost::GhostManager::browser_path().is_some()
                    && (owner
                        || std::env::var("KESTREL_SHARED_BROWSERS")
                            .map_or(true, |v| v.trim() != "0"));
                (
                    200,
                    json!({ "id": acct.id, "username": acct.username, "provider": acct.provider, "model": acct.model, "keys": keys, "owner": owner, "browser": browser, "twoStep": self.accounts.totp_on(&acct.id), "recovery": self.accounts.has_recovery(&acct.id), "passkeys": self.accounts.passkeys(&acct.id).len() }),
                )
            }
            ("POST", "/v1/keys") => {
                let v = body_json(&req);
                let Some(p) = Provider::parse(field(&v, "provider")).filter(|p| !p.uses_endpoint())
                else {
                    return (400, json!({ "error": "Pick a provider." }));
                };
                let key = zeroize::Zeroizing::new(field(&v, "key").to_string());
                let r = if key.trim().is_empty() {
                    vault.delete(p).map(|_| String::new())
                } else {
                    vault.set(p, &key)
                };
                match r {
                    Ok(masked) => {
                        if !key.trim().is_empty() {
                            let _ = self.accounts.set_model(
                                &acct.id,
                                p.id(),
                                if acct.provider == p.id() {
                                    &acct.model
                                } else {
                                    ""
                                },
                            );
                        }
                        (200, json!({ "ok": true, "masked": masked }))
                    }
                    Err(e) => (400, json!({ "error": e.to_string() })),
                }
            }
            ("GET", "/v1/models") => {
                let Some(p) = query_param(&req.path, "provider")
                    .and_then(Provider::parse)
                    .filter(|p| !p.uses_endpoint())
                else {
                    return (400, json!({ "error": "Pick a provider." }));
                };
                let cred = match vault.credential(p) {
                    Ok(Some(c)) => c,
                    _ => {
                        return (
                            400,
                            json!({ "error": format!("Add your {} key first.", p.label()) }),
                        )
                    }
                };
                match host.gateway.list_models(p, &cred).await {
                    Ok(mut list) => {
                        let free = |m: &str| m.ends_with(":free") || m.ends_with("/free");
                        // Without a key only the free models answer, so only offer those.
                        let keyless = p.free_without_key()
                            && !vault.status().iter().any(|k| k.provider == p && k.has_key);
                        if keyless {
                            list.retain(|m| free(m));
                        }
                        // Free models first (Kilo's auto-pick on top): that's where everyone starts.
                        list.sort_by_key(|m| {
                            (m != Provider::KILO_FREE_DEFAULT, !free(m), m.clone())
                        });
                        (200, json!({ "models": list, "keyless": keyless }))
                    }
                    Err(e) => (400, json!({ "error": e.to_string() })),
                }
            }
            ("POST", "/v1/settings") => {
                let v = body_json(&req);
                match self.accounts.set_model(
                    &acct.id,
                    field(&v, "provider"),
                    field(&v, "model").trim(),
                ) {
                    Ok(()) => (200, json!({ "ok": true })),
                    Err(e) => (400, json!({ "error": e })),
                }
            }
            ("GET", "/v1/status") => {
                let realms: Vec<Value> = store
                    .list()
                    .unwrap_or_default()
                    .into_iter()
                    .map(|r| json!({ "id": r.id, "name": r.name }))
                    .collect();
                (
                    200,
                    json!({ "version": env!("CARGO_PKG_VERSION"), "username": acct.username, "realms": realms, "provider": acct.provider, "model": acct.model }),
                )
            }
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
                let list: Vec<Value> = store
                    .routines(query_param(&req.path, "realmId"))
                    .unwrap_or_default()
                    .into_iter()
                    .map(|r| json!({ "id": r.id, "name": r.name, "schedule": kestrel_core::routines::describe_schedule(&r.schedule), "enabled": r.enabled, "lastStatus": r.last_status, "lastOutput": r.last_output, "lastRunAt": r.last_run_at }))
                    .collect();
                (200, json!({ "routines": list }))
            }
            ("POST", "/v1/ask") => {
                let v = body_json(&req);
                let text = field(&v, "text").trim().to_string();
                if text.is_empty() || text.len() > 8000 {
                    return (
                        400,
                        json!({ "error": "Type a message (up to 8000 characters)." }),
                    );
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
                let Some(provider) = Provider::parse(&acct.provider) else {
                    return (400, json!({ "error": "Pick a model in Settings first." }));
                };
                if acct.model.is_empty() {
                    return (
                        400,
                        json!({ "error": "Pick a model in Settings first.", "needsSetup": true }),
                    );
                }
                // Kilo's free models need no key: vault.credential hands back an anonymous one.
                if !matches!(vault.credential(provider), Ok(Some(_))) {
                    return (
                        400,
                        json!({ "error": format!("Add your {} key in Settings first.", provider.label()), "needsSetup": true }),
                    );
                }
                {
                    let mut b = self.busy.lock().unwrap_or_else(|p| p.into_inner());
                    if !b.insert(acct.id.clone()) {
                        return (
                            429,
                            json!({ "error": "Kestrel is still working on your last message." }),
                        );
                    }
                }
                let _guard = BusyGuard(&self.busy, acct.id.clone());
                // "Remind me to … Friday" from the phone: added right away, no model call.
                let (st, rid, ask) = (store.clone(), realm.id.clone(), text.clone());
                if let Ok(Some(reply)) =
                    tokio::task::spawn_blocking(move || st.quick_add_task(&rid, &ask, None)).await
                {
                    if let Ok(os) = self.os(&acct.id) {
                        os.emit("kestrel:tasks", ());
                    }
                    return (
                        200,
                        json!({ "reply": reply, "status": "ok", "realm": realm.name }),
                    );
                }
                let context = "The operator is using Kestrel's web or phone client on a shared server. They can't approve actions from here: anything that needs approval is declined automatically — say what you'd need under \"Needs you\". There is no shell on this server; use the file tools for files. Keep replies short and clear.";
                // The account's own OS lends its browser and files (the bare host has neither).
                let runner = match self.os(&acct.id) {
                    Ok(os) => os.routine_host(),
                    Err(_) => (*host).clone(),
                };
                match runner
                    .ask(&realm.id, provider, &acct.model, &text, context, &text)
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
            _ => (404, json!({ "error": "Unknown endpoint." })),
        }
    }

    pub async fn serve(self: Arc<Self>, listener: TcpListener) {
        let _ = self.me.set(Arc::downgrade(&self));
        match std::env::var("KESTREL_WELCOME") {
            Ok(raw) => match serde_json::from_str::<HashMap<String, Vec<Value>>>(&raw) {
                Ok(m) => println!(
                    "welcome: {} prepared entr{} for accounts",
                    m.len(),
                    if m.len() == 1 { "y" } else { "ies" }
                ),
                Err(e) => println!("welcome: KESTREL_WELCOME isn't valid JSON ({e})"),
            },
            Err(_) => println!("welcome: none prepared"),
        }
        for a in self.accounts.all() {
            self.start_telegram(&a.id);
            if let Ok((host, _)) = self.accounts.host(&a.id) {
                if let Some(files) = host.files.as_ref() {
                    seed_welcome(
                        &a.username,
                        self.is_owner(&a.id),
                        files,
                        &host.store,
                        &self.accounts.user_dir(&a.id),
                    );
                }
            }
        }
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
                if req.method == "GET" && req.path.split('?').next() == Some("/v1/events") {
                    return me.events(&mut sock, req).await;
                }
                if req.method == "GET" && req.path.split('?').next() == Some("/v1/browser/live") {
                    return me.browser_live(&mut sock, req).await;
                }
                let reply = me.handle(req).await;
                respond(&mut sock, reply).await;
            });
        }
    }
}

/// Total size of the files under `dir` (for plan storage limits).
fn dir_size(dir: &std::path::Path) -> u64 {
    let mut total = 0;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            match e.metadata() {
                Ok(m) if m.is_dir() => stack.push(e.path()),
                Ok(m) => total += m.len(),
                Err(_) => {}
            }
        }
    }
    total
}

/// Files the operator prepared for a specific person (`KESTREL_WELCOME`, JSON:
/// `{"username": [{"name": "About me.md", "text": "…"}]}`), put in that account's
/// `Context` folder the first time its OS starts, so the setup guide already knows them.
/// Each file is written once: never again after it exists or was deleted, never overwritten.
/// The key `@owner` matches the server's owner account, whatever its username.
///
/// Entries can also set the account up to work for them, delivered once each the same way:
/// `{"agent": {"name", "role", "tools": [groups]}}` adds a specialist, and
/// `{"routine": {"name", "prompt", "schedule"}}` adds a routine (in the first space, on the
/// server's free model). Deleting one in the OS keeps it deleted.
fn seed_welcome(
    username: &str,
    owner: bool,
    files: &kestrel_core::files::Files,
    store: &kestrel_core::realms::RealmStore,
    user_dir: &std::path::Path,
) {
    let Ok(raw) = std::env::var("KESTREL_WELCOME") else {
        return;
    };
    let Ok(map) = serde_json::from_str::<HashMap<String, Vec<Value>>>(&raw) else {
        eprintln!("KESTREL_WELCOME isn't valid JSON; ignored");
        return;
    };
    let list: Vec<&Value> = map
        .iter()
        // A key may list several people: "sam@example.com|@owner".
        .filter(|(k, _)| {
            k.split('|')
                .map(str::trim)
                .any(|k| k.eq_ignore_ascii_case(username.trim()) || (owner && k == "@owner"))
        })
        .flat_map(|(_, v)| v.iter())
        .collect();
    if list.is_empty() {
        println!(
            "welcome: nothing prepared for an account{}",
            if owner { " (the owner)" } else { "" }
        );
        return;
    }
    let done_path = user_dir.join("welcome.done");
    let mut done: Vec<String> = std::fs::read_to_string(&done_path)
        .map(|s| s.lines().map(str::to_string).collect())
        .unwrap_or_default();
    for f in list {
        if let Some(a) = f.get("agent") {
            let key = format!("agent:{}", field(a, "name"));
            if !done.contains(&key) {
                let tools: Vec<String> = a
                    .get("tools")
                    .and_then(Value::as_array)
                    .map(|t| {
                        t.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                match store.save_team_agent(field(a, "name"), field(a, "role"), &tools, "", "") {
                    Ok(t) => {
                        println!("welcome: agent {} is on an account's team", t.name);
                        done.push(key);
                    }
                    Err(e) => println!("welcome: couldn't add agent {}: {e}", field(a, "name")),
                }
            }
            continue;
        }
        if let Some(r) = f.get("routine") {
            let key = format!("routine:{}", field(r, "name"));
            if !done.contains(&key) {
                let Some(realm) = store.list().ok().and_then(|v| v.into_iter().next()) else {
                    continue;
                };
                let draft = kestrel_core::routines::RoutineDraft {
                    id: None,
                    realm_id: realm.id,
                    name: field(r, "name").to_string(),
                    kind: "prompt".into(),
                    target: field(r, "prompt").to_string(),
                    inputs: Default::default(),
                    schedule: field(r, "schedule").to_string(),
                    runner: "metal".into(),
                    enabled: true,
                    provider: "kilo".into(),
                    model: "kilo-auto/free".into(),
                };
                match store.save_routine(&draft) {
                    Ok(saved) => {
                        println!("welcome: routine {} is set up for an account", saved.name);
                        done.push(key);
                    }
                    Err(e) => println!("welcome: couldn't add routine {}: {e}", draft.name),
                }
            }
            continue;
        }
        let (name, text) = (field(f, "name"), field(f, "text"));
        if name.is_empty() || text.is_empty() {
            continue;
        }
        if done.iter().any(|d| d == name) {
            println!("welcome: {name} was already delivered earlier");
            continue;
        }
        let exists = files.root().join("Context").join(name).exists();
        match if exists {
            Ok(String::new())
        } else {
            files.upload("Context", name, text.as_bytes())
        } {
            Ok(_) => {
                println!("welcome: {name} is in an account's Context folder");
                done.push(name.to_string());
            }
            Err(e) => println!("welcome: couldn't add {name}: {e}"),
        }
    }
    let _ = std::fs::write(&done_path, done.join("\n"));
}

#[cfg(test)]
mod login_tests {
    use super::*;

    #[test]
    fn wrong_passwords_lock_the_name_for_longer_each_time() {
        assert_eq!(lockout(4), Duration::ZERO);
        assert_eq!(lockout(5), Duration::from_secs(30));
        assert_eq!(lockout(6), Duration::from_secs(60));
        assert_eq!(lockout(40), Duration::from_secs(900));
        let who = "lockout-test-user";
        for _ in 0..4 {
            login_result(who, false);
        }
        assert!(login_locked(who).is_none(), "four mistakes are allowed");
        login_result(who, false);
        assert!(login_locked(who).is_some(), "the fifth locks it");
        login_result(who, true);
        assert!(login_locked(who).is_none(), "signing in clears it");
        assert_eq!(plain_wait(Duration::from_secs(90)), "2 minutes");
    }
}
