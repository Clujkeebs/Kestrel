//! Passwords and payment cards, kept in the same encrypted store as provider keys
//! (the OS keychain on a desktop, the account's encrypted vault on a server).
//!
//! The rules, all enforced here in Rust:
//! - The UI and every model only ever see [`WalletEntry`]: site, username, card brand
//!   and last four digits. Never a password, card number or security code.
//! - Values leave this module only to be typed into a page by the browser
//!   ([`crate::ghost`]) — a login only on its own site, a card only after the operator
//!   said yes.
//! - Every stored value joins the agent's secret guard ([`Vault::secret_values`]), so a
//!   page or tool that echoes one back has it redacted before a model sees it.

use crate::vault::{Vault, VaultError};
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, Zeroizing};

const INDEX: &str = "wallet.index";
const MAX_ITEMS: usize = 500;
/// Keychains cap one entry's size (Windows: 2.5 KB), so the index is stored in chunks.
const CHUNK: usize = 1500;

/// What the UI and agents may see about a saved item.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WalletEntry {
    pub id: String,
    /// "login" or "card".
    pub kind: String,
    /// The operator's name for it ("Chase Visa", "eBay").
    pub label: String,
    /// Logins: the site's origin (`https://www.ebay.com`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    /// Cards: "Visa", "Mastercard", …
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brand: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last4: Option<String>,
    /// Cards: "08/29".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exp: Option<String>,
    pub updated_at: i64,
    /// Logins: "weak", "fair" or "strong" ([`crate::passwords::strength`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strength: Option<String>,
    /// Logins: how many other saved logins use the same password (0 = none). Worked out
    /// when listing; never stored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reused: Option<u32>,
    /// Private salted fingerprint of the password, for spotting reuse. Stored in the
    /// encrypted index, cleared before the list leaves this module.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fp: Option<String>,
    /// Logins: a two-step key is saved with it (the key itself never leaves Rust).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub totp: Option<bool>,
}

impl WalletEntry {
    /// One line for approvals and tool results: "Visa ending 4242" / "eBay (sam@…)".
    pub fn describe(&self) -> String {
        match self.kind.as_str() {
            "card" => format!(
                "{} ending {}",
                self.brand.as_deref().unwrap_or("Card"),
                self.last4.as_deref().unwrap_or("????")
            ),
            _ => format!(
                "{} login{}",
                self.label,
                self.username
                    .as_deref()
                    .map(|u| format!(" ({u})"))
                    .unwrap_or_default()
            ),
        }
    }
}

/// What a password import did.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct ImportResult {
    pub added: usize,
    pub updated: usize,
    pub skipped: usize,
}

/// The secret part. Wiped from memory on drop.
#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum WalletSecret {
    #[serde(rename_all = "camelCase")]
    Login {
        username: String,
        password: String,
        /// The site's two-step key, stored as an otpauth link ("" = none).
        #[serde(default, skip_serializing_if = "String::is_empty")]
        totp: String,
    },
    #[serde(rename_all = "camelCase")]
    Card {
        name: String,
        number: String,
        exp_month: u8,
        exp_year: u16,
        cvc: String,
        #[serde(default)]
        zip: String,
    },
}

impl Drop for WalletSecret {
    fn drop(&mut self) {
        match self {
            WalletSecret::Login {
                username,
                password,
                totp,
            } => {
                username.zeroize();
                password.zeroize();
                totp.zeroize();
            }
            WalletSecret::Card {
                name,
                number,
                cvc,
                zip,
                ..
            } => {
                name.zeroize();
                number.zeroize();
                cvc.zeroize();
                zip.zeroize();
            }
        }
    }
}

/// A two-step code as the UI shows it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TotpNow {
    pub code: String,
    pub seconds_left: u64,
}

/// New or changed login, from the UI.
pub struct LoginInput<'a> {
    pub id: Option<&'a str>,
    pub label: &'a str,
    pub site: &'a str,
    pub username: &'a str,
    /// Empty when editing = keep the stored password.
    pub password: &'a str,
    /// The site's two-step key (setup key or otpauth link). None = keep, "" = remove.
    pub totp: Option<&'a str>,
}

/// New or changed card, from the UI.
pub struct CardInput<'a> {
    pub id: Option<&'a str>,
    pub label: &'a str,
    pub name: &'a str,
    /// Empty when editing = keep the stored number / code.
    pub number: &'a str,
    pub exp: &'a str,
    pub cvc: &'a str,
    pub zip: &'a str,
}

fn bad(msg: &str) -> VaultError {
    VaultError::Invalid(msg.to_string())
}

fn item_key(id: &str) -> String {
    format!("wallet.item.{id}")
}

fn now() -> i64 {
    crate::realms::now_ms()
}

fn new_id() -> String {
    format!("w_{}", crate::realms::random_hex(8))
}

/// `ebay.com`, `https://www.ebay.com/login?x` → `https://www.ebay.com` (https unless localhost).
pub fn normalize_site(raw: &str) -> Result<String, VaultError> {
    let t = raw.trim();
    if t.is_empty() {
        return Err(bad("Add the website this login is for."));
    }
    let with_scheme = if t.contains("://") {
        t.to_string()
    } else {
        format!("https://{t}")
    };
    let u = reqwest::Url::parse(&with_scheme)
        .map_err(|_| bad("That website address doesn't look right."))?;
    let host = u
        .host_str()
        .filter(|h| h.contains('.') || *h == "localhost")
        .ok_or_else(|| bad("That website address doesn't look right."))?;
    match u.scheme() {
        "https" => {}
        "http" if host == "localhost" || host == "127.0.0.1" => {}
        _ => return Err(bad("Saved logins only fill on https sites.")),
    }
    Ok(u.origin().ascii_serialization())
}

/// May a login saved for `saved` (an origin) fill on the page at `page_url`?
/// Same scheme, and the same host or a subdomain of it — `accounts.ebay.com` may use an
/// `ebay.com` login; `ebay.com.evil.io` may not.
pub fn site_matches(saved: &str, page_url: &str) -> bool {
    let (Ok(s), Ok(p)) = (reqwest::Url::parse(saved), reqwest::Url::parse(page_url)) else {
        return false;
    };
    if s.scheme() != p.scheme() {
        return false;
    }
    let (Some(sh), Some(ph)) = (s.host_str(), p.host_str()) else {
        return false;
    };
    let sh = sh.strip_prefix("www.").unwrap_or(sh);
    let ph_bare = ph.strip_prefix("www.").unwrap_or(ph);
    ph_bare == sh || ph.ends_with(&format!(".{sh}"))
}

fn luhn(digits: &str) -> bool {
    let mut sum = 0;
    for (i, c) in digits.chars().rev().enumerate() {
        let mut d = c.to_digit(10).unwrap_or(0);
        if i % 2 == 1 {
            d *= 2;
            if d > 9 {
                d -= 9;
            }
        }
        sum += d;
    }
    sum % 10 == 0
}

fn card_brand(n: &str) -> &'static str {
    let p2: u32 = n.get(..2).and_then(|s| s.parse().ok()).unwrap_or(0);
    let p4: u32 = n.get(..4).and_then(|s| s.parse().ok()).unwrap_or(0);
    match () {
        _ if n.starts_with('4') => "Visa",
        _ if (51..=55).contains(&p2) || (2221..=2720).contains(&p4) => "Mastercard",
        _ if p2 == 34 || p2 == 37 => "Amex",
        _ if n.starts_with("6011") || n.starts_with("65") || (644..=649).contains(&(p4 / 10)) => {
            "Discover"
        }
        _ => "Card",
    }
}

/// "8/29", "08/2029", "0829" → (8, 2029).
fn parse_exp(raw: &str) -> Result<(u8, u16), VaultError> {
    let d: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    let (m, y) = match (raw.contains('/'), d.len()) {
        (true, _) => {
            let mut it = raw.split('/');
            let m = it.next().unwrap_or("").trim().parse::<u8>().unwrap_or(0);
            let y = it.next().unwrap_or("").trim().parse::<u16>().unwrap_or(0);
            (m, y)
        }
        (false, 4) => (d[..2].parse().unwrap_or(0), d[2..].parse().unwrap_or(0)),
        (false, 6) => (d[..2].parse().unwrap_or(0), d[2..].parse().unwrap_or(0)),
        _ => (0, 0),
    };
    let y = if y < 100 { 2000 + y } else { y };
    if !(1..=12).contains(&m) || !(2000..=2100).contains(&y) {
        return Err(bad("Use the expiry as MM/YY, like 08/29."));
    }
    Ok((m, y))
}

impl Vault {
    /// Everything saved, as the UI may see it (newest first), with weak and reused
    /// passwords marked.
    pub fn wallet_list(&self) -> Result<Vec<WalletEntry>, VaultError> {
        let mut items = self.wallet_index()?;
        // Logins saved before strength checks: work it out once and keep it.
        let mut changed = false;
        for e in items.iter_mut() {
            if e.kind == "login" && (e.fp.is_none() || e.strength.is_none()) {
                if let Ok(Some(WalletSecret::Login { ref password, .. })) =
                    self.wallet_secret(&e.id)
                {
                    self.wallet_mark(e, password)?;
                    changed = true;
                }
            }
        }
        if changed {
            self.wallet_write_index(&items)?;
        }
        let mut uses: std::collections::HashMap<String, u32> = Default::default();
        for fp in items.iter().filter_map(|e| e.fp.clone()) {
            *uses.entry(fp).or_default() += 1;
        }
        for e in items.iter_mut() {
            if let Some(fp) = e.fp.take() {
                e.reused = Some(uses.get(&fp).copied().unwrap_or(1).saturating_sub(1));
            }
        }
        Ok(items)
    }

    /// The per-vault salt for password fingerprints.
    fn wallet_salt(&self) -> Result<String, VaultError> {
        let store = self.store();
        if let Some(s) = store.get("wallet.salt")? {
            return Ok(s);
        }
        let s = crate::realms::random_hex(16);
        store.set("wallet.salt", &s)?;
        Ok(s)
    }

    fn wallet_mark(&self, e: &mut WalletEntry, password: &str) -> Result<(), VaultError> {
        e.strength = Some(crate::passwords::strength(password).as_str().to_string());
        e.fp = Some(crate::passwords::fingerprint(
            &self.wallet_salt()?,
            password,
        ));
        Ok(())
    }

    /// The current two-step code of a saved login, and the seconds it stays valid. Codes are
    /// short-lived, like an authenticator app's; the key itself never leaves Rust.
    pub fn wallet_code(&self, id: &str) -> Result<TotpNow, VaultError> {
        match self.wallet_secret(id)? {
            Some(WalletSecret::Login { ref totp, .. }) if !totp.is_empty() => {
                let t = crate::totp::Totp::parse(totp).map_err(|m| bad(&m))?;
                let unix = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let (code, seconds_left) = t.now(unix);
                Ok(TotpNow { code, seconds_left })
            }
            Some(_) => Err(bad("This login has no two-step key saved.")),
            None => Err(bad("That item is gone.")),
        }
    }

    /// A saved login's password, for the person who owns it (the caller has checked it's
    /// them: their account password on a server). Never for agents or pages.
    pub fn wallet_reveal(&self, id: &str) -> Result<Zeroizing<String>, VaultError> {
        match self.wallet_secret(id)? {
            Some(WalletSecret::Login { ref password, .. }) => Ok(Zeroizing::new(password.clone())),
            Some(_) => Err(bad(
                "Card numbers aren't shown again; the Browser fills them in.",
            )),
            None => Err(bad("That item is gone.")),
        }
    }

    /// Logins from a Chrome, 1Password or Bitwarden CSV export. A login already saved for
    /// the same site and username gets the exported password. Returns (added, updated,
    /// skipped).
    pub fn wallet_import(&self, csv: &str) -> Result<ImportResult, VaultError> {
        if csv.len() > 5_000_000 {
            return Err(bad("That file is too big for a password export."));
        }
        let rows = crate::passwords::parse_export(csv).map_err(|e| bad(&e))?;
        let (mut added, mut updated, mut skipped) = (0, 0, 0);
        for r in rows {
            if r.password.is_empty() {
                skipped += 1;
                continue;
            }
            let Ok(site) = normalize_site(&r.site) else {
                skipped += 1;
                continue;
            };
            let same = self.wallet_index()?.into_iter().find(|e| {
                e.kind == "login"
                    && e.site.as_deref() == Some(site.as_str())
                    && e.username.as_deref().unwrap_or("") == r.username
            });
            let res = self.wallet_save_login(LoginInput {
                id: same.as_ref().map(|e| e.id.as_str()),
                label: if r.label.is_empty() {
                    same.as_ref().map(|e| e.label.as_str()).unwrap_or("")
                } else {
                    &r.label
                },
                site: &site,
                username: &r.username,
                password: &r.password,
                // A key that doesn't parse is left out rather than losing the login.
                totp: crate::totp::Totp::parse(&r.totp)
                    .is_ok()
                    .then_some(r.totp.as_str()),
            });
            match (res, same.is_some()) {
                (Ok(_), true) => updated += 1,
                (Ok(_), false) => added += 1,
                (Err(VaultError::Invalid(m)), _) if m.contains("full") => {
                    return Err(VaultError::Invalid(format!(
                        "{m} Saved {added} new and updated {updated} before it filled up."
                    )))
                }
                (Err(_), _) => skipped += 1,
            }
        }
        Ok(ImportResult {
            added,
            updated,
            skipped,
        })
    }

    /// The stored index, fingerprints and all (newest first).
    fn wallet_index(&self) -> Result<Vec<WalletEntry>, VaultError> {
        let store = self.store();
        let Some(n) = store.get(INDEX)? else {
            return Ok(vec![]);
        };
        let n: usize = n.parse().unwrap_or(0);
        let mut json = String::new();
        for i in 0..n {
            json.push_str(&store.get(&format!("{INDEX}.{i}"))?.unwrap_or_default());
        }
        let mut items: Vec<WalletEntry> = serde_json::from_str(&json).unwrap_or_default();
        items.sort_by_key(|i| std::cmp::Reverse(i.updated_at));
        Ok(items)
    }

    fn wallet_write_index(&self, items: &[WalletEntry]) -> Result<(), VaultError> {
        let store = self.store();
        let old: usize = store.get(INDEX)?.and_then(|n| n.parse().ok()).unwrap_or(0);
        let json = serde_json::to_string(items).map_err(|e| bad(&e.to_string()))?;
        let chunks: Vec<String> = json
            .chars()
            .collect::<Vec<_>>()
            .chunks(CHUNK)
            .map(|c| c.iter().collect())
            .collect();
        for (i, c) in chunks.iter().enumerate() {
            store.set(&format!("{INDEX}.{i}"), c)?;
        }
        store.set(INDEX, &chunks.len().to_string())?;
        for i in chunks.len()..old {
            let _ = store.delete(&format!("{INDEX}.{i}"));
        }
        Ok(())
    }

    fn wallet_put(
        &self,
        mut entry: WalletEntry,
        secret: &WalletSecret,
    ) -> Result<WalletEntry, VaultError> {
        let mut items = self.wallet_index()?;
        items.retain(|i| i.id != entry.id);
        if items.len() >= MAX_ITEMS {
            return Err(bad("The wallet is full (500 items). Remove some first."));
        }
        let raw = Zeroizing::new(serde_json::to_string(secret).map_err(|e| bad(&e.to_string()))?);
        self.store().set(&item_key(&entry.id), &raw)?;
        if let WalletSecret::Login { password, .. } = secret {
            self.wallet_mark(&mut entry, password)?;
        }
        items.push(entry.clone());
        self.wallet_write_index(&items)?;
        entry.fp = None;
        Ok(entry)
    }

    /// The secret for one item. Crate-only: it's for the browser to type, never to return.
    pub(crate) fn wallet_secret(&self, id: &str) -> Result<Option<WalletSecret>, VaultError> {
        let Some(raw) = self.store().get(&item_key(id))?.map(Zeroizing::new) else {
            return Ok(None);
        };
        Ok(serde_json::from_str(&raw).ok())
    }

    pub fn wallet_save_login(&self, i: LoginInput) -> Result<WalletEntry, VaultError> {
        let site = normalize_site(i.site)?;
        let username = i.username.trim();
        if username.chars().count() > 320 || i.password.chars().count() > 1024 {
            return Err(bad("That username or password is too long."));
        }
        let existing = match i.id {
            Some(id) => Some(
                self.wallet_secret(id)?
                    .ok_or_else(|| bad("That item is gone."))?,
            ),
            None => None,
        };
        let password = match (&existing, i.password.is_empty()) {
            (Some(WalletSecret::Login { password, .. }), true) => password.clone(),
            (_, true) => return Err(bad("Add the password.")),
            (_, false) => i.password.to_string(),
        };
        let totp = match (i.totp.map(str::trim), &existing) {
            (Some(""), _) => String::new(),
            (Some(k), _) => crate::totp::Totp::parse(k).map_err(|m| bad(&m))?.to_uri(),
            (None, Some(WalletSecret::Login { totp, .. })) => totp.clone(),
            (None, _) => String::new(),
        };
        let host = reqwest::Url::parse(&site)
            .ok()
            .and_then(|u| {
                u.host_str()
                    .map(|h| h.trim_start_matches("www.").to_string())
            })
            .unwrap_or_default();
        let label = if i.label.trim().is_empty() {
            host
        } else {
            i.label.trim().chars().take(80).collect()
        };
        let entry = WalletEntry {
            id: i.id.map(str::to_string).unwrap_or_else(new_id),
            kind: "login".into(),
            label,
            site: Some(site),
            username: (!username.is_empty()).then(|| username.to_string()),
            brand: None,
            last4: None,
            exp: None,
            updated_at: now(),
            strength: None,
            reused: None,
            fp: None,
            totp: (!totp.is_empty()).then_some(true),
        };
        let secret = WalletSecret::Login {
            username: username.to_string(),
            password,
            totp,
        };
        self.wallet_put(entry, &secret)
    }

    pub fn wallet_save_card(&self, i: CardInput) -> Result<WalletEntry, VaultError> {
        let existing = match i.id {
            Some(id) => Some(
                self.wallet_secret(id)?
                    .ok_or_else(|| bad("That item is gone."))?,
            ),
            None => None,
        };
        let (old_number, old_cvc) = match &existing {
            Some(WalletSecret::Card { number, cvc, .. }) => {
                (Some(number.clone()), Some(cvc.clone()))
            }
            _ => (None, None),
        };
        let number: String = if i.number.trim().is_empty() {
            old_number.ok_or_else(|| bad("Add the card number."))?
        } else {
            i.number.chars().filter(|c| c.is_ascii_digit()).collect()
        };
        if !(12..=19).contains(&number.len()) || !luhn(&number) {
            return Err(bad(
                "That card number doesn't check out — look at it again.",
            ));
        }
        let cvc: String = if i.cvc.trim().is_empty() {
            old_cvc.ok_or_else(|| bad("Add the security code (CVC)."))?
        } else {
            i.cvc.trim().to_string()
        };
        if !(3..=4).contains(&cvc.len()) || !cvc.chars().all(|c| c.is_ascii_digit()) {
            return Err(bad("The security code is the 3 or 4 digits on the card."));
        }
        let (exp_month, exp_year) = parse_exp(i.exp)?;
        let brand = card_brand(&number).to_string();
        let last4 = number[number.len() - 4..].to_string();
        let label = if i.label.trim().is_empty() {
            format!("{brand} {last4}")
        } else {
            i.label.trim().chars().take(80).collect()
        };
        let entry = WalletEntry {
            id: i.id.map(str::to_string).unwrap_or_else(new_id),
            kind: "card".into(),
            label,
            site: None,
            username: None,
            brand: Some(brand),
            last4: Some(last4),
            exp: Some(format!("{exp_month:02}/{:02}", exp_year % 100)),
            updated_at: now(),
            strength: None,
            reused: None,
            fp: None,
            totp: None,
        };
        let secret = WalletSecret::Card {
            name: i.name.trim().chars().take(120).collect(),
            number,
            exp_month,
            exp_year,
            cvc,
            zip: i.zip.trim().chars().take(12).collect(),
        };
        self.wallet_put(entry, &secret)
    }

    pub fn wallet_delete(&self, id: &str) -> Result<bool, VaultError> {
        let mut items = self.wallet_index()?;
        let before = items.len();
        items.retain(|i| i.id != id);
        if items.len() == before {
            return Ok(false);
        }
        let _ = self.store().delete(&item_key(id));
        self.wallet_write_index(&items)?;
        Ok(true)
    }

    /// Logins that may fill on this page.
    pub fn wallet_logins_for(&self, page_url: &str) -> Result<Vec<WalletEntry>, VaultError> {
        Ok(self
            .wallet_list()?
            .into_iter()
            .filter(|e| {
                e.kind == "login" && e.site.as_deref().is_some_and(|s| site_matches(s, page_url))
            })
            .collect())
    }

    /// Every stored password, card number and code, for the agent's secret guard.
    pub(crate) fn wallet_secret_values(&self) -> Vec<Zeroizing<String>> {
        let Ok(items) = self.wallet_list() else {
            return vec![];
        };
        let mut out = vec![];
        for e in items {
            let Ok(Some(secret)) = self.wallet_secret(&e.id) else {
                continue;
            };
            match &secret {
                WalletSecret::Login { password, totp, .. } => {
                    if password.len() >= 4 {
                        out.push(Zeroizing::new(password.clone()));
                    }
                    if let Ok(t) = crate::totp::Totp::parse(totp) {
                        out.push(Zeroizing::new(crate::totp::base32(&t.key)));
                    }
                }
                WalletSecret::Card { number, cvc, .. } => {
                    out.push(Zeroizing::new(number.clone()));
                    if cvc.len() >= 4 {
                        out.push(Zeroizing::new(cvc.clone()));
                    }
                }
            }
        }
        out
    }
}

/// What the Browser may offer to fill on its open page: logins for that site, and cards
/// (on https pages only).
pub async fn for_page(
    vault: &Vault,
    ghost: &crate::ghost::GhostManager,
    realm_id: &str,
) -> Result<Vec<WalletEntry>, String> {
    let Some(url) = ghost.window_url(realm_id).await else {
        return Ok(vec![]);
    };
    let all = vault.wallet_list().map_err(|e| e.to_string())?;
    Ok(all
        .into_iter()
        .filter(|e| match e.kind.as_str() {
            "login" => e.site.as_deref().is_some_and(|s| site_matches(s, &url)),
            _ => url.starts_with("https://"),
        })
        .collect())
}

/// What the Browser shows for a login the operator just typed: `new` (not saved yet),
/// `changed` (saved with another password) or `same` (already saved — no prompt).
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LoginOfferInfo {
    pub site: String,
    pub username: String,
    pub state: &'static str,
}

fn offer_match(
    vault: &Vault,
    offer: &crate::ghost::LoginOffer,
) -> Result<Option<(String, String, bool)>, String> {
    for e in vault.wallet_list().map_err(|e| e.to_string())? {
        if e.kind != "login"
            || !e
                .site
                .as_deref()
                .is_some_and(|s| site_matches(s, &offer.site))
        {
            continue;
        }
        let secret = vault.wallet_secret(&e.id);
        if let Ok(Some(WalletSecret::Login {
            username, password, ..
        })) = secret.as_ref()
        {
            if username.eq_ignore_ascii_case(&offer.username) {
                let same = *password == *offer.password;
                return Ok(Some((e.id, e.label, same)));
            }
        }
    }
    Ok(None)
}

/// The login waiting for "Save password?" in this realm's Browser, if any. A login that is
/// already saved, unchanged, is forgotten here and never prompts.
pub fn login_offer(
    vault: &Vault,
    ghost: &crate::ghost::GhostManager,
    realm_id: &str,
) -> Result<Option<LoginOfferInfo>, String> {
    let Some(offer) = ghost.login_offer(realm_id) else {
        return Ok(None);
    };
    let state = match offer_match(vault, &offer)? {
        Some((_, _, true)) => {
            ghost.take_login_offer(realm_id);
            return Ok(None);
        }
        Some((_, _, false)) => "changed",
        None => "new",
    };
    Ok(Some(LoginOfferInfo {
        site: offer.site.clone(),
        username: offer.username.clone(),
        state,
    }))
}

/// The operator's answer to "Save password?". Saving updates the saved login for that
/// site and username, or adds one. Returns a sentence for the UI.
pub fn answer_login_offer(
    vault: &Vault,
    ghost: &crate::ghost::GhostManager,
    realm_id: &str,
    save: bool,
) -> Result<String, String> {
    let offer = ghost
        .take_login_offer(realm_id)
        .ok_or("That sign-in is no longer waiting to be saved.")?;
    if !save {
        return Ok("Not saved.".into());
    }
    let (id, label) = match offer_match(vault, &offer)? {
        Some((id, label, _)) => (Some(id), label),
        None => (None, String::new()),
    };
    let host = reqwest::Url::parse(&offer.site)
        .ok()
        .and_then(|u| {
            u.host_str()
                .map(|h| h.trim_start_matches("www.").to_string())
        })
        .unwrap_or_default();
    vault
        .wallet_save_login(LoginInput {
            id: id.as_deref(),
            label: &label,
            site: &offer.site,
            username: &offer.username,
            password: &offer.password,
            totp: None,
        })
        .map_err(|e| e.to_string())?;
    Ok(if id.is_some() {
        format!("Updated the password for {host}.")
    } else {
        format!("Saved the password for {host}.")
    })
}

/// Fill a saved login's current two-step code into the open Browser page (the operator
/// tapped "Fill code"). Returns a sentence for the UI.
pub async fn fill_code(
    vault: &Vault,
    ghost: &crate::ghost::GhostManager,
    realm_id: &str,
    id: &str,
) -> Result<String, String> {
    let entry = vault
        .wallet_list()
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|e| e.id == id)
        .ok_or("That saved item is gone.")?;
    let now = vault.wallet_code(id).map_err(|e| e.to_string())?;
    let code = Zeroizing::new(now.code);
    let host = ghost
        .fill_code(realm_id, entry.site.as_deref().unwrap_or(""), &code)
        .await?;
    Ok(format!("Filled the two-step code on {host}."))
}

/// Fill one saved item into the open Browser page. The operator tapped it (that's the
/// consent); agents go through their own approval first. Returns a sentence for the UI.
pub async fn fill(
    vault: &Vault,
    ghost: &crate::ghost::GhostManager,
    realm_id: &str,
    id: &str,
) -> Result<String, String> {
    let entry = vault
        .wallet_list()
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|e| e.id == id)
        .ok_or("That saved item is gone.")?;
    let secret = vault
        .wallet_secret(id)
        .map_err(|e| e.to_string())?
        .ok_or("That saved item is gone.")?;
    let (host, filled) = match &secret {
        WalletSecret::Login {
            username, password, ..
        } => {
            ghost
                .fill_login(
                    realm_id,
                    entry.site.as_deref().unwrap_or(""),
                    username,
                    password,
                )
                .await?
        }
        WalletSecret::Card { .. } => ghost.fill_card(realm_id, &secret).await?,
    };
    Ok(format!(
        "Filled {} on {host}: {}.",
        entry.describe(),
        filled.join(", ")
    ))
}

// ── Breach check ────────────────────────────────────────────────────────────
// Saved passwords that appear in known data breaches, via Have I Been Pwned's range
// API (k-anonymity): only the first 5 hex characters of each password's SHA-1 leave
// the device, with response padding on, so the service never learns a password or
// which one matched. Runs only when the person asks (Security checkup → Check now).

/// Uppercase hex SHA-1 of a password, the form the range API uses.
pub fn breach_hash(password: &str) -> String {
    use sha1::{Digest, Sha1};
    Sha1::digest(password.as_bytes())
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect()
}

/// How many breaches a range response lists for `suffix` (0 when absent or padding).
pub fn breach_count(body: &str, suffix: &str) -> u64 {
    body.lines()
        .find_map(|l| {
            let (s, c) = l.trim().split_once(':')?;
            s.eq_ignore_ascii_case(suffix)
                .then(|| c.trim().parse().unwrap_or(0))
        })
        .unwrap_or(0)
}

impl Vault {
    /// (login id, SHA-1) for every saved login. Hashes never reach the UI.
    pub fn wallet_breach_hashes(&self) -> Result<Vec<(String, String)>, VaultError> {
        let mut out = Vec::new();
        for e in self.wallet_index()? {
            if e.kind != "login" {
                continue;
            }
            if let Ok(Some(WalletSecret::Login { ref password, .. })) = self.wallet_secret(&e.id) {
                out.push((e.id.clone(), breach_hash(password)));
            }
        }
        Ok(out)
    }
}

/// The ids of saved logins whose password shows up in a known breach.
pub async fn breached(hashes: Vec<(String, String)>) -> Result<Vec<String>, String> {
    let http = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .user_agent("Kestrel")
        .build()
        .map_err(|e| e.to_string())?;
    let mut by_prefix: std::collections::BTreeMap<String, Vec<(String, String)>> =
        Default::default();
    for (id, h) in hashes {
        if h.len() == 40 {
            by_prefix
                .entry(h[..5].to_string())
                .or_default()
                .push((id, h[5..].to_string()));
        }
    }
    let unreachable = |_| "Couldn't reach the breach check. Try again in a minute.".to_string();
    let mut found = Vec::new();
    for (prefix, items) in by_prefix {
        let body = http
            .get(format!("https://api.pwnedpasswords.com/range/{prefix}"))
            .header("Add-Padding", "true")
            .send()
            .await
            .map_err(unreachable)?
            .error_for_status()
            .map_err(unreachable)?
            .text()
            .await
            .map_err(unreachable)?;
        for (id, suffix) in items {
            if breach_count(&body, &suffix) > 0 {
                found.push(id);
            }
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::MemoryStore;

    fn vault() -> Vault {
        Vault::new(Box::new(MemoryStore::default()))
    }

    #[test]
    fn two_step_keys_are_kept_with_logins_and_never_listed() {
        let v = vault();
        let key = "JBSWY3DPEHPK3PXPJBSWY3DP";
        let saved = v
            .wallet_save_login(LoginInput {
                id: None,
                label: "",
                site: "github.com",
                username: "sam",
                password: "Pass-word-2026!",
                totp: Some(&format!(
                    "otpauth://totp/GitHub:sam?secret={key}&issuer=GitHub"
                )),
            })
            .unwrap();
        assert_eq!(saved.totp, Some(true));
        let json = serde_json::to_string(&v.wallet_list().unwrap()).unwrap();
        assert!(
            json.contains("\"totp\":true") && !json.contains(key),
            "{json}"
        );
        let now = v.wallet_code(&saved.id).unwrap();
        assert_eq!(now.code.len(), 6);
        assert!((1..=30).contains(&now.seconds_left));
        assert!(
            v.wallet_secret_values().iter().any(|s| s.as_str() == key),
            "agents' secret guard knows the key"
        );
        // Editing without a key keeps it; "" removes it; a bad key is refused.
        let edit = |totp| {
            v.wallet_save_login(LoginInput {
                id: Some(&saved.id),
                label: "GitHub",
                site: "github.com",
                username: "sam",
                password: "",
                totp,
            })
        };
        assert_eq!(edit(None).unwrap().totp, Some(true));
        assert!(edit(Some("not a key!")).is_err());
        assert_eq!(edit(Some("")).unwrap().totp, None);
        assert!(v.wallet_code(&saved.id).is_err());

        let csv = format!("login_uri,login_username,login_password,login_totp\nhttps://ebay.com,sam,Ebay-pass-99!,{key}\nhttps://x.com,sam,Xpass-123456,garbage\n");
        assert_eq!(v.wallet_import(&csv).unwrap().added, 2);
        let list = v.wallet_list().unwrap();
        let has = |site: &str| {
            list.iter()
                .find(|e| e.site.as_deref() == Some(site))
                .unwrap()
                .totp
        };
        assert_eq!(has("https://ebay.com"), Some(true));
        assert_eq!(
            has("https://x.com"),
            None,
            "a bad key is left out, the login kept"
        );
    }

    #[test]
    fn weak_and_reused_passwords_are_marked_and_exports_import() {
        let v = vault();
        let login = |site: &'static str, user: &'static str, pw: &'static str| LoginInput {
            id: None,
            label: "",
            site,
            username: user,
            password: pw,
            totp: None,
        };
        v.wallet_save_login(login("github.com", "sam", "password123"))
            .unwrap();
        v.wallet_save_login(login("ebay.com", "sam", "password123"))
            .unwrap();
        v.wallet_save_login(login("bank.com", "sam", "T7#kq9!vR2pzW"))
            .unwrap();
        let list = v.wallet_list().unwrap();
        let get = |site: &str| {
            list.iter()
                .find(|e| e.site.as_deref() == Some(site))
                .unwrap()
        };
        assert_eq!(get("https://github.com").strength.as_deref(), Some("weak"));
        assert_eq!(get("https://github.com").reused, Some(1));
        assert_eq!(get("https://bank.com").strength.as_deref(), Some("strong"));
        assert_eq!(get("https://bank.com").reused, Some(0));
        assert!(
            list.iter().all(|e| e.fp.is_none()),
            "fingerprints never leave"
        );
        let json = serde_json::to_string(&list).unwrap();
        assert!(!json.contains("password123") && !json.contains("\"fp\""));

        let id = get("https://github.com").id.clone();
        assert_eq!(&*v.wallet_reveal(&id).unwrap(), "password123");

        let csv = "name,url,username,password\nGitHub,https://github.com/login,sam,N3w-Pass-2026!x\nNetflix,https://netflix.com,me,abc12345xyz\nBad,not a site,x,y\nNo site,,x,y\n";
        assert_eq!(
            v.wallet_import(csv).unwrap(),
            ImportResult {
                added: 1,
                updated: 1,
                skipped: 2
            }
        );
        assert_eq!(&*v.wallet_reveal(&id).unwrap(), "N3w-Pass-2026!x");
        let list = v.wallet_list().unwrap();
        assert_eq!(list.len(), 4);
        assert_eq!(
            list.iter().find(|e| e.id == id).unwrap().reused,
            Some(0),
            "github no longer shares eBay's password"
        );
    }

    #[test]
    fn sites_normalize_and_only_match_their_own_domain() {
        assert_eq!(
            normalize_site("ebay.com/signin?x=1").unwrap(),
            "https://ebay.com"
        );
        assert!(normalize_site("http://ebay.com").is_err());
        assert!(normalize_site("not a site").is_err());
        let s = "https://ebay.com";
        assert!(site_matches(s, "https://www.ebay.com/login"));
        assert!(site_matches(s, "https://signin.ebay.com/x"));
        assert!(!site_matches(s, "https://ebay.com.evil.io/"));
        assert!(!site_matches(s, "https://myebay.com/"));
        assert!(!site_matches(s, "http://ebay.com/"));
    }

    #[test]
    fn logins_are_stored_masked_and_edits_keep_the_password() {
        let v = vault();
        let e = v
            .wallet_save_login(LoginInput {
                id: None,
                label: "",
                site: "www.ebay.com",
                username: "sam@example.com",
                password: "hunter2-but-longer",
                totp: None,
            })
            .unwrap();
        assert_eq!(e.label, "ebay.com");
        let json = serde_json::to_string(&v.wallet_list().unwrap()).unwrap();
        assert!(
            !json.contains("hunter2"),
            "the list never carries a password"
        );
        v.wallet_save_login(LoginInput {
            id: Some(&e.id),
            label: "eBay",
            site: "ebay.com",
            username: "sam2@example.com",
            password: "",
            totp: None,
        })
        .unwrap();
        match &v.wallet_secret(&e.id).unwrap().unwrap() {
            WalletSecret::Login {
                username, password, ..
            } => {
                assert_eq!(username, "sam2@example.com");
                assert_eq!(password, "hunter2-but-longer");
            }
            _ => panic!("wrong kind"),
        }
        assert_eq!(
            v.wallet_logins_for("https://www.ebay.com/x").unwrap().len(),
            1
        );
        assert!(v.wallet_logins_for("https://evil.io/").unwrap().is_empty());
        assert!(v
            .wallet_secret_values()
            .iter()
            .any(|s| s.as_str() == "hunter2-but-longer"));
        assert!(v.wallet_delete(&e.id).unwrap());
        assert!(v.wallet_list().unwrap().is_empty());
        assert!(v.wallet_secret(&e.id).unwrap().is_none());
    }

    #[test]
    fn cards_are_checked_and_only_last_four_shows() {
        let v = vault();
        let bad_luhn = v.wallet_save_card(CardInput {
            id: None,
            label: "",
            name: "Sam Lee",
            number: "4242 4242 4242 4241",
            exp: "08/29",
            cvc: "123",
            zip: "",
        });
        assert!(bad_luhn.is_err());
        let e = v
            .wallet_save_card(CardInput {
                id: None,
                label: "",
                name: "Sam Lee",
                number: "4242 4242 4242 4242",
                exp: "8/29",
                cvc: "123",
                zip: "78701",
            })
            .unwrap();
        assert_eq!(e.brand.as_deref(), Some("Visa"));
        assert_eq!(e.last4.as_deref(), Some("4242"));
        assert_eq!(e.exp.as_deref(), Some("08/29"));
        assert_eq!(e.describe(), "Visa ending 4242");
        let json = serde_json::to_string(&v.wallet_list().unwrap()).unwrap();
        assert!(!json.contains("4242424242424242") && !json.contains("123\""));
        assert!(v
            .wallet_save_card(CardInput {
                id: None,
                label: "",
                name: "",
                number: "5555555555554444",
                exp: "13/29",
                cvc: "123",
                zip: ""
            })
            .is_err());
    }

    #[test]
    fn a_big_wallet_survives_the_chunked_index() {
        let v = vault();
        for i in 0..60 {
            v.wallet_save_login(LoginInput {
                id: None,
                label: &format!("Site number {i} with a long label to fill space"),
                site: &format!("site{i}.example.com"),
                username: "someone@example.com",
                password: "correct horse battery",
                totp: None,
            })
            .unwrap();
        }
        assert_eq!(v.wallet_list().unwrap().len(), 60);
    }

    #[test]
    fn breach_check_sends_only_a_prefix_and_reads_counts() {
        // SHA-1("password") is well known.
        let h = super::breach_hash("password");
        assert_eq!(h, "5BAA61E4C9B93F3F0682250B6CF8331B7EE68FD8");
        let body = "1E4C9B93F3F0682250B6CF8331B7EE68FD8:9659365\r\n0018A45C4D1DEF81644B54AB7F969B88D65:0\r\n";
        assert_eq!(super::breach_count(body, &h[5..]), 9659365);
        assert_eq!(
            super::breach_count(body, "0018A45C4D1DEF81644B54AB7F969B88D65"),
            0
        );
        assert_eq!(super::breach_count(body, "FFFFF"), 0);
    }
}
