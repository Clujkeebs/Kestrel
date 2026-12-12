//! Signing in to a remote connector (MCP authorization, OAuth 2.1): find the sign-in server
//! from the connector's address, register Kestrel as a client on the spot (dynamic client
//! registration), send the person to sign in with PKCE, then trade the code for tokens and
//! refresh them when they run out. All in Rust; tokens live in the vault, never in a prompt.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::time::Duration;

/// What a sign-in in progress needs to finish (kept in the vault while the person signs in).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Pending {
    pub server: String,
    pub resource: String,
    pub token_endpoint: String,
    pub client_id: String,
    #[serde(default)]
    pub client_secret: Option<String>,
    pub redirect_uri: String,
    pub verifier: String,
    pub created_at: i64,
}

/// Tokens after sign-in or a refresh.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Tokens {
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
    /// Unix ms when the access token stops working (0 = unknown).
    #[serde(default)]
    pub expires_at: i64,
    pub token_endpoint: String,
    pub client_id: String,
    #[serde(default)]
    pub client_secret: Option<String>,
    pub resource: String,
}

fn b64url(bytes: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

/// A PKCE verifier and its S256 challenge.
pub fn pkce() -> (String, String) {
    // 32 random bytes as hex (64 chars): within PKCE's 43–128 unreserved characters.
    let verifier = crate::realms::random_hex(32);
    let challenge = b64url(&Sha256::digest(verifier.as_bytes()));
    (verifier, challenge)
}

fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn http() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())
}

/// `https://host/path` → (`https://host`, `/path`).
fn split_origin(url: &str) -> Option<(String, String)> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    let scheme = if url.starts_with("https://") {
        "https"
    } else {
        "http"
    };
    let (host, path) = rest
        .split_once('/')
        .map(|(h, p)| (h, format!("/{p}")))
        .unwrap_or((rest, String::new()));
    Some((
        format!("{scheme}://{host}"),
        path.trim_end_matches('/').to_string(),
    ))
}

async fn get_json(c: &reqwest::Client, url: &str) -> Option<Value> {
    let r = c
        .get(url)
        .header("Accept", "application/json")
        .send()
        .await
        .ok()?;
    if !r.status().is_success() {
        return None;
    }
    r.json().await.ok()
}

/// Where to sign in for `resource`: its authorization server's metadata. `hint` is the
/// address a 401 pointed at, if any.
pub async fn discover(resource: &str, hint: Option<&str>) -> Result<Value, String> {
    let c = http()?;
    let (origin, path) = split_origin(resource).ok_or("Not a web address.")?;
    let mut tries: Vec<String> = hint
        .filter(|h| !h.is_empty())
        .map(|h| vec![h.to_string()])
        .unwrap_or_default();
    tries.push(format!(
        "{origin}/.well-known/oauth-protected-resource{path}"
    ));
    tries.push(format!("{origin}/.well-known/oauth-protected-resource"));
    let mut issuer = None;
    for t in &tries {
        if let Some(v) = get_json(&c, t).await {
            if let Some(a) = v
                .pointer("/authorization_servers/0")
                .and_then(Value::as_str)
            {
                issuer = Some(a.trim_end_matches('/').to_string());
                break;
            }
        }
    }
    // Older servers are their own authorization server.
    let issuer = issuer.unwrap_or_else(|| origin.clone());
    let (io, ip) = split_origin(&issuer).ok_or("Bad sign-in server address.")?;
    for u in [
        format!("{io}/.well-known/oauth-authorization-server{ip}"),
        format!("{io}/.well-known/oauth-authorization-server"),
        format!("{io}/.well-known/openid-configuration{ip}"),
        format!("{issuer}/.well-known/openid-configuration"),
    ] {
        if let Some(v) = get_json(&c, &u).await {
            if v.get("authorization_endpoint").is_some() && v.get("token_endpoint").is_some() {
                return Ok(v);
            }
        }
    }
    Err(
        "This connector doesn't offer sign-in Kestrel can use. Add it with an API key instead."
            .into(),
    )
}

/// Start signing in: register Kestrel with the sign-in server and build the address to open.
/// Returns (the address, what's needed to finish).
/// Where Kestrel's client document lives: beside the sign-in return address.
pub fn client_document_url(redirect_uri: &str) -> String {
    let origin = split_origin(redirect_uri)
        .map(|(o, _)| o)
        .unwrap_or_default();
    format!("{origin}/v1/oauth/client.json")
}

/// Kestrel described for sign-in servers that read an app's details from an address
/// (OAuth client ID metadata documents).
pub fn client_document(redirect_uri: &str) -> Value {
    serde_json::json!({
        "client_id": client_document_url(redirect_uri),
        "client_name": "Kestrel",
        "redirect_uris": [redirect_uri],
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none"
    })
}

pub async fn begin(
    server: &str,
    resource: &str,
    hint: Option<&str>,
    redirect_uri: &str,
    state: &str,
) -> Result<(String, Pending), String> {
    let meta = discover(resource, hint).await?;
    let s = |k: &str| {
        meta.get(k)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let (auth_ep, token_ep, reg_ep) = (
        s("authorization_endpoint"),
        s("token_endpoint"),
        s("registration_endpoint"),
    );
    let doc_ok = meta
        .get("client_id_metadata_document_supported")
        .and_then(Value::as_bool)
        .unwrap_or(false)
        && redirect_uri.starts_with("https://");
    // Register when the server lets apps register; otherwise (or when registering is refused)
    // name Kestrel by the address of its client document, which the server reads.
    let mut registered: Option<(String, Option<String>)> = None;
    let mut refusal = String::new();
    if !reg_ep.is_empty() {
        let c = http()?;
        let reg: Value = c
            .post(&reg_ep)
            .json(&serde_json::json!({
                "client_name": "Kestrel",
                "redirect_uris": [redirect_uri],
                "grant_types": ["authorization_code", "refresh_token"],
                "response_types": ["code"],
                "token_endpoint_auth_method": "none"
            }))
            .send()
            .await
            .map_err(|e| format!("couldn't register with the sign-in server: {e}"))?
            .json()
            .await
            .unwrap_or(Value::Null);
        match reg.get("client_id").and_then(Value::as_str) {
            Some(id) => {
                registered = Some((
                    id.to_string(),
                    reg.get("client_secret")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                ))
            }
            None => {
                refusal = reg
                    .get("error_description")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .chars()
                    .take(160)
                    .collect()
            }
        }
    }
    let (client_id, client_secret) = match registered {
        Some(r) => r,
        None if doc_ok => (client_document_url(redirect_uri), None),
        None if reg_ep.is_empty() => {
            return Err(
                "This connector needs an app registered by hand. Add it with an API key instead."
                    .into(),
            )
        }
        None => {
            return Err(format!(
                "This service only lets apps it has approved sign in{}. Reach it through Zapier for now.",
                if refusal.is_empty() {
                    String::new()
                } else {
                    format!(" (it said: {refusal})")
                }
            ))
        }
    };
    let (verifier, challenge) = pkce();
    let scope = meta
        .get("scopes_supported")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_default();
    let mut url = format!(
        "{auth_ep}{}response_type=code&client_id={}&redirect_uri={}&code_challenge={challenge}&code_challenge_method=S256&state={}&resource={}",
        if auth_ep.contains('?') { "&" } else { "?" },
        enc(&client_id),
        enc(redirect_uri),
        enc(state),
        enc(resource)
    );
    if !scope.is_empty() {
        url.push_str(&format!("&scope={}", enc(&scope)));
    }
    Ok((
        url,
        Pending {
            server: server.to_string(),
            resource: resource.to_string(),
            token_endpoint: token_ep,
            client_id,
            client_secret,
            redirect_uri: redirect_uri.to_string(),
            verifier,
            created_at: crate::realms::now_ms(),
        },
    ))
}

async fn token_request(token_endpoint: &str, form: Vec<(&str, String)>) -> Result<Value, String> {
    let body = form
        .iter()
        .map(|(k, v)| format!("{k}={}", enc(v)))
        .collect::<Vec<_>>()
        .join("&");
    let r = http()?
        .post(token_endpoint)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .header("Accept", "application/json")
        .body(body)
        .send()
        .await
        .map_err(|e| format!("couldn't reach the sign-in server: {e}"))?;
    let ok = r.status().is_success();
    let v: Value = r
        .json()
        .await
        .map_err(|_| "the sign-in server's answer wasn't readable".to_string())?;
    if !ok || v.get("access_token").is_none() {
        return Err(format!(
            "sign-in didn't finish: {}",
            v.get("error_description")
                .or_else(|| v.get("error"))
                .and_then(Value::as_str)
                .unwrap_or("no token")
        ));
    }
    Ok(v)
}

fn tokens_from(v: &Value, base: Tokens) -> Tokens {
    let expires_in = v.get("expires_in").and_then(Value::as_i64).unwrap_or(0);
    Tokens {
        access_token: v["access_token"].as_str().unwrap_or_default().to_string(),
        refresh_token: v
            .get("refresh_token")
            .and_then(Value::as_str)
            .map(str::to_string)
            .or(base.refresh_token),
        expires_at: if expires_in > 0 {
            crate::realms::now_ms() + expires_in * 1000
        } else {
            0
        },
        ..base
    }
}

/// Finish signing in with the code the sign-in page sent back.
pub async fn finish(p: &Pending, code: &str) -> Result<Tokens, String> {
    let mut form = vec![
        ("grant_type", "authorization_code".to_string()),
        ("code", code.to_string()),
        ("redirect_uri", p.redirect_uri.clone()),
        ("client_id", p.client_id.clone()),
        ("code_verifier", p.verifier.clone()),
        ("resource", p.resource.clone()),
    ];
    if let Some(s) = &p.client_secret {
        form.push(("client_secret", s.clone()));
    }
    let v = token_request(&p.token_endpoint, form).await?;
    Ok(tokens_from(
        &v,
        Tokens {
            access_token: String::new(),
            refresh_token: None,
            expires_at: 0,
            token_endpoint: p.token_endpoint.clone(),
            client_id: p.client_id.clone(),
            client_secret: p.client_secret.clone(),
            resource: p.resource.clone(),
        },
    ))
}

/// A new access token from the refresh token (when it expired or the connector said 401).
pub async fn refresh(t: &Tokens) -> Result<Tokens, String> {
    let rt = t
        .refresh_token
        .clone()
        .ok_or("No refresh token: sign in again.")?;
    let mut form = vec![
        ("grant_type", "refresh_token".to_string()),
        ("refresh_token", rt),
        ("client_id", t.client_id.clone()),
        ("resource", t.resource.clone()),
    ];
    if let Some(s) = &t.client_secret {
        form.push(("client_secret", s.clone()));
    }
    let v = token_request(&t.token_endpoint, form).await?;
    Ok(tokens_from(&v, t.clone()))
}

/// Whether the access token is (nearly) out of time.
pub fn expiring(t: &Tokens) -> bool {
    t.expires_at > 0 && t.expires_at - crate::realms::now_ms() < 60_000
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_challenge_is_s256_of_the_verifier() {
        let (v, c) = pkce();
        assert!(v.len() >= 43);
        assert_eq!(c, b64url(&Sha256::digest(v.as_bytes())));
        assert_eq!(
            split_origin("https://mcp.notion.com/mcp"),
            Some(("https://mcp.notion.com".into(), "/mcp".into()))
        );
        assert_eq!(enc("a b/c"), "a%20b%2Fc");
    }

    #[tokio::test]
    async fn full_sign_in_against_a_mock_server() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let b2 = base.clone();
        tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let base = b2.clone();
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 65536];
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]).to_string();
                    let path = req.split_whitespace().nth(1).unwrap_or("").to_string();
                    let body = if path.starts_with("/.well-known/oauth-protected-resource") {
                        serde_json::json!({ "authorization_servers": [format!("{base}/auth")] })
                            .to_string()
                    } else if path == "/.well-known/oauth-authorization-server/auth" {
                        serde_json::json!({ "authorization_endpoint": format!("{base}/auth/authorize"), "token_endpoint": format!("{base}/auth/token"), "registration_endpoint": format!("{base}/auth/register"), "scopes_supported": ["read"] }).to_string()
                    } else if path == "/auth/register" {
                        r#"{"client_id":"kestrel-123"}"#.to_string()
                    } else if path == "/auth/token" {
                        if req.contains("grant_type=refresh_token") {
                            r#"{"access_token":"tok-2","expires_in":3600}"#.to_string()
                        } else if req.contains("code=the-code") && req.contains("code_verifier=") {
                            r#"{"access_token":"tok-1","refresh_token":"ref-1","expires_in":3600}"#
                                .to_string()
                        } else {
                            r#"{"error":"invalid_grant"}"#.to_string()
                        }
                    } else {
                        String::new()
                    };
                    let status = if body.is_empty() {
                        "404 Not Found"
                    } else {
                        "200 OK"
                    };
                    let _ = sock.write_all(format!("HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{body}", body.len()).as_bytes()).await;
                });
            }
        });
        let resource = format!("{base}/mcp");
        let (url, pending) = begin(
            "notes",
            &resource,
            None,
            "https://kestrel.test/v1/oauth/callback",
            "acct.abc",
        )
        .await
        .unwrap();
        assert!(
            url.starts_with(&format!(
                "{base}/auth/authorize?response_type=code&client_id=kestrel-123"
            )),
            "{url}"
        );
        assert!(
            url.contains("code_challenge_method=S256")
                && url.contains("state=acct.abc")
                && url.contains("scope=read")
        );
        let t = finish(&pending, "the-code").await.unwrap();
        assert_eq!(
            (t.access_token.as_str(), t.refresh_token.as_deref()),
            ("tok-1", Some("ref-1"))
        );
        assert!(!expiring(&t));
        let t2 = refresh(&t).await.unwrap();
        assert_eq!(t2.access_token, "tok-2");
        assert_eq!(
            t2.refresh_token.as_deref(),
            Some("ref-1"),
            "the refresh token is kept"
        );
        assert!(finish(&pending, "wrong").await.is_err());
    }
}
