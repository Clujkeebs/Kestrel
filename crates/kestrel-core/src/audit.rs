//! Audit log: an append-only, hash-chained record of every agent action —
//! what was asked, what the risk engine decided, and how it ended. Each row's
//! hash covers the previous row's hash, so any edit or deletion in the middle
//! breaks the chain and `verify_audit` says exactly where.

use crate::realms::{now_ms, RealmError, RealmStore};
use rusqlite::params;
use serde::Serialize;
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AuditEntry {
    pub id: i64,
    pub at: i64,
    pub realm_id: String,
    pub tool: String,
    pub summary: String,
    pub risk: String,
    /// allowed | approved | declined | denied | needs_you | error | done
    pub outcome: String,
    pub detail: String,
    pub hash: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AuditCheck {
    pub ok: bool,
    pub entries: i64,
    /// First row whose hash doesn't match, if any.
    pub broken_at: Option<i64>,
}

/// SHA-256 over length-prefixed fields: (prev hash, at, realm, tool, summary, risk, outcome, detail).
fn digest(fields: &[&str]) -> String {
    let mut h = Sha256::new();
    for part in fields {
        h.update((part.len() as u64).to_le_bytes());
        h.update(part.as_bytes());
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

impl RealmStore {
    /// Append one entry. Never fails the caller's action: errors are swallowed by callers.
    #[allow(clippy::too_many_arguments)]
    pub fn audit(
        &self,
        realm_id: &str,
        tool: &str,
        summary: &str,
        risk: &str,
        outcome: &str,
        detail: &str,
    ) -> Result<(), RealmError> {
        let summary: String = summary.chars().take(300).collect();
        let detail: String = detail.chars().take(600).collect();
        let mut db = self.db();
        let tx = db.transaction()?;
        let prev: String = tx
            .query_row(
                "SELECT hash FROM audit_log ORDER BY id DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap_or_default();
        let at = now_ms();
        let hash = digest(&[
            &prev,
            &at.to_string(),
            realm_id,
            tool,
            &summary,
            risk,
            outcome,
            &detail,
        ]);
        tx.execute(
            "INSERT INTO audit_log (at, realm_id, tool, summary, risk, outcome, detail, prev_hash, hash) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![at, realm_id, tool, summary, risk, outcome, detail, prev, hash],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn audit_entries(
        &self,
        realm_id: Option<&str>,
        limit: u32,
    ) -> Result<Vec<AuditEntry>, RealmError> {
        let db = self.db();
        let mut st = db.prepare(
            "SELECT id, at, realm_id, tool, summary, risk, outcome, detail, hash FROM audit_log
             WHERE ?1 IS NULL OR realm_id = ?1 ORDER BY id DESC LIMIT ?2",
        )?;
        let v = st
            .query_map(params![realm_id, limit.min(2000)], |r| {
                Ok(AuditEntry {
                    id: r.get(0)?,
                    at: r.get(1)?,
                    realm_id: r.get(2)?,
                    tool: r.get(3)?,
                    summary: r.get(4)?,
                    risk: r.get(5)?,
                    outcome: r.get(6)?,
                    detail: r.get(7)?,
                    hash: r.get(8)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(v)
    }

    /// Recompute the whole chain.
    pub fn verify_audit(&self) -> Result<AuditCheck, RealmError> {
        let db = self.db();
        let mut st = db.prepare("SELECT id, at, realm_id, tool, summary, risk, outcome, detail, prev_hash, hash FROM audit_log ORDER BY id")?;
        let mut rows = st.query([])?;
        let (mut prev, mut n) = (String::new(), 0i64);
        while let Some(r) = rows.next()? {
            n += 1;
            let id: i64 = r.get(0)?;
            let (stored_prev, stored): (String, String) = (r.get(8)?, r.get(9)?);
            let at: i64 = r.get(1)?;
            let f: Vec<String> = (2..8)
                .map(|i| r.get::<_, String>(i))
                .collect::<Result<_, _>>()?;
            let want = digest(&[
                &prev,
                &at.to_string(),
                &f[0],
                &f[1],
                &f[2],
                &f[3],
                &f[4],
                &f[5],
            ]);
            if stored_prev != prev || stored != want {
                return Ok(AuditCheck {
                    ok: false,
                    entries: n,
                    broken_at: Some(id),
                });
            }
            prev = stored;
        }
        Ok(AuditCheck {
            ok: true,
            entries: n,
            broken_at: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chain_verifies_and_detects_tampering() {
        let s = RealmStore::in_memory().unwrap();
        s.audit(
            "realm_ebay",
            "read_file",
            "Read notes.md",
            "read",
            "allowed",
            "",
        )
        .unwrap();
        s.audit(
            "realm_ebay",
            "move_to_trash",
            "Trash old.csv",
            "modify",
            "approved",
            "",
        )
        .unwrap();
        s.audit(
            "realm_saas",
            "run_command",
            "Run cargo test",
            "high",
            "declined",
            "",
        )
        .unwrap();
        assert_eq!(
            s.verify_audit().unwrap(),
            AuditCheck {
                ok: true,
                entries: 3,
                broken_at: None
            }
        );
        assert_eq!(s.audit_entries(Some("realm_ebay"), 10).unwrap().len(), 2);
        assert_eq!(
            s.audit_entries(None, 10).unwrap()[0].tool,
            "run_command",
            "newest first"
        );

        // Rewrite history: the chain breaks at that row.
        s.db()
            .execute(
                "UPDATE audit_log SET outcome='allowed' WHERE tool='move_to_trash'",
                [],
            )
            .unwrap();
        let check = s.verify_audit().unwrap();
        assert!(!check.ok);
        assert_eq!(check.broken_at, Some(2));
        // Deleting a row in the middle breaks it too.
        let t = RealmStore::in_memory().unwrap();
        for i in 0..3 {
            t.audit(
                "realm_ebay",
                "remember",
                &format!("m{i}"),
                "create",
                "allowed",
                "",
            )
            .unwrap();
        }
        t.db()
            .execute("DELETE FROM audit_log WHERE id=2", [])
            .unwrap();
        assert_eq!(t.verify_audit().unwrap().broken_at, Some(3));
    }
}
