//! End to end: the desktop schedules a Metal routine, the real kestrel-runner
//! binary picks it up from the encrypted sync folder, runs it (against a mock
//! Ollama), and the result syncs back to the desktop.

use kestrel_core::realms::RealmStore;
use kestrel_core::routines::RoutineDraft;
use std::process::Command;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const PASS: &str = "otter maple quartz lantern";

async fn mock_ollama() -> String {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = l.accept().await else {
                break;
            };
            tokio::spawn(async move {
                let mut req = Vec::new();
                let mut buf = vec![0u8; 64 * 1024];
                loop {
                    let n = s.read(&mut buf).await.unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    req.extend_from_slice(&buf[..n]);
                    let t = String::from_utf8_lossy(&req);
                    if let Some(h) = t.find("\r\n\r\n") {
                        let len = t[..h]
                            .lines()
                            .find_map(|l| {
                                l.to_ascii_lowercase()
                                    .strip_prefix("content-length: ")
                                    .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                            })
                            .unwrap_or(0);
                        if req.len() >= h + 4 + len {
                            break;
                        }
                    }
                }
                let body = "{\"message\":{\"role\":\"assistant\",\"content\":\"All quiet: 0 new orders.\"},\"done\":false}\n{\"done\":true,\"prompt_eval_count\":5,\"eval_count\":4}\n";
                let head = format!("HTTP/1.1 200 OK\r\ncontent-type: application/x-ndjson\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", body.len());
                let _ = s.write_all(head.as_bytes()).await;
                let _ = s.write_all(body.as_bytes()).await;
            });
        }
    });
    format!("http://{addr}")
}

#[tokio::test(flavor = "multi_thread")]
async fn metal_runs_a_desktop_routine_and_reports_back() {
    let root = std::env::temp_dir().join(format!("kestrel-metal-{}", std::process::id()));
    let (folder, desk_dir, metal_dir) = (root.join("sync"), root.join("desk"), root.join("metal"));
    for d in [&folder, &desk_dir, &metal_dir] {
        std::fs::create_dir_all(d).unwrap();
    }
    let desk = RealmStore::open(&desk_dir.join("kestrel_realms.db")).unwrap();
    let r = desk
        .save_routine(&RoutineDraft {
            realm_id: "realm_ebay".into(),
            name: "Order check".into(),
            kind: "prompt".into(),
            target: "Any new orders?".into(),
            schedule: "every:60".into(),
            runner: "metal".into(),
            enabled: true,
            provider: "ollama".into(),
            model: "llama3.2".into(),
            ..Default::default()
        })
        .unwrap();
    desk.run_routine_soon(&r.id).unwrap();
    desk.sync_folder_now(&folder, PASS).unwrap();

    let ollama = mock_ollama().await;
    let (f, m) = (folder.clone(), metal_dir.clone());
    let out = tokio::task::spawn_blocking(move || {
        Command::new(env!("CARGO_BIN_EXE_kestrel-runner"))
            .args([
                "--sync",
                f.to_str().unwrap(),
                "--data",
                m.to_str().unwrap(),
                "--once",
            ])
            .env("KESTREL_SYNC_PASSPHRASE", PASS)
            .env("OLLAMA_HOST", &ollama)
            .env("KESTREL_BROWSER", "/nonexistent")
            .output()
            .unwrap()
    })
    .await
    .unwrap();
    let log = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "runner failed: {log}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(log.contains("routine \"Order check\": ok"), "{log}");

    let back = desk.sync_folder_now(&folder, PASS).unwrap();
    assert_eq!(back.peers.len(), 1, "the runner shows up as a device");
    let got = desk.routine(&r.id).unwrap().unwrap();
    assert_eq!(got.last_status, "ok");
    assert!(got.last_output.contains("All quiet"), "{}", got.last_output);
    let msgs = desk.messages("realm_ebay", 10).unwrap();
    assert!(
        msgs.iter().any(|m| m.content.contains("All quiet")),
        "the run lands in the realm's history"
    );

    // Wrong passphrase: the runner refuses the folder's contents and says why.
    let out = Command::new(env!("CARGO_BIN_EXE_kestrel-runner"))
        .args([
            "--sync",
            folder.to_str().unwrap(),
            "--data",
            root.join("other").to_str().unwrap(),
            "--once",
        ])
        .env("KESTREL_SYNC_PASSPHRASE", "a different passphrase")
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&out.stdout).contains("passphrase doesn't match"));
    let _ = std::fs::remove_dir_all(&root);
}

/// Minimal HTTP client for the bridge test (no extra deps).
async fn http(
    addr: &str,
    method: &str,
    path: &str,
    token: Option<&str>,
    body: &str,
) -> (u16, serde_json::Value) {
    let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
    let auth = token
        .map(|t| format!("authorization: Bearer {t}\r\n"))
        .unwrap_or_default();
    let req = format!("{method} {path} HTTP/1.1\r\nhost: x\r\n{auth}content-type: application/json\r\ncontent-length: {}\r\n\r\n{body}", body.len());
    s.write_all(req.as_bytes()).await.unwrap();
    let mut out = Vec::new();
    s.read_to_end(&mut out).await.unwrap();
    let text = String::from_utf8_lossy(&out).to_string();
    let status: u16 = text.split_whitespace().nth(1).unwrap().parse().unwrap();
    let json = text
        .split_once("\r\n\r\n")
        .map(|(_, b)| serde_json::from_str(b).unwrap_or_default())
        .unwrap_or_default();
    (status, json)
}

#[tokio::test(flavor = "multi_thread")]
async fn phone_bridge_answers_with_a_token_and_reports_back() {
    let root = std::env::temp_dir().join(format!("kestrel-bridge-{}", std::process::id()));
    let (folder, data) = (root.join("sync"), root.join("metal"));
    std::fs::create_dir_all(&folder).unwrap();
    let bin = env!("CARGO_BIN_EXE_kestrel-runner");
    let pair = Command::new(bin)
        .args([
            "pair",
            "--sync",
            folder.to_str().unwrap(),
            "--data",
            data.to_str().unwrap(),
        ])
        .env("KESTREL_SYNC_PASSPHRASE", PASS)
        .output()
        .unwrap();
    assert!(
        pair.status.success(),
        "{}",
        String::from_utf8_lossy(&pair.stderr)
    );
    let token = std::fs::read_to_string(data.join("phone-token")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(data.join("phone-token"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600,
            "token file is private"
        );
    }
    let port = {
        std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port()
    };
    let addr = format!("127.0.0.1:{port}");
    let ollama = mock_ollama().await;
    let mut child = std::process::Command::new(bin)
        .args([
            "--sync",
            folder.to_str().unwrap(),
            "--data",
            data.to_str().unwrap(),
            "--serve",
            &addr,
        ])
        .env("KESTREL_SYNC_PASSPHRASE", PASS)
        .env("OLLAMA_HOST", &ollama)
        .env("KESTREL_BROWSER", "/nonexistent")
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    for _ in 0..100 {
        if tokio::net::TcpStream::connect(&addr).await.is_ok() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    let (code, _) = http(&addr, "GET", "/v1/status", None, "").await;
    assert_eq!(code, 401, "no token, no entry");
    let (code, _) = http(&addr, "GET", "/v1/status", Some(&"0".repeat(64)), "").await;
    assert_eq!(code, 401, "wrong token, no entry");
    let (code, st) = http(&addr, "GET", "/v1/status", Some(&token), "").await;
    assert_eq!(code, 200);
    assert!(st["realms"].as_array().unwrap().len() >= 3, "{st}");
    let (code, r) = http(&addr, "POST", "/v1/ask", Some(&token), r#"{"text":"any new orders?","realmId":"realm_ebay","provider":"ollama","model":"llama3.2"}"#).await;
    assert_eq!(code, 200, "{r}");
    assert_eq!(r["status"], "ok", "{r}");
    assert!(r["reply"].as_str().unwrap().contains("All quiet"), "{r}");
    let (code, _) = http(&addr, "POST", "/v1/ask", Some(&token), "not json").await;
    assert_eq!(code, 400);
    let _ = child.kill();
    let _ = child.wait();

    // The phone conversation is in the realm's history, so the desktop sees it after sync.
    let desk = RealmStore::open(&root.join("desk").join("kestrel_realms.db")).unwrap();
    let metal = RealmStore::open(&data.join("kestrel_realms.db")).unwrap();
    metal.sync_folder_now(&folder, PASS).unwrap();
    desk.sync_folder_now(&folder, PASS).unwrap();
    let msgs = desk.messages("realm_ebay", 10).unwrap();
    assert!(
        msgs.iter()
            .any(|m| m.content.contains("📱 any new orders?")),
        "{msgs:?}"
    );
    assert!(msgs.iter().any(|m| m.content.contains("All quiet")));
    let _ = std::fs::remove_dir_all(&root);
}

/// Raw HTTP returning (status, headers, body) for the cookie-flow test.
async fn http_raw(addr: &str, req: String) -> (u16, String, String) {
    let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
    s.write_all(req.as_bytes()).await.unwrap();
    let mut out = Vec::new();
    s.read_to_end(&mut out).await.unwrap();
    let text = String::from_utf8_lossy(&out).to_string();
    let (head, body) = text
        .split_once("\r\n\r\n")
        .map(|(h, b)| (h.to_string(), b.to_string()))
        .unwrap_or_default();
    (
        head.split_whitespace()
            .nth(1)
            .unwrap_or("0")
            .parse()
            .unwrap_or(0),
        head,
        body,
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn web_client_signs_in_with_a_cookie_and_blocks_csrf() {
    let root = std::env::temp_dir().join(format!("kestrel-web-{}", std::process::id()));
    let (folder, data) = (root.join("sync"), root.join("metal"));
    std::fs::create_dir_all(&folder).unwrap();
    let bin = env!("CARGO_BIN_EXE_kestrel-runner");
    assert!(Command::new(bin)
        .args([
            "pair",
            "--sync",
            folder.to_str().unwrap(),
            "--data",
            data.to_str().unwrap()
        ])
        .env("KESTREL_SYNC_PASSPHRASE", PASS)
        .output()
        .unwrap()
        .status
        .success());
    let token = std::fs::read_to_string(data.join("phone-token")).unwrap();
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let addr = format!("127.0.0.1:{port}");
    let mut child = std::process::Command::new(bin)
        .args([
            "--sync",
            folder.to_str().unwrap(),
            "--data",
            data.to_str().unwrap(),
            "--serve",
            &addr,
        ])
        .env("KESTREL_SYNC_PASSPHRASE", PASS)
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    for _ in 0..100 {
        if tokio::net::TcpStream::connect(&addr).await.is_ok() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    // The page itself is public and locked down by headers.
    let (code, head, body) = http_raw(&addr, "GET / HTTP/1.1\r\nhost: x\r\n\r\n".into()).await;
    assert_eq!(code, 200);
    assert!(body.contains("Sign in to your Kestrel"));
    assert!(head.contains("content-security-policy") && head.contains("frame-ancestors 'none'"));

    let login = |tok: &str, csrf: bool| {
        let b = format!("{{\"token\":\"{tok}\"}}");
        format!(
            "POST /v1/login HTTP/1.1\r\nhost: 127.0.0.1\r\n{}content-length: {}\r\n\r\n{b}",
            if csrf { "x-kestrel: 1\r\n" } else { "" },
            b.len()
        )
    };
    assert_eq!(
        http_raw(&addr, login(&token, false)).await.0,
        403,
        "cross-site form posts are refused"
    );
    assert_eq!(http_raw(&addr, login(&"f".repeat(64), true)).await.0, 401);
    let (code, head, _) = http_raw(&addr, login(&token, true)).await;
    assert_eq!(code, 200);
    let cookie = head
        .lines()
        .find_map(|l| l.strip_prefix("set-cookie: "))
        .unwrap()
        .to_string();
    assert!(
        cookie.contains("HttpOnly") && cookie.contains("SameSite=Strict"),
        "{cookie}"
    );
    let sid = cookie.split(';').next().unwrap().to_string();

    let get = |path: &str, csrf: bool| {
        format!(
            "GET {path} HTTP/1.1\r\nhost: x\r\ncookie: {sid}\r\n{}\r\n",
            if csrf { "x-kestrel: 1\r\n" } else { "" }
        )
    };
    let (code, _, body) = http_raw(&addr, get("/v1/status", true)).await;
    assert_eq!(code, 200, "{body}");
    assert_eq!(
        http_raw(&addr, get("/v1/status", false)).await.0,
        401,
        "cookie alone is not enough (CSRF)"
    );
    let (code, _, body) = http_raw(&addr, get("/v1/history?realmId=realm_ebay", true)).await;
    assert_eq!(code, 200);
    assert!(body.contains("\"messages\""));
    assert_eq!(http_raw(&addr, get("/v1/routines", true)).await.0, 200);
    // Sign out kills the session.
    http_raw(&addr, format!("POST /v1/logout HTTP/1.1\r\nhost: x\r\ncookie: {sid}\r\nx-kestrel: 1\r\ncontent-length: 0\r\n\r\n")).await;
    assert_eq!(http_raw(&addr, get("/v1/status", true)).await.0, 401);
    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(&root);
}
