//! Minimal Chrome DevTools Protocol client. Drives the Chromium-family
//! browser already installed on the machine (Chrome, Edge, Chromium, Brave)
//! over a local WebSocket — no Node, no bundled browser.

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::process::{Child, Command};
use tokio::sync::{broadcast, mpsc, oneshot};

/// A protocol event (`Runtime.bindingCalled`, `Page.frameNavigated`, …).
#[derive(Debug, Clone)]
pub struct CdpEvent {
    pub session: Option<String>,
    pub method: String,
    pub params: Value,
}
use tokio_tungstenite::tungstenite::Message;

const CALL_TIMEOUT: Duration = Duration::from_secs(45);

type Pending = Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, String>>>>>;

pub struct Browser {
    tx: mpsc::UnboundedSender<Message>,
    pending: Pending,
    next: AtomicU64,
    child: tokio::sync::Mutex<Option<Child>>,
    events: broadcast::Sender<CdpEvent>,
}

/// A virtual screen for "headless" browsers on Linux servers: starts `Xvfb` once (1920×1080)
/// and returns its DISPLAY, or `None` where there's no Xvfb (or KESTREL_XVFB=off).
/// The connection the server's browser goes out through. Sites (Google, Reddit, Walmart,
/// Zillow, Indeed) block data-center addresses whatever the browser looks like; a home or
/// residential proxy is what gets through. `KESTREL_BROWSER_PROXY` is
/// `http://user:pass@host:port` (or without the login). Chrome can't send a proxy login by
/// itself, so a login goes through a small forwarder on 127.0.0.1 that adds it.
fn browser_proxy() -> Option<String> {
    use std::sync::OnceLock;
    static PROXY: OnceLock<Option<String>> = OnceLock::new();
    PROXY
        .get_or_init(|| {
            let raw = std::env::var("KESTREL_BROWSER_PROXY").ok()?;
            let u = reqwest::Url::parse(raw.trim()).ok()?;
            let host = u.host_str()?.to_string();
            let port = u.port_or_known_default().unwrap_or(8080);
            if u.username().is_empty() {
                return Some(format!("{}://{host}:{port}", u.scheme()));
            }
            let login = format!(
                "{}:{}",
                percent_decode(u.username()),
                percent_decode(u.password().unwrap_or(""))
            );
            proxy_forwarder(format!("{host}:{port}"), login)
        })
        .clone()
}

fn percent_decode(s: &str) -> String {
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
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Adds the proxy login to each connection Chrome opens, then just pipes bytes.
fn proxy_forwarder(upstream: String, login: String) -> Option<String> {
    use base64::Engine;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").ok()?;
    listener.set_nonblocking(true).ok()?;
    let addr = listener.local_addr().ok()?;
    let auth = format!(
        "Proxy-Authorization: Basic {}\r\n",
        base64::engine::general_purpose::STANDARD.encode(login)
    );
    let listener = tokio::net::TcpListener::from_std(listener).ok()?;
    tokio::spawn(async move {
        loop {
            let Ok((mut client, _)) = listener.accept().await else {
                continue;
            };
            let (upstream, auth) = (upstream.clone(), auth.clone());
            tokio::spawn(async move {
                // The request head, up to the blank line.
                let mut head = Vec::with_capacity(1024);
                let mut buf = [0u8; 4096];
                let split = loop {
                    let n = client.read(&mut buf).await.ok()?;
                    if n == 0 {
                        return None;
                    }
                    head.extend_from_slice(&buf[..n]);
                    if let Some(i) = head.windows(4).position(|w| w == b"\r\n\r\n") {
                        break i;
                    }
                    if head.len() > 32 * 1024 {
                        return None;
                    }
                };
                let line_end = head.windows(2).position(|w| w == b"\r\n")?;
                let mut out = head[..line_end + 2].to_vec();
                out.extend_from_slice(auth.as_bytes());
                out.extend_from_slice(&head[line_end + 2..split + 4]);
                out.extend_from_slice(&head[split + 4..]);
                let mut server = tokio::net::TcpStream::connect(&upstream).await.ok()?;
                server.write_all(&out).await.ok()?;
                tokio::io::copy_bidirectional(&mut client, &mut server)
                    .await
                    .ok()
            });
        }
    });
    Some(format!("http://{addr}"))
}

fn virtual_display() -> Option<String> {
    use std::sync::OnceLock;
    static DISPLAY: OnceLock<Option<String>> = OnceLock::new();
    DISPLAY
        .get_or_init(|| {
            if !cfg!(target_os = "linux") || std::env::var("KESTREL_XVFB").is_ok_and(|v| v == "off")
            {
                return None;
            }
            let xvfb = ["/usr/bin/Xvfb", "/usr/local/bin/Xvfb"]
                .into_iter()
                .find(|p| Path::new(p).exists())?;
            for n in 90..100 {
                let display = format!(":{n}");
                if Path::new(&format!("/tmp/.X11-unix/X{n}")).exists() {
                    continue; // taken (maybe ours from before a restart: a fresh one is safer)
                }
                let child = std::process::Command::new(xvfb)
                    .args([
                        display.as_str(),
                        "-screen",
                        "0",
                        "1920x1080x24",
                        "-nolisten",
                        "tcp",
                        "-ac",
                    ])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn();
                let Ok(mut child) = child else { return None };
                for _ in 0..50 {
                    if Path::new(&format!("/tmp/.X11-unix/X{n}")).exists() {
                        // Lives as long as Kestrel does.
                        std::mem::forget(child);
                        return Some(display);
                    }
                    if let Ok(Some(_)) = child.try_wait() {
                        break; // it exited: try the next number
                    }
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                let _ = child.kill();
            }
            None
        })
        .clone()
}

fn running_as_root() -> bool {
    #[cfg(unix)]
    {
        // The real uid, not $HOME/$USER: a server may give root a different home folder.
        std::fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|s| {
                s.lines()
                    .find(|l| l.starts_with("Uid:"))
                    .map(|l| l.split_whitespace().nth(2) == Some("0"))
            })
            .unwrap_or(false)
            || std::env::var("USER").map(|u| u == "root").unwrap_or(false)
            || std::env::var("HOME").map(|h| h == "/root").unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        false
    }
}

impl Browser {
    /// Launch `exe` headless (or headed) with an isolated profile directory.
    pub async fn launch(
        exe: &Path,
        profile: &Path,
        headless: bool,
    ) -> Result<Arc<Browser>, String> {
        tokio::fs::create_dir_all(profile)
            .await
            .map_err(|e| format!("profile dir: {e}"))?;
        let port_file = profile.join("DevToolsActivePort");
        let _ = tokio::fs::remove_file(&port_file).await;
        // Kestrel runs at most one browser per profile, so a leftover lock is always stale —
        // typically from before a restart, where the container's hostname changed and
        // Chromium would otherwise refuse the profile ("in use on another computer").
        for f in ["SingletonLock", "SingletonSocket", "SingletonCookie"] {
            let _ = tokio::fs::remove_file(profile.join(f)).await;
        }
        let mut cmd = Command::new(exe);
        cmd.arg("--remote-debugging-port=0")
            .arg(format!("--user-data-dir={}", profile.display()))
            .args([
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-extensions",
                "--disable-background-networking",
                "--disable-sync",
                "--disable-component-update",
                "--disable-default-apps",
                "--mute-audio",
                "--window-size=1280,800",
            ]);
        // Sites (Google sign-in above all) refuse browsers that look automated.
        cmd.arg("--disable-blink-features=AutomationControlled");
        if let Some(proxy) = browser_proxy() {
            cmd.arg(format!("--proxy-server={proxy}"));
        }
        if headless {
            // A server has no screen: run a normal Chrome on a virtual one (Xvfb) instead of
            // headless mode, which announces itself as "HeadlessChrome" with an impossible
            // 800×600 screen. Without Xvfb (or with KESTREL_XVFB=off), plain headless.
            match virtual_display() {
                Some(display) => {
                    cmd.env("DISPLAY", display);
                }
                None => {
                    cmd.arg("--headless=new");
                }
            }
        }
        // Chrome refuses to sandbox as root (containers); normal users keep the sandbox.
        if running_as_root() {
            cmd.arg("--no-sandbox");
        }
        cmd.arg("about:blank")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        let child = cmd
            .spawn()
            .map_err(|e| format!("couldn't start the browser at {}: {e}", exe.display()))?;

        // Chrome writes "<port>\n<ws path>" once DevTools is listening.
        let mut ws_url = None;
        for _ in 0..150 {
            if let Ok(s) = tokio::fs::read_to_string(&port_file).await {
                let mut lines = s.lines();
                if let (Some(port), Some(path)) = (lines.next(), lines.next()) {
                    ws_url = Some(format!("ws://127.0.0.1:{}{}", port.trim(), path.trim()));
                    break;
                }
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let ws_url = ws_url.ok_or("The browser started but DevTools never came up (15 s).")?;
        let (ws, _) = tokio_tungstenite::connect_async(&ws_url)
            .await
            .map_err(|e| format!("DevTools connect: {e}"))?;
        let (mut sink, mut stream) = ws.split();
        let (tx, mut rx) = mpsc::unbounded_channel::<Message>();
        let pending: Pending = Arc::default();
        let (events, _) = broadcast::channel::<CdpEvent>(256);
        let ev_tx = events.clone();

        tokio::spawn(async move {
            while let Some(m) = rx.recv().await {
                if sink.send(m).await.is_err() {
                    break;
                }
            }
        });
        let p2 = pending.clone();
        tokio::spawn(async move {
            while let Some(Ok(msg)) = stream.next().await {
                let Message::Text(text) = msg else { continue };
                let Ok(v) = serde_json::from_str::<Value>(&text) else {
                    continue;
                };
                if let Some(method) = v.get("method").and_then(Value::as_str) {
                    let _ = ev_tx.send(CdpEvent {
                        session: v
                            .get("sessionId")
                            .and_then(Value::as_str)
                            .map(str::to_string),
                        method: method.to_string(),
                        params: v.get("params").cloned().unwrap_or(Value::Null),
                    });
                    continue;
                }
                if let Some(id) = v.get("id").and_then(Value::as_u64) {
                    if let Some(tx) = p2.lock().unwrap_or_else(|p| p.into_inner()).remove(&id) {
                        let r = match v.get("error") {
                            Some(e) => Err(e
                                .get("message")
                                .and_then(Value::as_str)
                                .unwrap_or("CDP error")
                                .to_string()),
                            None => Ok(v.get("result").cloned().unwrap_or(Value::Null)),
                        };
                        let _ = tx.send(r);
                    }
                }
            }
            // Connection gone: fail everything still waiting.
            for (_, tx) in p2.lock().unwrap_or_else(|p| p.into_inner()).drain() {
                let _ = tx.send(Err("The browser closed.".into()));
            }
        });

        Ok(Arc::new(Browser {
            tx,
            pending,
            next: AtomicU64::new(1),
            child: tokio::sync::Mutex::new(Some(child)),
            events,
        }))
    }

    pub async fn call(
        &self,
        method: &str,
        params: Value,
        session: Option<&str>,
    ) -> Result<Value, String> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let mut msg = json!({ "id": id, "method": method, "params": params });
        if let Some(s) = session {
            msg["sessionId"] = json!(s);
        }
        let (tx, rx) = oneshot::channel();
        self.pending
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(id, tx);
        self.tx
            .send(Message::Text(msg.to_string().into()))
            .map_err(|_| "The browser closed.".to_string())?;
        match tokio::time::timeout(CALL_TIMEOUT, rx).await {
            Ok(Ok(r)) => r,
            Ok(Err(_)) => Err("The browser closed.".into()),
            Err(_) => {
                self.pending
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .remove(&id);
                Err(format!("{method} timed out"))
            }
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<CdpEvent> {
        self.events.subscribe()
    }

    /// Attach to the first existing page target (headed windows open with one).
    pub async fn first_page(self: &Arc<Self>) -> Result<Page, String> {
        let t = self.call("Target.getTargets", json!({}), None).await?;
        let target = t
            .get("targetInfos")
            .and_then(Value::as_array)
            .and_then(|a| {
                a.iter()
                    .find(|i| i.get("type").and_then(Value::as_str) == Some("page"))
            })
            .and_then(|i| i.get("targetId").and_then(Value::as_str))
            .map(str::to_string);
        let Some(target) = target else {
            return self.new_page().await;
        };
        let a = self
            .call(
                "Target.attachToTarget",
                json!({ "targetId": target, "flatten": true }),
                None,
            )
            .await?;
        let session = a
            .get("sessionId")
            .and_then(Value::as_str)
            .ok_or("no sessionId")?
            .to_string();
        let page = Page {
            browser: self.clone(),
            session,
            target,
        };
        page.cmd("Page.enable", json!({})).await?;
        Ok(page)
    }

    pub async fn new_page(self: &Arc<Self>) -> Result<Page, String> {
        let t = self
            .call("Target.createTarget", json!({ "url": "about:blank" }), None)
            .await?;
        let target = t
            .get("targetId")
            .and_then(Value::as_str)
            .ok_or("no targetId")?
            .to_string();
        let a = self
            .call(
                "Target.attachToTarget",
                json!({ "targetId": target, "flatten": true }),
                None,
            )
            .await?;
        let session = a
            .get("sessionId")
            .and_then(Value::as_str)
            .ok_or("no sessionId")?
            .to_string();
        let page = Page {
            browser: self.clone(),
            session,
            target,
        };
        page.cmd("Page.enable", json!({})).await?;
        Ok(page)
    }

    pub async fn shutdown(&self) {
        let _ = tokio::time::timeout(
            Duration::from_secs(2),
            self.call("Browser.close", json!({}), None),
        )
        .await;
        if let Some(mut c) = self.child.lock().await.take() {
            let _ = c.kill().await;
        }
    }

    pub async fn is_alive(&self) -> bool {
        matches!(
            self.child.lock().await.as_mut().map(|c| c.try_wait()),
            Some(Ok(None))
        )
    }
}

#[derive(Clone)]
pub struct Page {
    browser: Arc<Browser>,
    session: String,
    target: String,
}

impl Page {
    pub fn session(&self) -> &str {
        &self.session
    }

    /// Every CDP event from this page's browser (filter on `session`).
    pub fn subscribe(&self) -> broadcast::Receiver<CdpEvent> {
        self.browser.subscribe()
    }

    pub async fn cmd(&self, method: &str, params: Value) -> Result<Value, String> {
        self.browser.call(method, params, Some(&self.session)).await
    }

    /// Evaluate JS and return the JSON value (promises awaited).
    pub async fn eval(&self, expr: &str) -> Result<Value, String> {
        let r = self
            .cmd(
                "Runtime.evaluate",
                json!({ "expression": expr, "returnByValue": true, "awaitPromise": true }),
            )
            .await?;
        if let Some(ex) = r.get("exceptionDetails") {
            let msg = ex
                .pointer("/exception/description")
                .or_else(|| ex.get("text"))
                .and_then(Value::as_str)
                .unwrap_or("script error");
            return Err(msg.lines().next().unwrap_or("script error").to_string());
        }
        Ok(r.pointer("/result/value").cloned().unwrap_or(Value::Null))
    }

    pub async fn navigate(&self, url: &str) -> Result<(), String> {
        let r = self.cmd("Page.navigate", json!({ "url": url })).await?;
        if let Some(err) = r.get("errorText").and_then(Value::as_str) {
            return Err(format!("Couldn't open {url}: {err}"));
        }
        self.wait_ready(Duration::from_secs(30)).await
    }

    pub async fn wait_ready(&self, timeout: Duration) -> Result<(), String> {
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            if self
                .eval("document.readyState")
                .await
                .ok()
                .and_then(|v| v.as_str().map(str::to_string))
                .as_deref()
                == Some("complete")
            {
                return Ok(());
            }
            if tokio::time::Instant::now() > deadline {
                return Ok(()); // good enough: interactive pages may never reach "complete"
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
    }

    pub async fn screenshot_jpeg(&self) -> Result<String, String> {
        let r = self
            .cmd(
                "Page.captureScreenshot",
                json!({ "format": "jpeg", "quality": 55 }),
            )
            .await?;
        r.get("data")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| "no screenshot".into())
    }

    pub async fn insert_text(&self, text: &str) -> Result<(), String> {
        self.cmd("Input.insertText", json!({ "text": text }))
            .await
            .map(|_| ())
    }

    pub async fn press(&self, key: &str) -> Result<(), String> {
        let (code, kc) = match key {
            "Enter" => ("Enter", 13),
            "Tab" => ("Tab", 9),
            "Escape" => ("Escape", 27),
            "ArrowDown" => ("ArrowDown", 40),
            "ArrowUp" => ("ArrowUp", 38),
            "ArrowLeft" => ("ArrowLeft", 37),
            "ArrowRight" => ("ArrowRight", 39),
            "Backspace" => ("Backspace", 8),
            "Delete" => ("Delete", 46),
            "Home" => ("Home", 36),
            "End" => ("End", 35),
            "PageUp" => ("PageUp", 33),
            "PageDown" => ("PageDown", 34),
            _ => {
                return Err(format!(
                    "Unsupported key '{key}' (Enter, Tab, Escape, Backspace, Delete, arrows, Home, End, PageUp, PageDown)."
                ))
            }
        };
        for t in ["keyDown", "keyUp"] {
            let mut p = json!({ "type": t, "key": key, "code": code, "windowsVirtualKeyCode": kc });
            if t == "keyDown" && key == "Enter" {
                p["text"] = json!("\r");
            }
            self.cmd("Input.dispatchKeyEvent", p).await?;
        }
        Ok(())
    }

    pub async fn close(&self) {
        let _ = self
            .browser
            .call(
                "Target.closeTarget",
                json!({ "targetId": self.target }),
                None,
            )
            .await;
    }
}

/// Find a Chromium-family browser. `KESTREL_BROWSER` overrides.
pub fn find_browser() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("KESTREL_BROWSER")
        .map(PathBuf::from)
        .filter(|p| p.exists())
    {
        return Some(p);
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    #[cfg(target_os = "macos")]
    for app in [
        "Google Chrome",
        "Microsoft Edge",
        "Chromium",
        "Brave Browser",
    ] {
        candidates.push(PathBuf::from(format!(
            "/Applications/{app}.app/Contents/MacOS/{app}"
        )));
    }
    #[cfg(windows)]
    for base in ["ProgramFiles", "ProgramFiles(x86)", "LocalAppData"] {
        if let Some(b) = std::env::var_os(base) {
            let b = PathBuf::from(b);
            candidates.push(b.join("Google/Chrome/Application/chrome.exe"));
            candidates.push(b.join("Microsoft/Edge/Application/msedge.exe"));
            candidates.push(b.join("BraveSoftware/Brave-Browser/Application/brave.exe"));
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    for name in [
        "google-chrome",
        "google-chrome-stable",
        "chromium",
        "chromium-browser",
        "microsoft-edge",
        "brave-browser",
    ] {
        if let Some(paths) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&paths) {
                candidates.push(dir.join(name));
            }
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}
