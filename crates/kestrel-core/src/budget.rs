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
        let used_tokens: i64 = db.query_row(
            "SELECT COALESCE(SUM(input_tokens + cached_tokens + output_tokens), 0) FROM token_telemetry
             WHERE realm_id=?1 AND timestamp>=?2 AND provider<>'ollama'",
            params![realm_id, start],
            |r| r.get(0),
        )?;
        Ok(BudgetStatus {
            monthly_tokens,
            used_tokens,
            resets_at: next,
        })
    }

    /// Tokens this realm may still spend this month with `provider`; `None` = unlimited.
    /// `Err` with a human explanation when the budget is used up.
    pub fn budget_left(&self, realm_id: &str, provider: Provider) -> Result<Option<u64>, String> {
        if provider == Provider::Ollama {
            return Ok(None);
        }
        let b = self.budget_status(realm_id).map_err(|e| e.to_string())?;
        if b.monthly_tokens == 0 {
            return Ok(None);
        }
        let left = b.monthly_tokens - b.used_tokens;
        if left <= 0 {
            return Err(format!(
                "This realm has used its monthly budget ({} of {} tokens). Raise it in Settings → Realms, wait for the reset, or switch to a free local model.",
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
            s.budget_left("realm_ebay", Provider::Anthropic).unwrap(),
            None,
            "no budget = unlimited"
        );
        s.set_token_budget("realm_ebay", 1_000).unwrap();
        spend(&s, "anthropic", 600);
        spend(&s, "ollama", 50_000);
        assert_eq!(
            s.budget_left("realm_ebay", Provider::Anthropic).unwrap(),
            Some(400),
            "local tokens don't count"
        );
        spend(&s, "openai", 400);
        let err = s.budget_left("realm_ebay", Provider::Openai).unwrap_err();
        assert!(err.contains("1k of 1k"), "{err}");
        assert_eq!(
            s.budget_left("realm_ebay", Provider::Ollama).unwrap(),
            None,
            "free models keep working"
        );
        assert_eq!(
            s.budget_left("realm_saas", Provider::Anthropic).unwrap(),
            None,
            "budgets are per realm"
        );
        assert!(s.set_token_budget("realm_ebay", -1).is_err());
        let st = s.budget_status("realm_ebay").unwrap();
        assert_eq!((st.used_tokens, st.monthly_tokens), (1000, 1000));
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
