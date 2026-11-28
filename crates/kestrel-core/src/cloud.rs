//! Kestrel Cloud ⇄ this computer. The desktop signs in to the operator's Kestrel server
//! with the same username and password, then trades end-to-end encrypted sync snapshots
//! with it ([`crate::sync`]): realms, chats, memory, widgets, apps, recipes and routines
//! follow the operator in both directions. The server keeps the account's passphrase in
//! the account's vault; here it's kept in the OS keychain with the session.

use crate::realms::{RealmError, RealmStore};
use crate::sync::SyncOutcome;
use crate::vault::{Vault, VaultError};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use zeroize::Zeroizing;

const LINK: &str = "cloud.link";
const EXT: &str = ".kestrel-sync";

/// The saved connection (keychain only).
#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct CloudLink {
    pub url: String,
    pub username: String,
    pub session: String,
    pub passphrase: String,
}

/// What the UI may see.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CloudStatus {
    pub connected: bool,
    pub url: Option<String>,
    pub username: Option<String>,
}

/// `kestrel.example.com` → `https://kestrel.example.com` (http only for localhost).
pub fn normalize_url(raw: &str) -> Result<String, String> {
    let t = raw.trim().trim_end_matches('/');
    let with = if t.contains("://") {
        t.to_string()
    } else {
        format!("https://{t}")
    };
    let u =
        reqwest::Url::parse(&with).map_err(|_| "That address doesn't look right.".to_string())?;
    let host = u.host_str().ok_or("That address has no host.")?;
    let local = host == "localhost" || host == "127.0.0.1";
    match u.scheme() {
        "https" => {}
        "http" if local => {}
        _ => return Err("Kestrel Cloud needs an https address.".into()),
    }
    Ok(u.origin().ascii_serialization())
}

impl Vault {
    pub fn cloud_link(&self) -> Result<Option<CloudLink>, VaultError> {
        let Some(raw) = self.store().get(LINK)?.map(Zeroizing::new) else {
            return Ok(None);
        };
        Ok(serde_json::from_str(&raw).ok())
    }

    pub fn set_cloud_link(&self, link: &CloudLink) -> Result<(), VaultError> {
        let raw = Zeroizing::new(serde_json::to_string(link).unwrap_or_default());
        self.store().set(LINK, &raw)
    }

    pub fn clear_cloud_link(&self) -> Result<(), VaultError> {
        self.store().delete(LINK)
    }

    pub fn cloud_status(&self) -> CloudStatus {
        match self.cloud_link().ok().flatten() {
            Some(l) => CloudStatus {
                connected: true,
                url: Some(l.url),
                username: Some(l.username),
            },
            None => CloudStatus {
                connected: false,
                url: None,
                username: None,
            },
        }
    }
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(300))
        .build()
        .unwrap_or_default()
}

async fn error_of(r: reqwest::Response) -> String {
    let status = r.status();
    let body: Value = r.json().await.unwrap_or(Value::Null);
    let msg = body
        .get("error")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    match status.as_u16() {
        401 => "Your Kestrel Cloud sign-in expired. Connect again.".into(),
        _ if !msg.is_empty() => msg,
        s => format!("Kestrel Cloud answered {s}."),
    }
}

/// Sign in to a Kestrel server and fetch this account's sync passphrase.
pub async fn connect(url: &str, username: &str, password: &str) -> Result<CloudLink, String> {
    let url = normalize_url(url)?;
    let c = client();
    let r = c
        .post(format!("{url}/v1/login"))
        .header("X-Kestrel", "1")
        .json(&json!({ "username": username.trim(), "password": password }))
        .send()
        .await
        .map_err(|e| format!("Couldn't reach {url}: {e}"))?;
    if !r.status().is_success() {
        return Err(error_of(r).await);
    }
    let v: Value = r.json().await.map_err(|e| e.to_string())?;
    let session = v
        .get("session")
        .and_then(Value::as_str)
        .ok_or("That server didn't return a session — is it a Kestrel server?")?
        .to_string();
    let r = c
        .get(format!("{url}/v1/sync/passphrase"))
        .bearer_auth(&session)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !r.status().is_success() {
        return Err(error_of(r).await);
    }
    let v: Value = r.json().await.map_err(|e| e.to_string())?;
    let passphrase = v
        .get("passphrase")
        .and_then(Value::as_str)
        .ok_or("This Kestrel server is too old for Kestrel Cloud sync — update it.")?
        .to_string();
    Ok(CloudLink {
        url,
        username: username.trim().to_string(),
        session,
        passphrase,
    })
}

/// One round: download the server's (and other devices') snapshots into `cache`, merge
/// them here, then upload this computer's own snapshot (the server merges it too).
pub async fn sync_now(
    link: &CloudLink,
    store: Arc<RealmStore>,
    cache: &Path,
) -> Result<SyncOutcome, String> {
    tokio::fs::create_dir_all(cache)
        .await
        .map_err(|e| format!("cache folder: {e}"))?;
    let me = store.device_id().map_err(|e| e.to_string())?;
    let mine = format!("{me}{EXT}");
    let c = client();
    let r = c
        .get(format!("{}/v1/sync/files", link.url))
        .bearer_auth(&link.session)
        .send()
        .await
        .map_err(|e| format!("Couldn't reach Kestrel Cloud: {e}"))?;
    if !r.status().is_success() {
        return Err(error_of(r).await);
    }
    let v: Value = r.json().await.map_err(|e| e.to_string())?;
    let names: Vec<String> = v
        .get("files")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|f| f.get("name").and_then(Value::as_str).map(str::to_string))
                .filter(|n| n.ends_with(EXT) && !n.contains(['/', '\\']) && *n != mine)
                .collect()
        })
        .unwrap_or_default();
    // Drop cached peers the server no longer has; keep our own snapshot.
    if let Ok(mut rd) = tokio::fs::read_dir(cache).await {
        while let Ok(Some(e)) = rd.next_entry().await {
            let n = e.file_name().to_string_lossy().to_string();
            if n.ends_with(EXT) && n != mine && !names.contains(&n) {
                let _ = tokio::fs::remove_file(e.path()).await;
            }
        }
    }
    for n in &names {
        let r = c
            .get(format!("{}/v1/sync/files/{n}", link.url))
            .bearer_auth(&link.session)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !r.status().is_success() {
            return Err(error_of(r).await);
        }
        let bytes = r.bytes().await.map_err(|e| e.to_string())?;
        tokio::fs::write(cache.join(n), &bytes)
            .await
            .map_err(|e| e.to_string())?;
    }
    let (dir, pass) = (cache.to_path_buf(), Zeroizing::new(link.passphrase.clone()));
    let outcome = tokio::task::spawn_blocking(move || store.sync_folder_now(&dir, &pass))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e: RealmError| e.to_string())?;
    let body = tokio::fs::read(cache.join(&mine))
        .await
        .map_err(|e| format!("couldn't read this computer's snapshot: {e}"))?;
    let r = c
        .put(format!("{}/v1/sync/files/{mine}", link.url))
        .bearer_auth(&link.session)
        .body(body)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !r.status().is_success() {
        return Err(error_of(r).await);
    }
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_must_be_https_except_localhost() {
        assert_eq!(
            normalize_url("kestrel.example.com/").unwrap(),
            "https://kestrel.example.com"
        );
        assert_eq!(
            normalize_url("http://localhost:7171").unwrap(),
            "http://localhost:7171"
        );
        assert!(normalize_url("http://kestrel.example.com").is_err());
    }

    #[test]
    fn the_link_lives_in_the_vault_and_status_hides_secrets() {
        let v = Vault::new(Box::new(crate::vault::MemoryStore::default()));
        assert!(!v.cloud_status().connected);
        v.set_cloud_link(&CloudLink {
            url: "https://k.example.com".into(),
            username: "sam".into(),
            session: "s3ss10n".into(),
            passphrase: "p4ss".into(),
        })
        .unwrap();
        let s = v.cloud_status();
        assert!(s.connected);
        let json = serde_json::to_string(&s).unwrap();
        assert!(!json.contains("s3ss10n") && !json.contains("p4ss"));
        v.clear_cloud_link().unwrap();
        assert!(!v.cloud_status().connected);
    }
}
