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
