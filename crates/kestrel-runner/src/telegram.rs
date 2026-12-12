//! Text your Kestrel from Telegram. Each account can connect its own bot (made with
//! @BotFather); the token lives in the account's encrypted vault and is only ever used
//! here, in Rust. A one-time code links exactly one Telegram chat; anyone else who finds
//! the bot is told it's private. Messages run as an agent turn in the account's first
//! realm; anything that needs the operator's OK is held for the app, never done.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

pub const TOKEN_NAME: &str = "telegram.bot_token";
const API: &str = "https://api.telegram.org";

/// Telegram's API (overridable for tests with KESTREL_TELEGRAM_API).
fn api() -> String {
    std::env::var("KESTREL_TELEGRAM_API").unwrap_or_else(|_| API.to_string())
}
const MAX_MSG: usize = 4000;

/// Non-secret link state, in the account's private folder.
#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Link {
    /// The bot's @username.
    pub bot: String,
    /// The one Telegram chat allowed to talk to this Kestrel.
    pub chat_id: Option<i64>,
    /// One-time code to link a chat (cleared once used).
    pub code: Option<String>,
    /// getUpdates offset, so restarts don't replay messages.
    pub offset: i64,
}

fn link_path(user_dir: &Path) -> PathBuf {
    user_dir.join("telegram.json")
}

pub fn load(user_dir: &Path) -> Option<Link> {
    serde_json::from_slice(&std::fs::read(link_path(user_dir)).ok()?).ok()
}

pub fn save(user_dir: &Path, link: &Link) -> Result<(), String> {
    let tmp = user_dir.join(".telegram.json.part");
    std::fs::write(&tmp, serde_json::to_vec(link).map_err(|e| e.to_string())?)
        .and_then(|_| std::fs::rename(&tmp, link_path(user_dir)))
        .map_err(|e| e.to_string())
}

pub fn forget(user_dir: &Path) {
    let _ = std::fs::remove_file(link_path(user_dir));
}

/// A 6-digit pairing code.
pub fn new_code() -> String {
    let hex = kestrel_core::realms::random_hex(4);
    format!(
        "{:06}",
        u32::from_str_radix(&hex, 16).unwrap_or(0) % 1_000_000
    )
}

/// Does this message pair the chat? Accepts "/start 123456" (from a t.me deep link) or the bare code.
pub fn pairs(text: &str, code: &str) -> bool {
    let t = text.trim();
    let t = t.strip_prefix("/start").map(str::trim).unwrap_or(t);
    !code.is_empty() && t == code
}

/// Split a reply into Telegram-sized pieces on line breaks where possible.
pub fn chunks(text: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    for line in text.split_inclusive('\n') {
        if cur.len() + line.len() > MAX_MSG && !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
        let mut l = line;
        while l.len() > MAX_MSG {
            let mut cut = MAX_MSG;
            while !l.is_char_boundary(cut) {
                cut -= 1;
            }
            out.push(l[..cut].to_string());
            l = &l[cut..];
        }
        cur.push_str(l);
    }
    if !cur.trim().is_empty() {
        out.push(cur);
    }
    out
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(40))
        .build()
        .unwrap_or_default()
}

async fn call(token: &str, method: &str, body: Value) -> Result<Value, String> {
    let r = client()
        .post(format!("{}/bot{token}/{method}", api()))
        .json(&body)
        .send()
        .await
        // Never echo the URL: it contains the token.
        .map_err(|_| "Couldn't reach Telegram.".to_string())?;
    let v: Value = r
        .json()
        .await
        .map_err(|_| "Telegram sent something unexpected.".to_string())?;
    if v.get("ok").and_then(Value::as_bool) != Some(true) {
        return Err(v
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or("Telegram refused the request.")
            .to_string());
    }
    Ok(v.get("result").cloned().unwrap_or(Value::Null))
}

/// Check a bot token and return the bot's @username.
pub async fn check_token(token: &str) -> Result<String, String> {
    let t = token.trim();
    if !t.contains(':') || t.len() < 30 || t.chars().any(char::is_whitespace) {
        return Err(
            "That doesn't look like a bot token. BotFather sends one like 123456789:ABC…".into(),
        );
    }
    let me = call(t, "getMe", json!({})).await.map_err(|e| {
        if e.contains("Unauthorized") {
            "Telegram says that token isn't valid.".into()
        } else {
            e
        }
    })?;
    me.get("username")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| "Telegram didn't name the bot.".into())
}

pub async fn send(token: &str, chat: i64, text: &str) {
    for c in chunks(text) {
        let _ = call(token, "sendMessage", json!({ "chat_id": chat, "text": c })).await;
    }
}

/// What a turn needs: the bridge supplies it so this module stays free of HTTP details.
pub trait Turn: Send + Sync {
    /// Run `text` as an agent turn for the account; returns the reply.
    fn run(
        &self,
        text: String,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = String> + Send + '_>>;
}

/// Long-poll this account's bot until `cancel`. One per connected account.
pub async fn poll(
    token: String,
    user_dir: PathBuf,
    turn: Arc<dyn Turn>,
    cancel: CancellationToken,
) {
    let mut backoff = 1u64;
    loop {
        let Some(mut link) = load(&user_dir) else {
            return;
        };
        let res = tokio::select! {
            _ = cancel.cancelled() => return,
            r = call(&token, "getUpdates", json!({ "offset": link.offset, "timeout": 25, "allowed_updates": ["message"] })) => r,
        };
        let updates = match res {
            Ok(Value::Array(u)) => {
                backoff = 1;
                u
            }
            Ok(_) => vec![],
            Err(e) => {
                if e.contains("Unauthorized") {
                    eprintln!("telegram: the bot token was revoked; stopping");
                    return;
                }
                tokio::select! {
                    _ = cancel.cancelled() => return,
                    _ = tokio::time::sleep(Duration::from_secs(backoff)) => {}
                }
                backoff = (backoff * 2).min(60);
                continue;
            }
        };
        for u in updates {
            let id = u.get("update_id").and_then(Value::as_i64).unwrap_or(0);
            link.offset = link.offset.max(id + 1);
            let _ = save(&user_dir, &link);
            let Some(msg) = u.get("message") else {
                continue;
            };
            let Some(chat) = msg.pointer("/chat/id").and_then(Value::as_i64) else {
                continue;
            };
            let text = msg
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            match link.chat_id {
                Some(c) if c == chat => {
                    if text.trim().is_empty() {
                        send(&token, chat, "Send text — on a phone, your keyboard's microphone turns speech into text.").await;
                        continue;
                    }
                    let _ = call(
                        &token,
                        "sendChatAction",
                        json!({ "chat_id": chat, "action": "typing" }),
                    )
                    .await;
                    let reply = turn.run(text).await;
                    send(
                        &token,
                        chat,
                        if reply.trim().is_empty() {
                            "Done."
                        } else {
                            &reply
                        },
                    )
                    .await;
                }
                Some(_) => send(&token, chat, "This Kestrel is private.").await,
                None => {
                    if link.code.as_deref().is_some_and(|c| pairs(&text, c)) {
                        link.chat_id = Some(chat);
                        link.code = None;
                        let _ = save(&user_dir, &link);
                        send(&token, chat, "Linked. Text me anything — I'm your Kestrel. Things that need your OK wait for you in the app.").await;
                    } else {
                        send(&token, chat, "This Kestrel is private. To link it, open Kestrel → Settings → Account → Telegram and send the code shown there.").await;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairing_needs_the_exact_code() {
        assert!(pairs("/start 482913", "482913"));
        assert!(pairs("  482913 ", "482913"));
        assert!(!pairs("/start 482914", "482913"));
        assert!(!pairs("/start", ""));
        assert_eq!(new_code().len(), 6);
    }

    #[test]
    fn long_replies_are_split_for_telegram() {
        let text = "line\n".repeat(2000);
        let parts = chunks(&text);
        assert!(parts.len() >= 3 && parts.iter().all(|p| p.len() <= MAX_MSG));
        assert_eq!(parts.concat(), text);
        let one = "é".repeat(5000);
        assert!(chunks(&one).iter().all(|p| p.len() <= MAX_MSG));
        assert!(chunks("   ").is_empty());
    }

    #[test]
    fn links_round_trip_and_tokens_are_checked_locally_first() {
        let dir = std::env::temp_dir().join(format!("ktg-{}", kestrel_core::realms::random_hex(4)));
        std::fs::create_dir_all(&dir).unwrap();
        let l = Link {
            bot: "my_bot".into(),
            chat_id: None,
            code: Some("123456".into()),
            offset: 7,
        };
        save(&dir, &l).unwrap();
        assert_eq!(load(&dir), Some(l));
        forget(&dir);
        assert_eq!(load(&dir), None);
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        assert!(rt.block_on(check_token("not a token")).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
