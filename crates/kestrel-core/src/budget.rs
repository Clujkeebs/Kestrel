//! Monthly token budgets per realm — the brake on runaway agents and routines.
//!
//! Enforced in Rust before every paid request and between agent steps. Free
//! local models (Ollama) never count. Budgets are in tokens, not dollars:
//! every provider reports tokens exactly, while list prices change and aren't
//! known for every model, and Kestrel never guesses a number it shows you.

use crate::realms::{RealmError, RealmStore};
use crate::Provider;
use chrono::{Datelike, TimeZone, Utc};
use rusqlite::{params, OptionalExtension};
use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BudgetStatus {
    /// 0 = no budget.
    pub monthly_tokens: i64,
    pub used_tokens: i64,
    /// ms timestamp the counter resets (first of next month, UTC).
    pub resets_at: i64,
}

fn month_bounds(now_ms: i64) -> (i64, i64) {
    let now = Utc
        .timestamp_millis_opt(now_ms)
        .single()
        .unwrap_or_else(Utc::now);
    let start = Utc
        .with_ymd_and_hms(now.year(), now.month(), 1, 0, 0, 0)
        .single()
        .unwrap_or(now);
    let (y, m) = if now.month() == 12 {
        (now.year() + 1, 1)
    } else {
        (now.year(), now.month() + 1)
    };
    let next = Utc
        .with_ymd_and_hms(y, m, 1, 0, 0, 0)
        .single()
        .unwrap_or(now);
    (start.timestamp_millis(), next.timestamp_millis())
}

/// Models that cost nothing: they never count against a budget.
pub fn is_free(provider: &str, model: &str) -> bool {
    provider == "ollama"
        || model.ends_with(":free")
        || (provider == "kilo" && crate::Provider::is_kilo_free(model))
}

pub fn fmt_tokens(n: i64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1e6)
    } else if n >= 1_000 {
        format!("{}k", n / 1000)
    } else {
        n.to_string()
    }
}

impl RealmStore {
    pub fn set_token_budget(&self, realm_id: &str, monthly_tokens: i64) -> Result<(), RealmError> {
        self.get(realm_id)?;
        if !(0..=10_000_000_000).contains(&monthly_tokens) {
            return Err(RealmError::Invalid(
                "A monthly budget is 0 (none) up to 10 billion tokens.".into(),
            ));
        }
        self.db().execute(
            "INSERT INTO realm_budgets (realm_id, monthly_tokens) VALUES (?1,?2)
             ON CONFLICT(realm_id) DO UPDATE SET monthly_tokens=excluded.monthly_tokens",
            params![realm_id, monthly_tokens],
        )?;
        Ok(())
    }

    pub fn budget_status(&self, realm_id: &str) -> Result<BudgetStatus, RealmError> {
        let (start, next) = month_bounds(crate::realms::now_ms());
        let db = self.db();
        let monthly_tokens: i64 = db
            .query_row(
                "SELECT monthly_tokens FROM realm_budgets WHERE realm_id=?1",
                [realm_id],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(0);
        // Free models (local Ollama, Kilo's free tier, any ":free" model) never count.
        let mut st = db.prepare(
            "SELECT provider, model, COALESCE(SUM(input_tokens + cached_tokens + output_tokens), 0) FROM token_telemetry
             WHERE realm_id=?1 AND timestamp>=?2 GROUP BY provider, model",
        )?;
        let used_tokens: i64 = st
            .query_map(params![realm_id, start], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            })?
            .filter_map(Result::ok)
            .filter(|(p, m, _)| !is_free(p, m))
            .map(|(_, _, n)| n)
            .sum();
        Ok(BudgetStatus {
            monthly_tokens,
            used_tokens,
            resets_at: next,
        })
    }

    /// The heads-up before the brake: once per realm per month, when this month's use
    /// crosses 80% of its budget, a line to tell the operator. `None` otherwise.
    pub fn budget_warning_once(&self, realm_id: &str) -> Option<String> {
        let b = self.budget_status(realm_id).ok()?;
        if b.monthly_tokens == 0 || b.used_tokens * 5 < b.monthly_tokens * 4 {
            return None;
        }
        let key = format!("budget.warned.{realm_id}");
        let month = b.resets_at.to_string();
        if self.setting(&key).ok().flatten().as_deref() == Some(month.as_str()) {
            return None;
        }
        self.set_setting(&key, &month).ok()?;
        let name = self
            .get(realm_id)
            .map(|r| r.name)
            .unwrap_or_else(|_| "This space".into());
        let pct = (b.used_tokens * 100 / b.monthly_tokens).min(100);
        let resets = Utc
            .timestamp_millis_opt(b.resets_at)
            .single()
            .map(|d| d.format("%b %-d").to_string())
            .unwrap_or_default();
        Some(format!(
            "{name} has used {pct}% of its monthly budget ({} of {} tokens). Paid models stop at 100% until {resets}; raise it in Settings → Spaces.",
            fmt_tokens(b.used_tokens),
            fmt_tokens(b.monthly_tokens)
        ))
    }

    /// Tokens this whole account spent with `provider` this month (every space).
    pub fn provider_tokens_this_month(&self, provider: &str) -> i64 {
        let (start, _) = month_bounds(crate::realms::now_ms());
        self.db()
            .query_row(
                "SELECT COALESCE(SUM(input_tokens + cached_tokens + output_tokens), 0) FROM token_telemetry WHERE provider=?1 AND timestamp>=?2",
                params![provider, start],
                |r| r.get(0),
            )
            .unwrap_or(0)
    }

    /// Tokens this realm may still spend this month with `provider`; `None` = unlimited.
    /// `Err` with a human explanation when the budget is used up.
    pub fn budget_left(
        &self,
        realm_id: &str,
        provider: Provider,
        model: &str,
    ) -> Result<Option<u64>, String> {
        if provider == Provider::Ollama || is_free(provider.id(), model) {
            return Ok(None);
        }
        let b = self.budget_status(realm_id).map_err(|e| e.to_string())?;
        if b.monthly_tokens == 0 {
            return Ok(None);
        }
        let left = b.monthly_tokens - b.used_tokens;
        if left <= 0 {
            return Err(format!(
                "This space has used its monthly budget ({} of {} tokens). Raise it in Settings → Spaces, wait for the reset, or switch to a free local model.",
                fmt_tokens(b.used_tokens),
                fmt_tokens(b.monthly_tokens)
            ));
        }
        Ok(Some(left as u64))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gateway::Usage;
    use crate::realms::Reply;

    fn spend(s: &RealmStore, provider: &str, n: u64) {
        s.append_reply(
            "realm_ebay",
            Reply {
                content: "x",
                provider,
                model: "m",
                status: "done",
                error: None,
                usage: Some(Usage {
                    input_tokens: n,
                    cached_tokens: 0,
                    output_tokens: 0,
                }),
            },
        )
        .unwrap();
    }

    #[test]
    fn budgets_stop_paid_spend_but_not_local_models() {
        let s = RealmStore::in_memory().unwrap();
        assert_eq!(
            s.budget_left("realm_ebay", Provider::Anthropic, "m")
                .unwrap(),
            None,
            "no budget = unlimited"
        );
        s.set_token_budget("realm_ebay", 1_000).unwrap();
        spend(&s, "anthropic", 600);
        spend(&s, "ollama", 50_000);
        assert_eq!(
            s.budget_left("realm_ebay", Provider::Anthropic, "m")
                .unwrap(),
            Some(400),
            "local tokens don't count"
        );
        spend(&s, "openai", 400);
        let err = s
            .budget_left("realm_ebay", Provider::Openai, "m")
            .unwrap_err();
        assert!(err.contains("1k of 1k"), "{err}");
        assert_eq!(
            s.budget_left("realm_ebay", Provider::Ollama, "m").unwrap(),
            None,
            "free models keep working"
        );
        assert_eq!(
            s.budget_left("realm_saas", Provider::Anthropic, "m")
                .unwrap(),
            None,
            "budgets are per realm"
        );
        assert_eq!(
            s.budget_left("realm_ebay", Provider::Kilo, "kilo-auto/free")
                .unwrap(),
            None,
            "free models keep working past the budget"
        );
        assert!(s.set_token_budget("realm_ebay", -1).is_err());
        let st = s.budget_status("realm_ebay").unwrap();
        assert_eq!((st.used_tokens, st.monthly_tokens), (1000, 1000));
        // The heads-up comes once a month, not on every reply.
        let w = s.budget_warning_once("realm_ebay").unwrap();
        assert!(w.contains("100%") && w.contains("1k of 1k"), "{w}");
        assert_eq!(s.budget_warning_once("realm_ebay"), None);
        assert_eq!(
            s.budget_warning_once("realm_saas"),
            None,
            "no budget, no warning"
        );
        assert!(st.resets_at > crate::realms::now_ms());
    }

    #[test]
    fn month_bounds_roll_over_december() {
        let dec = Utc
            .with_ymd_and_hms(2026, 12, 15, 12, 0, 0)
            .unwrap()
            .timestamp_millis();
        let (start, next) = month_bounds(dec);
        assert_eq!(
            Utc.timestamp_millis_opt(start).unwrap().to_rfc3339(),
            "2026-12-01T00:00:00+00:00"
        );
        assert_eq!(
            Utc.timestamp_millis_opt(next).unwrap().to_rfc3339(),
            "2027-01-01T00:00:00+00:00"
        );
    }
}

/// One model's use this calendar month (all spaces).
#[derive(Debug, Clone, serde::Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModelUsage {
    pub provider: String,
    pub model: String,
    pub calls: i64,
    pub input_tokens: i64,
    pub cached_tokens: i64,
    pub output_tokens: i64,
    /// What it cost at list prices; `None` when the price isn't known (never a guess).
    pub cost_usd: Option<f64>,
    pub free: bool,
}

/// List prices (USD per 1M tokens: input, output) for models whose prices are published.
fn price(provider: &str, model: &str) -> Option<(f64, f64)> {
    let m = model.to_ascii_lowercase();
    let table: &[(&str, f64, f64)] = &[
        ("claude-fable-5", 10.0, 50.0),
        ("claude-opus-5", 5.0, 25.0),
        ("claude-sonnet-5", 2.0, 10.0),
        ("claude-haiku-5", 0.1, 0.5),
    ];
    let m = m.strip_prefix("anthropic/").unwrap_or(&m).to_string();
    if provider == "anthropic" || provider == "openrouter" {
        return table
            .iter()
            .find(|(p, _, _)| m.starts_with(p))
            .map(|(_, i, o)| (*i, *o));
    }
    None
}

impl RealmStore {
    /// This month's use per model, most used first.
    pub fn usage_this_month(&self) -> Result<Vec<ModelUsage>, RealmError> {
        let (start, _) = month_bounds(crate::realms::now_ms());
        let db = self.db();
        let mut st = db.prepare(
            "SELECT provider, model, COUNT(*), SUM(input_tokens), SUM(cached_tokens), SUM(output_tokens)
             FROM token_telemetry WHERE timestamp>=?1 GROUP BY provider, model
             ORDER BY SUM(input_tokens + cached_tokens + output_tokens) DESC LIMIT 20",
        )?;
        let rows = st
            .query_map([start], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, i64>(5)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows
            .into_iter()
            .map(|(provider, model, calls, i, c, o)| {
                let free = is_free(&provider, &model);
                let cost_usd = if free {
                    Some(0.0)
                } else {
                    // Cache reads bill at about a tenth of the input price.
                    price(&provider, &model).map(|(pi, po)| {
                        (i as f64 * pi + c as f64 * pi * 0.1 + o as f64 * po) / 1_000_000.0
                    })
                };
                ModelUsage {
                    provider,
                    model,
                    calls,
                    input_tokens: i,
                    cached_tokens: c,
                    output_tokens: o,
                    cost_usd,
                    free,
                }
            })
            .collect())
    }
}

#[cfg(test)]
mod usage_tests {
    use super::*;

    #[test]
    fn prices_known_models_and_never_guesses() {
        assert_eq!(price("anthropic", "claude-sonnet-5-5"), Some((2.0, 10.0)));
        assert_eq!(
            price("openrouter", "anthropic/claude-haiku-5-5"),
            Some((0.1, 0.5))
        );
        assert_eq!(price("openai", "gpt-6.1"), None);
        let s = RealmStore::in_memory().unwrap();
        assert!(s.usage_this_month().unwrap().is_empty());
    }
}
