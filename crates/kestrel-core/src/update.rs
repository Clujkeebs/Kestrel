//! Updates without a signing key: ask GitHub Releases for the newest version,
//! download this platform's installer through Rust, and refuse it unless its
//! SHA-256 matches the release's `SHA256SUMS` (exactly what `install.sh`
//! does). Signed in-place updates (tauri-plugin-updater) plug in on top once
//! the owner has a signing key; until then the installer is opened for the
//! operator to run.

use futures_util::StreamExt;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const REPO: &str = "clujkeebs/kestrel";
const MAX_INSTALLER: u64 = 1024 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current: String,
    pub latest: String,
    pub newer: bool,
    pub notes: String,
    pub published_at: String,
    pub page_url: String,
    /// The installer for this OS/arch, if the release has one.
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
    pub asset_size: Option<u64>,
    /// Missing = the download can't be verified, so Kestrel won't fetch it.
    pub sums_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
}

/// Parse "v1.2.3" / "1.2.3-beta.1" into comparable parts. Pre-releases sort before releases.
pub fn parse_version(v: &str) -> Option<(u64, u64, u64, bool)> {
    let v = v.trim().trim_start_matches('v');
    let (core, pre) = match v.split_once('-') {
        Some((c, _)) => (c, true),
        None => (v, false),
    };
    let mut it = core.split('.').map(|p| p.parse::<u64>().ok());
    Some((
        it.next()??,
        it.next().unwrap_or(Some(0))?,
        it.next().unwrap_or(Some(0))?,
        pre,
    ))
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some((a, b, c, ap)), Some((x, y, z, cp))) => (a, b, c, !ap) > (x, y, z, !cp),
        _ => false,
    }
}

/// Same choice as install.sh / install.ps1.
pub fn pick_asset(assets: &[Asset], os: &str, arch: &str) -> Option<Asset> {
    let find = |pred: &dyn Fn(&str) -> bool| assets.iter().find(|a| pred(&a.name)).cloned();
    match os {
        "macos" => {
            find(&|n| n.ends_with("universal.dmg")).or_else(|| find(&|n| n.ends_with(".dmg")))
        }
        "linux" => {
            let a = match arch {
                "x86_64" => "amd64",
                "aarch64" => "aarch64",
                _ => return None,
            };
            find(&|n| n.ends_with(&format!("_{a}.AppImage")))
        }
        "windows" => {
            let a = if arch == "aarch64" { "arm64" } else { "x64" };
            find(&|n| n.ends_with(&format!("_{a}-setup.exe")))
                .or_else(|| find(&|n| n.contains(&format!("_{a}")) && n.ends_with(".msi")))
        }
        _ => None,
    }
}

/// Release downloads must start with this (redirects to GitHub's asset CDN are fine).
pub fn release_prefix(repo: &str) -> String {
    format!("https://github.com/{repo}/releases/download/")
}

pub fn trusted_url(url: &str, prefix: &str) -> bool {
    url.starts_with(prefix) && !url[prefix.len()..].contains("..")
}

/// `prefix` = the only allowed download location (see `release_prefix`).
pub fn parse_release(
    v: &Value,
    current: &str,
    os: &str,
    arch: &str,
    prefix: &str,
) -> Option<UpdateInfo> {
    let latest = v.get("tag_name")?.as_str()?.to_string();
    let assets: Vec<Asset> = v
        .get("assets")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|x| {
                    Some(Asset {
                        name: x.get("name")?.as_str()?.to_string(),
                        url: x.get("browser_download_url")?.as_str()?.to_string(),
                        size: x.get("size").and_then(Value::as_u64).unwrap_or(0),
                    })
                })
                .filter(|a| trusted_url(&a.url, prefix))
                .collect()
        })
        .unwrap_or_default();
    let asset = pick_asset(&assets, os, arch);
    let sums = assets
        .iter()
        .find(|a| a.name == "SHA256SUMS")
        .map(|a| a.url.clone());
    Some(UpdateInfo {
        newer: is_newer(&latest, current),
        current: current.to_string(),
        notes: v
            .get("body")
            .and_then(Value::as_str)
            .unwrap_or("")
            .chars()
            .take(4000)
            .collect(),
        published_at: v
            .get("published_at")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        page_url: v
            .get("html_url")
            .and_then(Value::as_str)
            .filter(|u| u.starts_with("https://github.com/"))
            .unwrap_or("")
            .to_string(),
        asset_name: asset.as_ref().map(|a| a.name.clone()),
        asset_url: asset.as_ref().map(|a| a.url.clone()),
        asset_size: asset.map(|a| a.size),
        sums_url: sums,
        latest,
    })
}

/// From a releases list (or a single release), the newest one that isn't a draft.
pub fn newest_published(v: &Value) -> Option<&Value> {
    match v {
        Value::Array(list) => list
            .iter()
            .filter(|r| {
                r.get("draft").and_then(Value::as_bool) != Some(true) && r.get("tag_name").is_some()
            })
            .max_by(|a, b| {
                let tag = |r: &Value| {
                    r.get("tag_name")
                        .and_then(Value::as_str)
                        .and_then(parse_version)
                        .map(|(x, y, z, pre)| (x, y, z, !pre))
                };
                tag(a).cmp(&tag(b))
            }),
        Value::Object(_) if v.get("draft").and_then(Value::as_bool) != Some(true) => Some(v),
        _ => None,
    }
}

/// Expected hash for `name` from a SHA256SUMS file (`<hex>  <name>` or `<hex> *<name>`).
pub fn expected_sum(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|l| {
        let mut parts = l.split_whitespace();
        let hash = parts.next()?;
        let file = parts.next()?.trim_start_matches('*');
        (file == name && hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()))
            .then(|| hash.to_ascii_lowercase())
    })
}

#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error("Couldn't reach GitHub: {0}")]
    Network(String),
    #[error("{0}")]
    Refused(String),
}

pub struct Updater {
    http: reqwest::Client,
    api: String,
    prefix: String,
}

impl Updater {
    pub fn new() -> Self {
        // The list, not /latest: developer previews ship as pre-releases, which /latest skips.
        Self::with_api(
            &format!("https://api.github.com/repos/{REPO}/releases?per_page=10"),
            &release_prefix(REPO),
        )
    }

    pub fn with_api(api: &str, prefix: &str) -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .read_timeout(Duration::from_secs(60))
            .user_agent(concat!("KestrelOS/", env!("CARGO_PKG_VERSION")))
            .build()
            .expect("static reqwest config");
        Self {
            http,
            api: api.into(),
            prefix: prefix.into(),
        }
    }

    pub async fn check(&self, current: &str) -> Result<Option<UpdateInfo>, UpdateError> {
        let resp = self
            .http
            .get(&self.api)
            .header("accept", "application/vnd.github+json")
            .timeout(Duration::from_secs(20))
            .send()
            .await
            .map_err(|e| UpdateError::Network(e.to_string()))?;
        if resp.status().as_u16() == 404 {
            return Ok(None); // no published release yet
        }
        if !resp.status().is_success() {
            return Err(UpdateError::Network(format!(
                "GitHub answered {}",
                resp.status()
            )));
        }
        let v: Value = resp
            .json()
            .await
            .map_err(|e| UpdateError::Network(e.to_string()))?;
        let Some(release) = newest_published(&v) else {
            return Ok(None);
        };
        Ok(parse_release(
            release,
            current,
            std::env::consts::OS,
            std::env::consts::ARCH,
            &self.prefix,
        ))
    }

    /// Download the installer into `dir`, verify it, and return its path.
    /// A file that doesn't match SHA256SUMS is deleted and never opened.
    pub async fn download_verified(
        &self,
        info: &UpdateInfo,
        dir: &Path,
    ) -> Result<PathBuf, UpdateError> {
        let (Some(name), Some(url)) = (&info.asset_name, &info.asset_url) else {
            return Err(UpdateError::Refused(
                "This release has no installer for your platform yet.".into(),
            ));
        };
        let Some(sums_url) = &info.sums_url else {
            return Err(UpdateError::Refused("This release has no SHA256SUMS yet, so it can't be verified. Try again in a few minutes.".into()));
        };
        if !trusted_url(url, &self.prefix) || !trusted_url(sums_url, &self.prefix) {
            return Err(UpdateError::Refused(
                "Refusing a download that isn't from Kestrel's GitHub releases.".into(),
            ));
        }
        if name.contains('/') || name.contains('\\') || name.starts_with('.') {
            return Err(UpdateError::Refused("Unexpected installer name.".into()));
        }
        let sums = self.fetch_text(sums_url).await?;
        let expected = expected_sum(&sums, name).ok_or_else(|| {
            UpdateError::Refused(format!(
                "{name} isn't listed in SHA256SUMS — refusing to install."
            ))
        })?;
        let resp = self
            .http
            .get(url)
            .send()
            .await
            .map_err(|e| UpdateError::Network(e.to_string()))?;
        if !resp.status().is_success() {
            return Err(UpdateError::Network(format!(
                "download failed ({})",
                resp.status()
            )));
        }
        let part = dir.join(format!(".{name}.part"));
        let mut file = tokio::fs::File::create(&part)
            .await
            .map_err(|e| UpdateError::Refused(format!("can't write to {}: {e}", dir.display())))?;
        let mut hasher = Sha256::new();
        let mut total: u64 = 0;
        let mut stream = resp.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|e| UpdateError::Network(e.to_string()))?;
            total += chunk.len() as u64;
            if total > MAX_INSTALLER {
                let _ = tokio::fs::remove_file(&part).await;
                return Err(UpdateError::Refused(
                    "The installer is unexpectedly large — refusing it.".into(),
                ));
            }
            hasher.update(&chunk);
            tokio::io::AsyncWriteExt::write_all(&mut file, &chunk)
                .await
                .map_err(|e| UpdateError::Refused(e.to_string()))?;
        }
        tokio::io::AsyncWriteExt::flush(&mut file)
            .await
            .map_err(|e| UpdateError::Refused(e.to_string()))?;
        drop(file);
        let got: String = hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        if got != expected {
            let _ = tokio::fs::remove_file(&part).await;
            return Err(UpdateError::Refused(format!(
                "{name} doesn't match its published checksum — deleted it. Nothing was installed."
            )));
        }
        let target = dir.join(name);
        tokio::fs::rename(&part, &target)
            .await
            .map_err(|e| UpdateError::Refused(e.to_string()))?;
        #[cfg(unix)]
        if name.ends_with(".AppImage") {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755));
        }
        Ok(target)
    }

    async fn fetch_text(&self, url: &str) -> Result<String, UpdateError> {
        let resp = self
            .http
            .get(url)
            .timeout(Duration::from_secs(30))
            .send()
            .await
            .map_err(|e| UpdateError::Network(e.to_string()))?;
        if !resp.status().is_success() {
            return Err(UpdateError::Network(format!(
                "{} answered {}",
                url,
                resp.status()
            )));
        }
        let t = resp
            .text()
            .await
            .map_err(|e| UpdateError::Network(e.to_string()))?;
        Ok(t.chars().take(256 * 1024).collect())
    }
}

/// Give a verified installer to the OS: open .dmg/.exe/.msi, reveal an AppImage.
pub fn hand_to_os(path: &Path) -> Result<(), UpdateError> {
    let r = if path.extension().and_then(|e| e.to_str()) == Some("AppImage") {
        opener::reveal(path)
    } else {
        opener::open(path)
    };
    r.map_err(|e| {
        UpdateError::Refused(format!(
            "Downloaded and verified {}, but couldn't open it: {e}",
            path.display()
        ))
    })
}

impl Default for Updater {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    fn assets() -> Vec<Asset> {
        [
            "Kestrel_0.2.0_universal.dmg",
            "Kestrel_0.2.0_amd64.AppImage",
            "Kestrel_0.2.0_aarch64.AppImage",
            "Kestrel_0.2.0_x64-setup.exe",
            "Kestrel_0.2.0_x64_en-US.msi",
            "SHA256SUMS",
        ]
        .iter()
        .map(|n| Asset {
            name: n.to_string(),
            url: format!("https://github.com/{REPO}/releases/download/v0.2.0/{n}"),
            size: 1,
        })
        .collect()
    }

    #[test]
    fn versions_compare_like_semver() {
        assert!(is_newer("v0.2.0", "0.0.1"));
        assert!(is_newer("v1.0.0", "1.0.0-beta.2"));
        assert!(!is_newer("v1.0.0-beta.2", "1.0.0"));
        assert!(!is_newer("v0.0.1", "0.0.1"));
        assert!(
            !is_newer("nightly", "0.0.1"),
            "unparseable never claims to be newer"
        );
    }

    #[test]
    fn picks_the_same_asset_as_the_install_scripts() {
        let a = assets();
        assert_eq!(
            pick_asset(&a, "macos", "aarch64").unwrap().name,
            "Kestrel_0.2.0_universal.dmg"
        );
        assert_eq!(
            pick_asset(&a, "linux", "x86_64").unwrap().name,
            "Kestrel_0.2.0_amd64.AppImage"
        );
        assert_eq!(
            pick_asset(&a, "linux", "aarch64").unwrap().name,
            "Kestrel_0.2.0_aarch64.AppImage"
        );
        assert_eq!(
            pick_asset(&a, "windows", "x86_64").unwrap().name,
            "Kestrel_0.2.0_x64-setup.exe"
        );
        assert!(pick_asset(&a, "linux", "riscv64").is_none());
    }

    #[test]
    fn release_parsing_ignores_untrusted_links() {
        let v = json!({
            "tag_name": "v0.2.0", "body": "notes", "html_url": format!("https://github.com/{REPO}/releases/tag/v0.2.0"),
            "assets": [
                { "name": "Kestrel_0.2.0_amd64.AppImage", "browser_download_url": "https://evil.example/Kestrel_0.2.0_amd64.AppImage", "size": 5 },
                { "name": "SHA256SUMS", "browser_download_url": format!("https://github.com/{REPO}/releases/download/v0.2.0/SHA256SUMS"), "size": 5 }
            ]
        });
        let info = parse_release(&v, "0.0.1", "linux", "x86_64", &release_prefix(REPO)).unwrap();
        assert!(info.newer);
        assert_eq!(info.asset_url, None, "off-repo download links are dropped");
        assert!(info.sums_url.is_some());
    }

    #[test]
    fn sums_lookup_is_exact() {
        let h = "a".repeat(64);
        let sums = format!(
            "{h}  Kestrel_0.2.0_amd64.AppImage\n{}  *Kestrel_0.2.0_x64-setup.exe\nnot a line\n",
            "b".repeat(64)
        );
        assert_eq!(expected_sum(&sums, "Kestrel_0.2.0_amd64.AppImage"), Some(h));
        assert_eq!(
            expected_sum(&sums, "Kestrel_0.2.0_x64-setup.exe"),
            Some("b".repeat(64))
        );
        assert_eq!(expected_sum(&sums, "Kestrel_0.2.0_amd64"), None);
    }

    /// Tiny multi-request HTTP server: path -> body.
    async fn serve(routes: Vec<(&'static str, Vec<u8>)>) -> String {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let Ok((mut s, _)) = l.accept().await else {
                    break;
                };
                let routes = routes.clone();
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 8192];
                    let n = s.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let path = req.split_whitespace().nth(1).unwrap_or("/").to_string();
                    let body = routes
                        .iter()
                        .find(|(p, _)| path.ends_with(p))
                        .map(|(_, b)| b.clone());
                    let (status, body) = match body {
                        Some(b) => ("200 OK", b),
                        None => ("404 Not Found", b"nope".to_vec()),
                    };
                    let head = format!(
                        "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = s.write_all(head.as_bytes()).await;
                    let _ = s.write_all(&body).await;
                });
            }
        });
        format!("http://{addr}")
    }

    #[tokio::test]
    async fn download_is_verified_or_refused() {
        let payload = b"pretend installer bytes".to_vec();
        let good: String = Sha256::digest(&payload)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let bad = "0".repeat(64);
        let base = serve(vec![
            (
                "/v9/SHA256SUMS",
                format!("{good}  Kestrel_9_amd64.AppImage\n").into_bytes(),
            ),
            (
                "/v8/SHA256SUMS",
                format!("{bad}  Kestrel_9_amd64.AppImage\n").into_bytes(),
            ),
            ("/Kestrel_9_amd64.AppImage", payload.clone()),
        ])
        .await;
        let prefix = format!("{base}/o/r/releases/download/");
        let up = Updater::with_api(&format!("{base}/api"), &prefix);
        let dir = std::env::temp_dir().join(format!(
            "kestrel-update-{}-{}",
            std::process::id(),
            crate::realms::now_ms()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let mk = |tag: &str, n: &str| format!("{prefix}{tag}/{n}");
        let info = |tag: &str| UpdateInfo {
            current: "0.0.1".into(),
            latest: "v9.0.0".into(),
            newer: true,
            notes: String::new(),
            published_at: String::new(),
            page_url: String::new(),
            asset_name: Some("Kestrel_9_amd64.AppImage".into()),
            asset_url: Some(mk(tag, "Kestrel_9_amd64.AppImage")),
            asset_size: Some(10),
            sums_url: Some(mk(tag, "SHA256SUMS")),
        };

        let path = up.download_verified(&info("v9"), &dir).await.unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), payload);

        // Tampered: checksum mismatch → deleted, nothing left behind.
        std::fs::remove_file(&path).unwrap();
        let err = up.download_verified(&info("v8"), &dir).await.unwrap_err();
        assert!(err.to_string().contains("doesn't match"), "{err}");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);

        // Off-site links and unverifiable releases are refused before any download.
        let mut evil = info("v9");
        evil.asset_url = Some("https://evil.example/Kestrel_9_amd64.AppImage".into());
        assert!(up.download_verified(&evil, &dir).await.is_err());
        let mut unsigned = info("v9");
        unsigned.sums_url = None;
        assert!(up
            .download_verified(&unsigned, &dir)
            .await
            .unwrap_err()
            .to_string()
            .contains("SHA256SUMS"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn check_reads_the_latest_release() {
        let prefix = "https://github.com/o/r/releases/download/".to_string();
        let body = json!({
            "tag_name": "v0.3.0", "body": "Faster sync", "html_url": "https://github.com/o/r/releases/tag/v0.3.0", "published_at": "2026-11-20T00:00:00Z",
            "assets": [{ "name": "SHA256SUMS", "browser_download_url": format!("{prefix}v0.3.0/SHA256SUMS"), "size": 100 }]
        });
        let list = json!([
            { "tag_name": "v0.4.0", "draft": true, "assets": [] },
            body,
            { "tag_name": "v0.2.0", "draft": false, "prerelease": true, "assets": [] }
        ]);
        let base = serve(vec![("/api", list.to_string().into_bytes())]).await;
        let up = Updater::with_api(&format!("{base}/api"), &prefix);
        let info = up.check("0.0.1").await.unwrap().unwrap();
        assert!(info.newer);
        assert_eq!(
            info.latest, "v0.3.0",
            "newest non-draft wins; drafts are invisible"
        );
        assert_eq!(info.notes, "Faster sync");
        let none = Updater::with_api(&format!("{base}/missing"), &prefix)
            .check("0.0.1")
            .await
            .unwrap();
        assert!(none.is_none(), "no release yet is not an error");
    }
}
