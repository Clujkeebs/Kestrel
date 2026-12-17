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
            realm_id: "realm_home".into(),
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
    // The result is the routine's (Home and Routines show it), not a chat message.
    let msgs = desk.messages("realm_home", 10).unwrap();
    assert!(
        !msgs.iter().any(|m| m.content.contains("All quiet")),
        "a routine's run stays out of the chat"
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

/// A stand-in for Kilo Gateway: lists models and streams an OpenAI-style answer.
async fn mock_kilo() -> String {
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
                let t = String::from_utf8_lossy(&req).to_string();
                let lower = t.to_ascii_lowercase();
                if lower.contains("authorization:") {
                    assert!(
                        lower.contains("authorization: bearer kilo-users-own-key"),
                        "the user's own key is used"
                    );
                } else {
                    // Keyless: only Kilo's free models answer without a key.
                    assert!(
                        t.starts_with("GET /models") || t.contains("\"model\":\"kilo-auto/free\""),
                        "a keyless request must be for a free model: {t}"
                    );
                }
                let (ctype, body) = if t.starts_with("GET /models") {
                    (
                        "application/json",
                        r#"{"data":[{"id":"openai/gpt-6:paid"},{"id":"z-ai/glm-5:free"}]}"#
                            .to_string(),
                    )
                } else {
                    ("text/event-stream", "data: {\"choices\":[{\"delta\":{\"content\":\"Hi from a free model.\"}}]}\n\ndata: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":5,\"completion_tokens\":4}}\n\ndata: [DONE]\n\n".to_string())
                };
                let head = format!("HTTP/1.1 200 OK\r\ncontent-type: {ctype}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", body.len());
                let _ = s.write_all(head.as_bytes()).await;
                let _ = s.write_all(body.as_bytes()).await;
            });
        }
    });
    format!("http://{addr}")
}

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

fn post(path: &str, cookie: Option<&str>, csrf: bool, body: &str) -> String {
    let c = cookie
        .map(|c| format!("cookie: {c}\r\n"))
        .unwrap_or_default();
    let x = if csrf { "x-kestrel: 1\r\n" } else { "" };
    format!("POST {path} HTTP/1.1\r\nhost: 127.0.0.1\r\n{c}{x}content-type: application/json\r\ncontent-length: {}\r\n\r\n{body}", body.len())
}

fn get(path: &str, cookie: &str) -> String {
    format!("GET {path} HTTP/1.1\r\nhost: 127.0.0.1\r\ncookie: {cookie}\r\nx-kestrel: 1\r\n\r\n")
}

fn cookie_of(head: &str) -> String {
    head.lines()
        .find_map(|l| l.strip_prefix("set-cookie: "))
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string()
}

#[tokio::test(flavor = "multi_thread")]
async fn accounts_bring_their_own_key_and_stay_isolated() {
    let root = std::env::temp_dir().join(format!("kestrel-web-{}", std::process::id()));
    let data = root.join("server");
    std::fs::create_dir_all(&data).unwrap();
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let addr = format!("127.0.0.1:{port}");
    let kilo = mock_kilo().await;
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_kestrel-runner"))
        .args(["--serve", &addr, "--data", data.to_str().unwrap()])
        .env("KESTREL_KILO_URL", &kilo)
        .env_remove("KESTREL_SYNC_PASSPHRASE")
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    for _ in 0..100 {
        if tokio::net::TcpStream::connect(&addr).await.is_ok() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    // The app page is public and locked down; no token anywhere.
    let (code, head, body) = http_raw(&addr, "GET / HTTP/1.1\r\nhost: x\r\n\r\n".into()).await;
    assert_eq!(code, 200);
    // Kestrel OS itself when the shell is built in; otherwise the small built-in page.
    assert!(
        body.contains("kestrel-host") || body.contains("Create an account"),
        "{body}"
    );
    assert!(head.contains("content-security-policy"));
    let (_, _, lite) = http_raw(&addr, "GET /lite HTTP/1.1\r\nhost: x\r\n\r\n".into()).await;
    assert!(lite.contains("Create an account") && lite.contains("Kilo"));
    assert!(
        http_raw(&addr, "GET /v1/server HTTP/1.1\r\nhost: x\r\n\r\n".into())
            .await
            .2
            .contains("\"firstAccount\":true")
    );

    let creds = r#"{"username":"sam","password":"correct horse"}"#;
    assert_eq!(
        http_raw(&addr, post("/v1/signup", None, false, creds))
            .await
            .0,
        403,
        "cross-site form posts are refused"
    );
    let (code, head, _) = http_raw(&addr, post("/v1/signup", None, true, creds)).await;
    assert_eq!(code, 200);
    let sam = cookie_of(&head);
    assert!(head.contains("HttpOnly") && head.contains("SameSite=Strict"));

    // No key at all: a new account chats on Kilo's free model straight away, sending no key.
    let (_, _, me) = http_raw(&addr, get("/v1/me", &sam)).await;
    assert!(
        me.contains("\"provider\":\"kilo\"")
            && me.contains("\"model\":\"kilo-auto/free\"")
            && !me.contains("\"hasKey\":true"),
        "{me}"
    );
    let (_, _, models) = http_raw(&addr, get("/v1/models?provider=kilo", &sam)).await;
    assert!(
        models.contains("z-ai/glm-5:free") && !models.contains("openai/gpt-6:paid"),
        "without a key only free models are offered: {models}"
    );
    let (code, _, r) = http_raw(
        &addr,
        post(
            "/v1/ask",
            Some(&sam),
            true,
            r#"{"text":"hi","realmId":"realm_home"}"#,
        ),
    )
    .await;
    assert_eq!(code, 200, "{r}");
    assert!(r.contains("Hi from a free model."), "{r}");

    // Another provider still needs the user's own key: there is no server-wide key.
    assert_eq!(
        http_raw(
            &addr,
            post(
                "/v1/settings",
                Some(&sam),
                true,
                r#"{"provider":"openai","model":"gpt-6"}"#
            )
        )
        .await
        .0,
        200
    );
    let (_, _, r) = http_raw(
        &addr,
        post(
            "/v1/ask",
            Some(&sam),
            true,
            r#"{"text":"hi","realmId":"realm_home"}"#,
        ),
    )
    .await;
    assert!(r.contains("needsSetup"), "{r}");

    // Bring your own key, see free models first, pick one, chat.
    let (code, _, r) = http_raw(
        &addr,
        post(
            "/v1/keys",
            Some(&sam),
            true,
            r#"{"provider":"kilo","key":"kilo-users-own-key-123"}"#,
        ),
    )
    .await;
    assert_eq!(code, 200, "{r}");
    let (_, _, models) = http_raw(&addr, get("/v1/models?provider=kilo", &sam)).await;
    let free = models.find("z-ai/glm-5:free").unwrap();
    let paid = models.find("openai/gpt-6:paid").unwrap();
    assert!(free < paid, "free models are listed first: {models}");
    assert_eq!(
        http_raw(
            &addr,
            post(
                "/v1/settings",
                Some(&sam),
                true,
                r#"{"provider":"kilo","model":"z-ai/glm-5:free"}"#
            )
        )
        .await
        .0,
        200
    );
    let (code, _, r) = http_raw(
        &addr,
        post(
            "/v1/ask",
            Some(&sam),
            true,
            r#"{"text":"hello","realmId":"realm_home"}"#,
        ),
    )
    .await;
    assert_eq!(code, 200);
    assert!(r.contains("Hi from a free model."), "{r}");
    assert!(http_raw(&addr, get("/v1/history?realmId=realm_home", &sam))
        .await
        .2
        .contains("Hi from a free model."));
    let keys_file = std::fs::read_dir(data.join("users"))
        .unwrap()
        .flatten()
        .next()
        .unwrap()
        .path()
        .join("keys.age");
    assert!(
        !std::fs::read(keys_file)
            .unwrap()
            .windows(10)
            .any(|w| w == b"kilo-users"),
        "keys are encrypted at rest"
    );

    // A second person sees none of it.
    let (code, head, _) = http_raw(
        &addr,
        post(
            "/v1/signup",
            None,
            true,
            r#"{"username":"jo","password":"another secret"}"#,
        ),
    )
    .await;
    assert_eq!(code, 200);
    let jo = cookie_of(&head);
    assert!(!http_raw(&addr, get("/v1/history?realmId=realm_home", &jo))
        .await
        .2
        .contains("free model"));
    assert!(
        !http_raw(&addr, get("/v1/me", &jo))
            .await
            .2
            .contains("\"hasKey\":true"),
        "jo has no key until jo adds one"
    );

    // The owner's key numbers: counts only, and only for the owner.
    let (code, _, stats) = http_raw(&addr, get("/v1/stats", &sam)).await;
    assert!(
        code == 200 && stats.contains("\"accounts\":2") && stats.contains("\"signupsThisWeek\":2"),
        "{stats}"
    );
    assert!(
        !stats.contains("jo") && !stats.contains("sam"),
        "no names: {stats}"
    );
    let (code, _, _) = http_raw(&addr, get("/v1/stats", &jo)).await;
    assert_eq!(code, 403, "only the owner sees the numbers");

    // Kestrel OS over IPC: each account is its own OS, and only the owner gets a terminal.
    let ipc = |cookie: &str, cmd: &str, args: &str| {
        post(&format!("/v1/ipc/{cmd}"), Some(cookie), true, args)
    };
    let (_, _, realms) = http_raw(&addr, ipc(&jo, "realm_list", "{}")).await;
    assert!(
        realms.contains("\"name\":\"Home\"") && !realms.contains("eBay"),
        "{realms}"
    );
    let (code, _, r) = http_raw(&addr, ipc(&jo, "pty_spawn", r#"{"cols":80,"rows":24}"#)).await;
    assert!(code == 400 && r.contains("Only the owner"), "{r}");
    let (code, _, r) = http_raw(
        &addr,
        ipc(
            &sam,
            "realm_create",
            r##"{"name":"Garden","systemRules":"","accentColor":"#CCFF00"}"##,
        ),
    )
    .await;
    assert_eq!(code, 200, "{r}");
    let (_, _, jr) = http_raw(&addr, ipc(&jo, "realm_list", "{}")).await;
    assert!(!jr.contains("Garden"), "realms are per account");
    let (code, _, r) = http_raw(&addr, ipc(&jo, "no_such_command", "{}")).await;
    assert!(code == 400 && r.contains("Unknown command"), "{r}");
    let (code, _, _) = http_raw(&addr, post("/v1/ipc/realm_list", Some(&jo), false, "{}")).await;
    assert_eq!(code, 401, "IPC needs the X-Kestrel header with a cookie");

    // Sign-in, wrong password, app-style bearer session, sign-out.
    assert_eq!(
        http_raw(
            &addr,
            post(
                "/v1/login",
                None,
                true,
                r#"{"username":"sam","password":"nope nope"}"#
            )
        )
        .await
        .0,
        401
    );
    let (code, _, body) = http_raw(&addr, post("/v1/login", None, true, creds)).await;
    assert_eq!(code, 200);
    let sid = serde_json::from_str::<serde_json::Value>(&body).unwrap()["session"]
        .as_str()
        .unwrap()
        .to_string();
    let (code, _, _) = http_raw(
        &addr,
        format!("GET /v1/me HTTP/1.1\r\nhost: x\r\nauthorization: Bearer {sid}\r\n\r\n"),
    )
    .await;
    assert_eq!(code, 200, "apps use the session as a bearer");
    assert_eq!(
        http_raw(
            &addr,
            format!("GET /v1/me HTTP/1.1\r\nhost: x\r\ncookie: {sam}\r\n\r\n")
        )
        .await
        .0,
        401,
        "cookie alone is not enough (CSRF)"
    );
    http_raw(&addr, post("/v1/logout", Some(&sam), true, "")).await;
    assert_eq!(http_raw(&addr, get("/v1/me", &sam)).await.0, 401);
    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(&root);
}
