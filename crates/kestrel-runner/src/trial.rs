//! The Claude trial: accounts without a Claude key of their own borrow the server's
//! (`KESTREL_TRIAL_ANTHROPIC_KEY`) for a monthly token allowance each
//! (`KESTREL_TRIAL_TOKENS`, default 1,000,000) and the whole server stops lending at
//! `KESTREL_TRIAL_TOTAL_TOKENS` (default 15,000,000) a month. No key set: nothing changes.
//! Opus stays out (router + chat); past either limit the account is on the free model again.

use kestrel_core::realms::RealmStore;
use kestrel_core::vault::Vault;
use std::path::Path;
use std::sync::Mutex;

static LEDGER: Mutex<()> = Mutex::new(());

fn env_num(name: &str, default: i64) -> i64 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.trim().replace('_', "").parse().ok())
        .filter(|n: &i64| *n >= 0)
        .unwrap_or(default)
}

pub fn key() -> Option<String> {
    std::env::var("KESTREL_TRIAL_ANTHROPIC_KEY")
        .ok()
        .map(|k| k.trim().to_string())
        .filter(|k| !k.is_empty())
}

fn month() -> String {
    chrono::Utc::now().format("%Y-%m").to_string()
}

/// Server-wide tokens lent this month, after adding `add`.
fn ledger_add(dir: &Path, add: i64) -> i64 {
    let _g = LEDGER.lock().unwrap_or_else(|e| e.into_inner());
    let path = dir.join(format!("trial-{}.txt", month()));
    let total = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| t.trim().parse::<i64>().ok())
        .unwrap_or(0)
        + add.max(0);
    if add > 0 {
        let _ = std::fs::write(&path, total.to_string());
    }
    total
}

/// Lend or take back the trial key for one account, before it talks to a model.
/// Returns a plain note when the allowance just ran out (to show once).
pub fn refresh(vault: &Vault, store: &RealmStore, ledger_dir: &Path) -> Option<String> {
    let Some(key) = key() else {
        vault.set_trial(None);
        return None;
    };
    // What this account spent on Claude this month, and how much of it the ledger has seen.
    let used = store.provider_tokens_this_month("anthropic");
    let seen_key = format!("trial.counted.{}", month());
    let seen: i64 = store
        .setting(&seen_key)
        .ok()
        .flatten()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let was_trial = vault.is_trial(kestrel_core::Provider::Anthropic);
    let total = if was_trial && used > seen {
        let _ = store.set_setting(&seen_key, &used.to_string());
        ledger_add(ledger_dir, used - seen)
    } else {
        ledger_add(ledger_dir, 0)
    };
    let each = env_num("KESTREL_TRIAL_TOKENS", 1_000_000);
    let all = env_num("KESTREL_TRIAL_TOTAL_TOKENS", 15_000_000);
    let ok = used < each && total < all;
    vault.set_trial(ok.then_some(key));
    let note_key = format!("trial.ended.{}", month());
    (!ok && was_trial && store.setting(&note_key).ok().flatten().is_none()).then(|| {
        let _ = store.set_setting(&note_key, "1");
        "This month's included Claude use is used up, so Kestrel is back on the free model until the 1st. Add your own Claude key in Settings → AI models to keep the stronger model.".to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_key_lends_nothing() {
        std::env::remove_var("KESTREL_TRIAL_ANTHROPIC_KEY");
        let v = Vault::new(Box::<kestrel_core::vault::MemoryStore>::default());
        let s = RealmStore::in_memory().unwrap();
        let dir = std::env::temp_dir();
        assert!(refresh(&v, &s, &dir).is_none());
        assert!(!v.is_trial(kestrel_core::Provider::Anthropic));
    }
}
