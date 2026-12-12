//! Docs: the Docs app's documents, stored in the realm database so they follow the
//! account (desktop, server, every device) instead of living in one browser.

use crate::realms::{now_ms, RealmError, RealmStore};
use rusqlite::params;
use serde::{Deserialize, Serialize};

/// The largest document body accepted (about a long book chapter).
pub const MAX_DOC_BYTES: usize = 1_000_000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Doc {
    pub id: String,
    pub title: String,
    pub body: String,
    pub updated_at: i64,
}

fn valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// The title is the first non-empty line, without heading marks (max 60 chars).
pub fn title_of(body: &str) -> String {
    let t = body
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(|l| l.trim_start_matches('#').trim())
        .filter(|l| !l.is_empty())
        .unwrap_or("Untitled");
    t.chars().take(60).collect()
}

impl RealmStore {
    /// Every doc, newest first.
    pub fn docs(&self) -> Result<Vec<Doc>, RealmError> {
        let db = self.db();
        let mut st =
            db.prepare("SELECT id, title, body, updated_at FROM docs ORDER BY updated_at DESC")?;
        let rows = st.query_map([], |r| {
            Ok(Doc {
                id: r.get(0)?,
                title: r.get(1)?,
                body: r.get(2)?,
                updated_at: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Create or replace a doc. The title is derived from the body.
    pub fn save_doc(&self, id: &str, body: &str) -> Result<Doc, RealmError> {
        if !valid_id(id) {
            return Err(RealmError::Invalid("Bad document id.".into()));
        }
        if body.len() > MAX_DOC_BYTES {
            return Err(RealmError::Invalid(
                "That document is too large (1 MB max).".into(),
            ));
        }
        let doc = Doc {
            id: id.to_string(),
            title: title_of(body),
            body: body.to_string(),
            updated_at: now_ms(),
        };
        self.db().execute(
            "INSERT INTO docs (id, title, body, updated_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(id) DO UPDATE SET title=excluded.title, body=excluded.body, updated_at=excluded.updated_at",
            params![doc.id, doc.title, doc.body, doc.updated_at],
        )?;
        Ok(doc)
    }

    pub fn delete_doc(&self, id: &str) -> Result<bool, RealmError> {
        Ok(self.db().execute("DELETE FROM docs WHERE id=?1", [id])? > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn docs_round_trip_and_validate() {
        let s = RealmStore::in_memory().unwrap();
        assert!(s.docs().unwrap().is_empty());
        let d = s
            .save_doc("doc_a1", "\n\n## Shopping list\n- cards")
            .unwrap();
        assert_eq!(d.title, "Shopping list");
        s.save_doc("doc_a1", "# Restock plan\nmore").unwrap();
        let all = s.docs().unwrap();
        assert_eq!(all.len(), 1, "same id updates in place");
        assert_eq!(all[0].title, "Restock plan");
        assert!(s.save_doc("../etc", "x").is_err(), "ids are plain");
        assert!(s
            .save_doc("doc_big", &"x".repeat(MAX_DOC_BYTES + 1))
            .is_err());
        assert_eq!(title_of("   "), "Untitled");
        assert!(s.delete_doc("doc_a1").unwrap());
        assert!(!s.delete_doc("doc_a1").unwrap());
    }
}
