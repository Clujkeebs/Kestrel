//! Plans and billing for Kestrel Cloud (open core: this is the paid convenience; the OS
//! itself is free). Stripe does the money: Checkout to subscribe, the billing portal to
//! change or cancel, and signed webhooks to tell us. Nothing here touches card numbers.
//!
//! Limits apply only when the server's operator turns billing on (STRIPE_SECRET_KEY set).
//! A self-hosted Kestrel never limits anyone, and the server's owner is never limited.

use hmac::{Hmac, Mac};
use rusqlite::OptionalExtension;
use serde::Serialize;
use serde_json::{json, Value};
use sha2::Sha256;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Plan {
    Free,
    Pro,
    Max,
}

impl Plan {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "free" => Some(Plan::Free),
            "pro" => Some(Plan::Pro),
            "max" => Some(Plan::Max),
            _ => None,
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            Plan::Free => "free",
            Plan::Pro => "pro",
            Plan::Max => "max",
        }
    }
    /// Routine runs per day (None = unlimited).
    pub fn routine_runs_per_day(self) -> Option<u32> {
        match self {
            Plan::Free => Some(10),
            _ => None,
        }
    }
    /// Storage for uploaded files, in bytes.
    pub fn storage_bytes(self) -> u64 {
        const GB: u64 = 1024 * 1024 * 1024;
        match self {
            Plan::Free => GB,
            Plan::Pro => 50 * GB,
            Plan::Max => 250 * GB,
        }
    }
}

/// What the plan cards show — only limits this server actually enforces.
pub fn catalog() -> Value {
    json!([
        { "id": "free", "name": "Free", "price": 0, "lines": ["Your whole Kestrel in any browser", "10 routine runs a day", "1 GB for files"] },
        { "id": "pro", "name": "Pro", "price": 20, "lines": ["Routines run 24/7 without a daily cap", "50 GB for files", "Pays for Kestrel's development"] },
        { "id": "max", "name": "Max", "price": 60, "lines": ["Everything in Pro", "250 GB for files", "First to get new agents and devices"] },
    ])
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BillingState {
    pub plan: Plan,
    /// Stripe's subscription status ("active", "past_due", "canceled", …) or "" on Free.
    pub status: String,
    /// When the current period ends (ms), if subscribed.
    pub renews_at: Option<i64>,
    pub cancel_at_period_end: bool,
}

struct StripeConfig {
    secret: String,
    webhook_secret: String,
    prices: HashMap<Plan, String>,
}

pub struct Billing {
    db: Mutex<rusqlite::Connection>,
    stripe: Option<StripeConfig>,
    /// account → (day number, routine runs that day)
    runs: Mutex<HashMap<String, (i64, u32)>>,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Form-encode Stripe parameters (`a[b]=c&…`).
fn form(params: &[(&str, &str)]) -> String {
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
    params
        .iter()
        .map(|(k, v)| format!("{}={}", enc(k), enc(v)))
        .collect::<Vec<_>>()
        .join("&")
}

/// Check a `Stripe-Signature` header (`t=…,v1=…`) over `body` with the endpoint secret,
/// rejecting anything older than 5 minutes (replays).
pub fn verify_signature(header: &str, body: &[u8], secret: &str, now_s: i64) -> bool {
    let mut t = None;
    let mut sigs = vec![];
    for part in header.split(',') {
        match part.trim().split_once('=') {
            Some(("t", v)) => t = v.parse::<i64>().ok(),
            Some(("v1", v)) => sigs.push(v.to_string()),
            _ => {}
        }
    }
    let Some(t) = t else { return false };
    if (now_s - t).abs() > 300 {
        return false;
    }
    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(secret.as_bytes()) else {
        return false;
    };
    mac.update(t.to_string().as_bytes());
    mac.update(b".");
    mac.update(body);
    let want: String = mac
        .finalize()
        .into_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    // Constant-time compare per candidate.
    sigs.iter().any(|s| {
        s.len() == want.len()
            && s.bytes()
                .zip(want.bytes())
                .fold(0u8, |acc, (a, b)| acc | (a ^ b))
                == 0
    })
}

impl Billing {
    pub fn open(dir: &Path) -> Result<Self, String> {
        let db = rusqlite::Connection::open(dir.join("billing.db")).map_err(|e| e.to_string())?;
        db.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE IF NOT EXISTS billing (
                account_id TEXT PRIMARY KEY, plan TEXT NOT NULL DEFAULT 'free', status TEXT NOT NULL DEFAULT '',
                customer TEXT, subscription TEXT, period_end INTEGER, cancel_at_end INTEGER NOT NULL DEFAULT 0,
                updated_at INTEGER NOT NULL);
             CREATE INDEX IF NOT EXISTS billing_customer ON billing(customer);
             CREATE TABLE IF NOT EXISTS billing_events (id TEXT PRIMARY KEY, at INTEGER NOT NULL);",
        )
        .map_err(|e| e.to_string())?;
        let env = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
        let stripe = env("STRIPE_SECRET_KEY").map(|secret| StripeConfig {
            secret,
            webhook_secret: env("STRIPE_WEBHOOK_SECRET").unwrap_or_default(),
            prices: [
                (Plan::Pro, env("STRIPE_PRICE_PRO")),
                (Plan::Max, env("STRIPE_PRICE_MAX")),
            ]
            .into_iter()
            .filter_map(|(p, v)| v.map(|v| (p, v)))
            .collect(),
        });
        Ok(Self {
            db: Mutex::new(db),
            stripe,
            runs: Mutex::new(HashMap::new()),
        })
    }

    /// Billing is on: the operator connected Stripe. Off = nobody is limited.
    pub fn enabled(&self) -> bool {
        self.stripe.is_some()
    }

    fn db(&self) -> std::sync::MutexGuard<'_, rusqlite::Connection> {
        self.db.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn state(&self, account: &str) -> BillingState {
        self.db()
            .query_row(
                "SELECT plan, status, period_end, cancel_at_end FROM billing WHERE account_id=?1",
                [account],
                |r| {
                    let plan: String = r.get(0)?;
                    Ok(BillingState {
                        plan: Plan::parse(&plan).unwrap_or(Plan::Free),
                        status: r.get(1)?,
                        renews_at: r.get(2)?,
                        cancel_at_period_end: r.get::<_, i64>(3)? != 0,
                    })
                },
            )
            .optional()
            .ok()
            .flatten()
            .unwrap_or(BillingState {
                plan: Plan::Free,
                status: String::new(),
                renews_at: None,
                cancel_at_period_end: false,
            })
    }

    /// Paying accounts: a paid plan that is active, trialing or in Stripe's grace.
    pub fn paying(&self) -> i64 {
        self.db()
            .query_row(
                "SELECT COUNT(*) FROM billing WHERE plan != 'free' AND status IN ('active','trialing','past_due')",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0)
    }

    /// The plan whose limits apply (paid plans count while active or in Stripe's grace).
    pub fn effective_plan(&self, account: &str, owner: bool) -> Option<Plan> {
        if owner || !self.enabled() {
            return None; // unlimited
        }
        let s = self.state(account);
        Some(match s.status.as_str() {
            "active" | "trialing" | "past_due" => s.plan,
            _ => Plan::Free,
        })
    }

    /// May this account run another routine today? Counts the run if so.
    pub fn take_routine_run(&self, account: &str, owner: bool) -> bool {
        let Some(limit) = self
            .effective_plan(account, owner)
            .and_then(Plan::routine_runs_per_day)
        else {
            return true;
        };
        let day = now_ms() / 86_400_000;
        let mut runs = self.runs.lock().unwrap_or_else(|p| p.into_inner());
        let e = runs.entry(account.to_string()).or_insert((day, 0));
        if e.0 != day {
            *e = (day, 0);
        }
        if e.1 >= limit {
            return false;
        }
        e.1 += 1;
        true
    }

    pub fn routine_runs_left(&self, account: &str, owner: bool) -> Option<u32> {
        let limit = self
            .effective_plan(account, owner)?
            .routine_runs_per_day()?;
        let day = now_ms() / 86_400_000;
        let runs = self.runs.lock().unwrap_or_else(|p| p.into_inner());
        let used = runs
            .get(account)
            .filter(|e| e.0 == day)
            .map(|e| e.1)
            .unwrap_or(0);
        Some(limit.saturating_sub(used))
    }

    /// Storage cap for uploads (None = unlimited).
    pub fn storage_limit(&self, account: &str, owner: bool) -> Option<u64> {
        self.effective_plan(account, owner).map(Plan::storage_bytes)
    }

    fn upsert(
        &self,
        account: &str,
        f: impl FnOnce(&rusqlite::Connection) -> rusqlite::Result<usize>,
    ) -> Result<(), String> {
        let db = self.db();
        db.execute(
            "INSERT OR IGNORE INTO billing (account_id, updated_at) VALUES (?1, ?2)",
            rusqlite::params![account, now_ms()],
        )
        .map_err(|e| e.to_string())?;
        f(&db).map(|_| ()).map_err(|e| e.to_string())
    }

    fn client() -> reqwest::Client {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .unwrap_or_default()
    }

    async fn stripe_post(&self, path: &str, params: &[(&str, &str)]) -> Result<Value, String> {
        let cfg = self
            .stripe
            .as_ref()
            .ok_or("Paid plans aren't open on this server yet.")?;
        let r = Self::client()
            .post(format!("https://api.stripe.com/v1/{path}"))
            .bearer_auth(&cfg.secret)
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(form(params))
            .send()
            .await
            .map_err(|e| format!("Couldn't reach Stripe: {e}"))?;
        let ok = r.status().is_success();
        let v: Value = r.json().await.map_err(|e| e.to_string())?;
        if !ok {
            return Err(v
                .pointer("/error/message")
                .and_then(Value::as_str)
                .unwrap_or("Stripe refused the request.")
                .to_string());
        }
        Ok(v)
    }

    /// A Stripe Checkout page for `plan`; Stripe sends the person back to `base`.
    pub async fn checkout(
        &self,
        account: &str,
        username: &str,
        plan: Plan,
        base: &str,
    ) -> Result<String, String> {
        let cfg = self
            .stripe
            .as_ref()
            .ok_or("Paid plans aren't open on this server yet.")?;
        let price = cfg
            .prices
            .get(&plan)
            .ok_or("That plan isn't for sale on this server yet.")?
            .clone();
        let customer: Option<String> = self
            .db()
            .query_row(
                "SELECT customer FROM billing WHERE account_id=?1",
                [account],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten()
            .flatten();
        let success = format!("{base}/?billing=done");
        let cancel = format!("{base}/?billing=cancelled");
        let mut params: Vec<(&str, &str)> = vec![
            ("mode", "subscription"),
            ("line_items[0][price]", &price),
            ("line_items[0][quantity]", "1"),
            ("client_reference_id", account),
            ("metadata[plan]", plan.id()),
            ("subscription_data[metadata][account]", account),
            ("subscription_data[metadata][plan]", plan.id()),
            ("success_url", &success),
            ("cancel_url", &cancel),
            ("allow_promotion_codes", "true"),
        ];
        let email = username.contains('@').then_some(username);
        match (&customer, email) {
            (Some(c), _) => params.push(("customer", c)),
            (None, Some(e)) => params.push(("customer_email", e)),
            _ => {}
        }
        let v = self.stripe_post("checkout/sessions", &params).await?;
        v.get("url")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| "Stripe didn't return a checkout page.".into())
    }

    /// Stripe's billing portal: change plan, update card, cancel.
    pub async fn portal(&self, account: &str, base: &str) -> Result<String, String> {
        let customer: String = self
            .db()
            .query_row(
                "SELECT customer FROM billing WHERE account_id=?1",
                [account],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten()
            .flatten()
            .ok_or("There's no subscription on this account yet.")?;
        let ret = format!("{base}/");
        let v = self
            .stripe_post(
                "billing_portal/sessions",
                &[("customer", &customer), ("return_url", &ret)],
            )
            .await?;
        v.get("url")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| "Stripe didn't return a portal page.".into())
    }

    fn plan_for_price(&self, price: &str) -> Option<Plan> {
        self.stripe
            .as_ref()?
            .prices
            .iter()
            .find(|(_, p)| p.as_str() == price)
            .map(|(plan, _)| *plan)
    }

    /// A Stripe webhook. Verified, de-duplicated, then applied. Returns what changed.
    pub fn webhook(&self, signature: &str, body: &[u8]) -> Result<String, String> {
        let cfg = self.stripe.as_ref().ok_or("billing is off")?;
        if cfg.webhook_secret.is_empty()
            || !verify_signature(signature, body, &cfg.webhook_secret, now_ms() / 1000)
        {
            return Err("bad signature".into());
        }
        let ev: Value = serde_json::from_slice(body).map_err(|_| "bad json")?;
        let id = ev.get("id").and_then(Value::as_str).unwrap_or("");
        let fresh = self
            .db()
            .execute(
                "INSERT OR IGNORE INTO billing_events (id, at) VALUES (?1, ?2)",
                rusqlite::params![id, now_ms()],
            )
            .map_err(|e| e.to_string())?;
        if fresh == 0 {
            return Ok("duplicate".into());
        }
        let obj = ev.pointer("/data/object").cloned().unwrap_or(Value::Null);
        let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        match ev.get("type").and_then(Value::as_str).unwrap_or("") {
            "checkout.session.completed" => {
                let account = s(&obj, "client_reference_id");
                if account.is_empty() {
                    return Ok("no account".into());
                }
                let plan = obj
                    .pointer("/metadata/plan")
                    .and_then(Value::as_str)
                    .and_then(Plan::parse)
                    .unwrap_or(Plan::Pro);
                let (customer, sub) = (s(&obj, "customer"), s(&obj, "subscription"));
                self.upsert(&account, |db| {
                    db.execute(
                        "UPDATE billing SET plan=?2, status='active', customer=?3, subscription=?4, updated_at=?5 WHERE account_id=?1",
                        rusqlite::params![account, plan.id(), customer, sub, now_ms()],
                    )
                })?;
                Ok(format!("{account} → {}", plan.id()))
            }
            t @ ("customer.subscription.created"
            | "customer.subscription.updated"
            | "customer.subscription.deleted") => {
                let customer = s(&obj, "customer");
                let account = obj
                    .pointer("/metadata/account")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .or_else(|| {
                        self.db()
                            .query_row(
                                "SELECT account_id FROM billing WHERE customer=?1",
                                [&customer],
                                |r| r.get(0),
                            )
                            .optional()
                            .ok()
                            .flatten()
                    })
                    .ok_or("unknown customer")?;
                let status = if t.ends_with("deleted") {
                    "canceled".to_string()
                } else {
                    s(&obj, "status")
                };
                let price = obj
                    .pointer("/items/data/0/price/id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let plan = self
                    .plan_for_price(price)
                    .or_else(|| {
                        obj.pointer("/metadata/plan")
                            .and_then(Value::as_str)
                            .and_then(Plan::parse)
                    })
                    .unwrap_or(Plan::Pro);
                let plan = if status == "canceled" {
                    Plan::Free
                } else {
                    plan
                };
                let period_end = obj
                    .get("current_period_end")
                    .or_else(|| obj.pointer("/items/data/0/current_period_end"))
                    .and_then(Value::as_i64)
                    .map(|s| s * 1000);
                let cancel_end = obj
                    .get("cancel_at_period_end")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let sub = s(&obj, "id");
                self.upsert(&account, |db| {
                    db.execute(
                        "UPDATE billing SET plan=?2, status=?3, customer=?4, subscription=?5, period_end=?6, cancel_at_end=?7, updated_at=?8 WHERE account_id=?1",
                        rusqlite::params![account, plan.id(), status, customer, sub, period_end, cancel_end as i64, now_ms()],
                    )
                })?;
                Ok(format!("{account} → {} ({status})", plan.id()))
            }
            other => Ok(format!("ignored {other}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sign(secret: &str, t: i64, body: &[u8]) -> String {
        let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).unwrap();
        mac.update(format!("{t}.").as_bytes());
        mac.update(body);
        let hex: String = mac
            .finalize()
            .into_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        format!("t={t},v1={hex}")
    }

    #[test]
    fn stripe_signatures_are_checked_and_replays_refused() {
        let body = br#"{"id":"evt_1"}"#;
        let now = 1_800_000_000;
        let h = sign("whsec_x", now, body);
        assert!(verify_signature(&h, body, "whsec_x", now + 10));
        assert!(!verify_signature(&h, body, "whsec_other", now));
        assert!(!verify_signature(&h, br#"{"id":"evt_2"}"#, "whsec_x", now));
        assert!(
            !verify_signature(&h, body, "whsec_x", now + 3600),
            "too old"
        );
        assert!(!verify_signature("garbage", body, "whsec_x", now));
    }

    #[test]
    fn form_encoding_matches_stripe() {
        assert_eq!(
            form(&[
                ("line_items[0][price]", "price_1"),
                ("success_url", "https://k.x/?a=b")
            ]),
            "line_items%5B0%5D%5Bprice%5D=price_1&success_url=https%3A%2F%2Fk.x%2F%3Fa%3Db"
        );
    }

    #[test]
    fn nobody_is_limited_when_billing_is_off_and_the_owner_never_is() {
        let dir = std::env::temp_dir().join(format!("kbill-{}", now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut b = Billing::open(&dir).unwrap();
        assert!(b.take_routine_run("acct_1", false));
        assert_eq!(b.storage_limit("acct_1", false), None);
        // Turn billing on (as if STRIPE_SECRET_KEY were set).
        b.stripe = Some(StripeConfig {
            secret: "sk_test".into(),
            webhook_secret: "whsec_x".into(),
            prices: [(Plan::Pro, "price_pro".to_string())].into_iter().collect(),
        });
        for _ in 0..10 {
            assert!(b.take_routine_run("acct_1", false));
        }
        assert!(!b.take_routine_run("acct_1", false), "Free: 10 runs a day");
        assert!(
            b.take_routine_run("acct_1", true),
            "the owner is never limited"
        );
        assert_eq!(b.routine_runs_left("acct_1", false), Some(0));

        // Checkout completes → Pro; the subscription is cancelled → back to Free.
        let now = now_ms() / 1000;
        let ev = br#"{"id":"evt_a","type":"checkout.session.completed","data":{"object":{"client_reference_id":"acct_1","customer":"cus_1","subscription":"sub_1","metadata":{"plan":"pro"}}}}"#;
        assert_eq!(
            b.webhook(&sign("whsec_x", now, ev), ev).unwrap(),
            "acct_1 → pro"
        );
        assert_eq!(
            b.webhook(&sign("whsec_x", now, ev), ev).unwrap(),
            "duplicate"
        );
        assert_eq!(b.state("acct_1").plan, Plan::Pro);
        assert!(b.take_routine_run("acct_1", false), "Pro has no daily cap");
        assert_eq!(
            b.storage_limit("acct_1", false),
            Some(50 * 1024 * 1024 * 1024)
        );
        let del = br#"{"id":"evt_b","type":"customer.subscription.deleted","data":{"object":{"id":"sub_1","customer":"cus_1","status":"canceled","items":{"data":[{"price":{"id":"price_pro"}}]}}}}"#;
        assert!(b
            .webhook(&sign("whsec_x", now, del), del)
            .unwrap()
            .contains("free"));
        assert_eq!(b.effective_plan("acct_1", false), Some(Plan::Free));
        assert!(
            b.webhook("t=1,v1=00", ev).is_err(),
            "unsigned events are refused"
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
