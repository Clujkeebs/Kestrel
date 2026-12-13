//! Getting paid: Stripe payment links made with the operator's own Stripe secret key. The key
//! lives in the vault and is only ever sent to api.stripe.com, from Rust; the UI sees
//! `{ hasKey, masked }`.
//!
//! A payment link moves no money (the client pays on Stripe's page, into the operator's own
//! account), so the agent's `create_payment_link` just runs. Emailing the link to someone goes
//! through `send_email`, which always asks first.

use serde::Serialize;
use serde_json::Value;
use std::time::Duration;

/// Vault entry name for the Stripe secret key.
pub const VAULT_NAME: &str = "stripe.secret_key";
const API: &str = "https://api.stripe.com";

/// What the UI may see about the Stripe key.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StripeStatus {
    pub has_key: bool,
    pub masked: String,
    /// A live key takes real payments; a test key (sk_test_…) only test cards.
    pub live: bool,
}

/// A link made for them.
#[derive(Debug, Clone, PartialEq)]
pub struct PaymentLink {
    pub id: String,
    pub url: String,
    pub live: bool,
}

/// Currencies Stripe counts in whole units (no cents).
const ZERO_DECIMAL: &[&str] = &[
    "bif", "clp", "djf", "gnf", "jpy", "kmf", "krw", "mga", "pyg", "rwf", "ugx", "vnd", "vuv",
    "xaf", "xof", "xpf",
];

/// `sk_test_51Abc…xyz9` → `sk_test_…xyz9`.
pub fn mask(key: &str) -> String {
    let prefix = ["sk_live_", "sk_test_", "rk_live_", "rk_test_"]
        .into_iter()
        .find(|p| key.starts_with(p))
        .unwrap_or("");
    let tail: String = key
        .chars()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("{prefix}…{tail}")
}

fn check_key(key: &str) -> Result<String, String> {
    let key = key.trim();
    if key.starts_with("pk_") {
        return Err("That's a publishable key (pk_…). Paste the secret key (sk_…) or a restricted key (rk_…) from Stripe → Developers → API keys.".into());
    }
    let ok_prefix = ["sk_live_", "sk_test_", "rk_live_", "rk_test_"]
        .iter()
        .any(|p| key.starts_with(p));
    if !ok_prefix
        || key.len() < 20
        || key.len() > 300
        || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err("That doesn't look like a Stripe secret key (it starts with sk_live_, sk_test_ or rk_…).".into());
    }
    Ok(key.to_string())
}

/// Smallest currency unit: $49.99 → 4999, ¥5000 → 5000.
pub fn minor_units(amount: f64, currency: &str) -> Result<i64, String> {
    if !amount.is_finite() || amount <= 0.0 {
        return Err("The amount must be more than zero.".into());
    }
    if amount > 999_999.99 {
        return Err("That amount is more than a payment link can take (999,999.99).".into());
    }
    let n = if ZERO_DECIMAL.contains(&currency) {
        amount.round()
    } else {
        (amount * 100.0).round()
    };
    if n < 1.0 {
        return Err("The amount must be more than zero.".into());
    }
    Ok(n as i64)
}

fn currency_of(c: Option<&str>) -> Result<String, String> {
    let c = c
        .map(str::trim)
        .filter(|c| !c.is_empty())
        .unwrap_or("usd")
        .to_ascii_lowercase();
    if c.len() != 3 || !c.chars().all(|ch| ch.is_ascii_lowercase()) {
        return Err(format!(
            "“{c}” isn't a currency code: use three letters, like usd, eur or gbp."
        ));
    }
    Ok(c)
}

fn enc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn form(pairs: &[(&str, String)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", enc(k), enc(v)))
        .collect::<Vec<_>>()
        .join("&")
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(30))
        .user_agent(concat!("KestrelOS/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| e.to_string())
}

/// Stripe's own error message, or a plain one for the status.
fn stripe_error(status: reqwest::StatusCode, body: &str) -> String {
    let msg = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["error"]["message"].as_str().map(str::to_string))
        .unwrap_or_default();
    match status.as_u16() {
        401 => "Stripe didn't accept the key: check it in Settings → Connections → Stripe.".into(),
        403 => format!("This Stripe key isn't allowed to do that. A restricted key needs write access to Prices and Payment Links. {msg}").trim().to_string(),
        _ if !msg.is_empty() => format!("Stripe said: {msg}"),
        s => format!("Stripe answered {s}."),
    }
}

async fn post(base: &str, key: &str, path: &str, body: String) -> Result<Value, String> {
    let resp = client()?
        .post(format!("{base}{path}"))
        .bearer_auth(key)
        .header("content-type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await
        .map_err(|e| format!("Couldn't reach Stripe: {}", e.without_url()))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(stripe_error(status, &text));
    }
    serde_json::from_str(&text).map_err(|_| "Stripe sent back something unexpected.".to_string())
}

/// A request for a link, checked.
#[derive(Debug, Clone, PartialEq)]
pub struct LinkRequest {
    pub unit_amount: i64,
    pub currency: String,
    pub description: String,
    pub customer_name: String,
}

pub fn link_request(
    amount: f64,
    currency: Option<&str>,
    description: &str,
    customer_name: Option<&str>,
) -> Result<LinkRequest, String> {
    let currency = currency_of(currency)?;
    let unit_amount = minor_units(amount, &currency)?;
    let description = description.trim();
    if description.is_empty() {
        return Err("A payment link needs a `description` of what it's for (\"Wedding deposit, June 14\"). The client sees it.".into());
    }
    if description.chars().count() > 250 {
        return Err("The description must be 250 characters or fewer.".into());
    }
    Ok(LinkRequest {
        unit_amount,
        currency,
        description: description.to_string(),
        customer_name: customer_name
            .unwrap_or("")
            .trim()
            .chars()
            .take(200)
            .collect(),
    })
}

/// Make a price (with its product) and a payment link for it: two calls to Stripe.
async fn create_at(base: &str, key: &str, req: &LinkRequest) -> Result<PaymentLink, String> {
    let mut price = vec![
        ("currency", req.currency.clone()),
        ("unit_amount", req.unit_amount.to_string()),
        ("product_data[name]", req.description.clone()),
        ("metadata[made_by]", "kestrel".to_string()),
    ];
    if !req.customer_name.is_empty() {
        price.push(("metadata[customer_name]", req.customer_name.clone()));
    }
    let p = post(base, key, "/v1/prices", form(&price)).await?;
    let price_id = p["id"]
        .as_str()
        .filter(|id| id.starts_with("price_"))
        .ok_or("Stripe didn't return a price.")?
        .to_string();
    let mut link = vec![
        ("line_items[0][price]", price_id),
        ("line_items[0][quantity]", "1".to_string()),
        ("metadata[made_by]", "kestrel".to_string()),
    ];
    if !req.customer_name.is_empty() {
        link.push(("metadata[customer_name]", req.customer_name.clone()));
    }
    let l = post(base, key, "/v1/payment_links", form(&link)).await?;
    let url = l["url"]
        .as_str()
        .filter(|u| u.starts_with("https://"))
        .ok_or("Stripe didn't return a link.")?
        .to_string();
    Ok(PaymentLink {
        id: l["id"].as_str().unwrap_or_default().to_string(),
        url,
        live: l["livemode"].as_bool().unwrap_or(false),
    })
}

pub async fn create_link(key: &str, req: &LinkRequest) -> Result<PaymentLink, String> {
    create_at(API, key, req).await
}

/// The amount as people read it: 4999 usd → "USD 49.99".
pub fn amount_text(req: &LinkRequest) -> String {
    if ZERO_DECIMAL.contains(&req.currency.as_str()) {
        format!("{} {}", req.currency.to_uppercase(), req.unit_amount)
    } else {
        format!(
            "{} {}.{:02}",
            req.currency.to_uppercase(),
            req.unit_amount / 100,
            req.unit_amount % 100
        )
    }
}

pub fn key(vault: &crate::vault::Vault) -> Option<zeroize::Zeroizing<String>> {
    vault.named_secret(VAULT_NAME).ok().flatten()
}

pub fn status(vault: &crate::vault::Vault) -> StripeStatus {
    match key(vault) {
        Some(k) => StripeStatus {
            has_key: true,
            masked: mask(&k),
            live: k.contains("_live_"),
        },
        None => StripeStatus {
            has_key: false,
            masked: String::new(),
            live: false,
        },
    }
}

async fn verify_at(base: &str, key: &str) -> Result<(), String> {
    let resp = client()?
        .get(format!("{base}/v1/prices?limit=1"))
        .bearer_auth(key)
        .send()
        .await
        .map_err(|e| format!("Couldn't reach Stripe: {}", e.without_url()))?;
    let status = resp.status();
    if status.is_success() {
        return Ok(());
    }
    let text = resp.text().await.unwrap_or_default();
    Err(stripe_error(status, &text))
}

/// Save the key after checking Stripe accepts it.
pub async fn connect(vault: &crate::vault::Vault, key: &str) -> Result<StripeStatus, String> {
    let key = check_key(key)?;
    verify_at(API, &key).await?;
    vault
        .set_named_secret(VAULT_NAME, &key)
        .map_err(|e| e.to_string())?;
    Ok(status(vault))
}

pub fn disconnect(vault: &crate::vault::Vault) -> Result<(), String> {
    vault
        .clear_named_secret(VAULT_NAME)
        .map_err(|e| e.to_string())
}

/// Tests point the agent's tool at a mock Stripe; real runs always use api.stripe.com.
#[cfg(test)]
pub(crate) static TEST_BASE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// What the agent's tool calls: the real API, or a test's mock server.
pub(crate) async fn create_link_for_agent(
    key: &str,
    req: &LinkRequest,
) -> Result<PaymentLink, String> {
    #[cfg(test)]
    {
        let base = TEST_BASE.lock().unwrap().clone();
        if let Some(base) = base {
            return create_at(&base, key, req).await;
        }
    }
    create_link(key, req).await
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// A mock Stripe: answers each request in turn with the next (status, body) and hands
    /// back every request it received.
    pub(crate) async fn mock_stripe(
        replies: Vec<(u16, String)>,
    ) -> (String, tokio::task::JoinHandle<Vec<String>>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let h = tokio::spawn(async move {
            let mut got = Vec::new();
            for (status, body) in replies {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut req = Vec::new();
                let mut buf = vec![0u8; 16 * 1024];
                loop {
                    let n = sock.read(&mut buf).await.unwrap();
                    req.extend_from_slice(&buf[..n]);
                    let s = String::from_utf8_lossy(&req);
                    if let Some(h) = s.find("\r\n\r\n") {
                        let len = s[..h]
                            .lines()
                            .find_map(|l| {
                                l.to_ascii_lowercase()
                                    .strip_prefix("content-length: ")
                                    .map(|v| v.trim().parse::<usize>().unwrap())
                            })
                            .unwrap_or(0);
                        if req.len() >= h + 4 + len {
                            break;
                        }
                    }
                    if n == 0 {
                        break;
                    }
                }
                let head = format!(
                    "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                    body.len()
                );
                sock.write_all(head.as_bytes()).await.unwrap();
                sock.write_all(body.as_bytes()).await.unwrap();
                got.push(String::from_utf8_lossy(&req).into_owned());
            }
            got
        });
        (format!("http://{addr}"), h)
    }

    pub(crate) fn ok_replies() -> Vec<(u16, String)> {
        vec![
            (200, r#"{"id":"price_123","object":"price"}"#.into()),
            (
                200,
                r#"{"id":"plink_9","object":"payment_link","livemode":false,"url":"https://buy.stripe.com/test_abc"}"#.into(),
            ),
        ]
    }

    #[test]
    fn amounts_and_keys() {
        assert_eq!(minor_units(49.99, "usd").unwrap(), 4999);
        assert_eq!(minor_units(150.0, "eur").unwrap(), 15000);
        assert_eq!(minor_units(5000.0, "jpy").unwrap(), 5000);
        assert!(minor_units(0.0, "usd").is_err());
        assert!(minor_units(-3.0, "usd").is_err());
        assert!(currency_of(Some("dollars")).is_err());
        assert_eq!(currency_of(None).unwrap(), "usd");
        assert_eq!(currency_of(Some("GBP")).unwrap(), "gbp");
        assert_eq!(mask("sk_test_51AbcdefghijklmnopXYZ9"), "sk_test_…XYZ9");
        assert!(check_key("pk_test_123456789012345678").is_err());
        assert!(check_key("hello").is_err());
        assert!(check_key("sk_test_51Abcdefghijklmnop").is_ok());
        let r = link_request(49.99, None, "Logo design", Some("Jane")).unwrap();
        assert_eq!(amount_text(&r), "USD 49.99");
        assert!(link_request(10.0, None, "  ", None).is_err());
    }

    #[test]
    fn status_shows_only_the_masked_key() {
        let v = crate::vault::Vault::new(Box::new(crate::vault::MemoryStore::default()));
        assert!(!status(&v).has_key);
        v.set_named_secret(VAULT_NAME, "sk_live_51Abcdefghijklmnop7777")
            .unwrap();
        let s = status(&v);
        assert!(s.has_key && s.live);
        assert_eq!(s.masked, "sk_live_…7777");
        assert!(!serde_json::to_string(&s).unwrap().contains("Abcdefgh"));
    }

    #[tokio::test]
    async fn makes_a_price_then_a_link() {
        let (base, server) = mock_stripe(ok_replies()).await;
        let req = link_request(
            250.0,
            Some("usd"),
            "Wedding deposit & travel",
            Some("Ana Ruiz"),
        )
        .unwrap();
        let link = create_at(&base, "sk_test_51Abcdefghijklmnop", &req)
            .await
            .unwrap();
        assert_eq!(link.url, "https://buy.stripe.com/test_abc");
        assert!(!link.live);
        let reqs = server.await.unwrap();
        assert!(reqs[0].starts_with("POST /v1/prices"), "{}", reqs[0]);
        assert!(reqs[0]
            .to_lowercase()
            .contains("authorization: bearer sk_test_51abcdefghijklmnop"));
        assert!(reqs[0].contains("unit_amount=25000"), "{}", reqs[0]);
        assert!(
            reqs[0].contains("product_data%5Bname%5D=Wedding%20deposit%20%26%20travel"),
            "{}",
            reqs[0]
        );
        assert!(reqs[0].contains("metadata%5Bcustomer_name%5D=Ana%20Ruiz"));
        assert!(reqs[1].starts_with("POST /v1/payment_links"), "{}", reqs[1]);
        assert!(
            reqs[1].contains("line_items%5B0%5D%5Bprice%5D=price_123"),
            "{}",
            reqs[1]
        );
    }

    #[tokio::test]
    async fn stripe_errors_are_plain() {
        let (base, _s) = mock_stripe(vec![(
            401,
            r#"{"error":{"message":"Invalid API Key provided: sk_test_****"}}"#.into(),
        )])
        .await;
        let req = link_request(10.0, None, "Lesson", None).unwrap();
        let e = create_at(&base, "sk_test_51Abcdefghijklmnop", &req)
            .await
            .unwrap_err();
        assert!(e.contains("Settings → Connections → Stripe"), "{e}");
        let (base, _s) = mock_stripe(vec![(
            400,
            r#"{"error":{"message":"Amount must be at least $0.50 usd"}}"#.into(),
        )])
        .await;
        let e = create_at(&base, "sk_test_51Abcdefghijklmnop", &req)
            .await
            .unwrap_err();
        assert_eq!(e, "Stripe said: Amount must be at least $0.50 usd");
        let (base, _s) = mock_stripe(vec![(200, "{}".into())]).await;
        assert!(verify_at(&base, "sk_test_51Abcdefghijklmnop").await.is_ok());
    }
}
