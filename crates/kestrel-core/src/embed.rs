//! Semantic memory: embeddings on top of FTS5 recall.
//!
//! Opt-in per install (Settings → Memory → Semantic recall). Embeddings come
//! from a provider you already trust — Ollama locally ($0, nothing leaves the
//! machine), or OpenAI / Google with your key — always through Rust. Vectors
//! live next to the memory rows in the realm DB; recall fuses BM25 and cosine
//! rankings (reciprocal-rank fusion), and quietly falls back to FTS5 alone
//! whenever embeddings are off, slow or failing.

use crate::gateway::{Gateway, GatewayError};
use crate::memory::MemoryItem;
use crate::realms::{RealmError, RealmStore};
use crate::vault::Credential;
use crate::Provider;
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::Duration;

/// Which embedder (if any) the operator chose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmbedConfig {
    pub provider: Provider,
    pub model: String,
}

pub fn default_model(p: Provider) -> Option<&'static str> {
    match p {
        Provider::Ollama => Some("nomic-embed-text"),
        Provider::Openai => Some("text-embedding-3-small"),
        Provider::Google => Some("gemini-embedding-001"),
        Provider::Anthropic | Provider::Xai | Provider::Kilo | Provider::Openrouter => None,
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SemanticStatus {
    /// "off" or a provider id.
    pub provider: String,
    pub model: Option<String>,
    pub indexed: i64,
    pub total: i64,
}

pub fn to_blob(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|f| f.to_le_bytes()).collect()
}

pub fn from_blob(b: &[u8]) -> Vec<f32> {
    b.as_chunks::<4>()
        .0
        .iter()
        .map(|c| f32::from_le_bytes(*c))
        .collect()
}

pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let (mut dot, mut na, mut nb) = (0f32, 0f32, 0f32);
    for (x, y) in a.iter().zip(b) {
        dot += x * y;
        na += x * x;
        nb += y * y;
    }
    if na == 0.0 || nb == 0.0 {
        0.0
    } else {
        dot / (na.sqrt() * nb.sqrt())
    }
}

/// Reciprocal-rank fusion of several ranked id lists (k = 60, the usual constant).
pub fn rrf(lists: &[Vec<i64>], limit: usize) -> Vec<i64> {
    let mut score: HashMap<i64, f64> = HashMap::new();
    for list in lists {
        for (rank, id) in list.iter().enumerate() {
            *score.entry(*id).or_default() += 1.0 / (60.0 + rank as f64 + 1.0);
        }
    }
    let mut v: Vec<(i64, f64)> = score.into_iter().collect();
    v.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    v.into_iter().take(limit).map(|(id, _)| id).collect()
}

impl Gateway {
    /// `embed` with a hard deadline; `None` on timeout or any error (callers fall back to FTS5).
    pub async fn embed_within(
        &self,
        provider: Provider,
        cred: &Credential,
        model: &str,
        texts: &[String],
        limit: Duration,
    ) -> Option<Vec<Vec<f32>>> {
        tokio::time::timeout(limit, self.embed(provider, cred, model, texts))
            .await
            .ok()?
            .ok()
    }

    /// Embed a batch of texts. Order of the result matches `texts`.
    pub async fn embed(
        &self,
        provider: Provider,
        cred: &Credential,
        model: &str,
        texts: &[String],
    ) -> Result<Vec<Vec<f32>>, GatewayError> {
        if !crate::gateway::valid_model(model) {
            return Err(GatewayError::BadRequest(
                "Invalid embedding model id.".into(),
            ));
        }
        let rb = match provider {
            Provider::Ollama => {
                let Credential::Endpoint(ep) = cred else {
                    return Err(GatewayError::MissingKey(provider));
                };
                self.http.post(format!("{ep}/api/embed")).json(&json!({ "model": model, "input": texts }))
            }
            Provider::Openai => self
                .http
                .post(format!("{}/v1/embeddings", self.endpoints.openai))
                .bearer_auth(Self::key(provider, cred)?)
                .json(&json!({ "model": model, "input": texts })),
            Provider::Google => self
                .http
                .post(format!("{}/v1beta/models/{model}:batchEmbedContents", self.endpoints.google))
                .header("x-goog-api-key", Self::key(provider, cred)?)
                .json(&json!({
                    "requests": texts.iter().map(|t| json!({ "model": format!("models/{model}"), "content": { "parts": [{ "text": t }] } })).collect::<Vec<_>>()
                })),
            Provider::Anthropic | Provider::Xai | Provider::Kilo | Provider::Openrouter => {
                return Err(GatewayError::BadRequest(format!("{provider} has no embeddings API — use Ollama, OpenAI or Google.")))
            }
        }
        .timeout(Duration::from_secs(20));
        let resp = self.send(provider, rb, cred).await?;
        let v: Value = resp
            .json()
            .await
            .map_err(|source| GatewayError::Network { provider, source })?;
        let nums = |a: &Value| -> Option<Vec<f32>> {
            a.as_array().map(|x| {
                x.iter()
                    .filter_map(|n| n.as_f64().map(|f| f as f32))
                    .collect()
            })
        };
        let out: Vec<Vec<f32>> = match provider {
            Provider::Ollama => v
                .get("embeddings")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(nums).collect()),
            Provider::Openai => v.get("data").and_then(Value::as_array).map(|a| {
                a.iter()
                    .filter_map(|d| d.get("embedding").and_then(nums))
                    .collect()
            }),
            Provider::Google => v.get("embeddings").and_then(Value::as_array).map(|a| {
                a.iter()
                    .filter_map(|d| d.get("values").and_then(nums))
                    .collect()
            }),
            _ => None,
        }
        .unwrap_or_default();
        if out.len() != texts.len() || out.iter().any(|e| e.is_empty()) {
            return Err(GatewayError::BadRequest(format!(
                "{provider}'s embeddings response didn't match the request."
            )));
        }
        Ok(out)
    }
}

impl RealmStore {
    pub fn embed_config(&self) -> Result<Option<EmbedConfig>, RealmError> {
        let raw: Option<String> = self
            .db()
            .query_row(
                "SELECT value FROM app_settings WHERE key='embed'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        Ok(raw.and_then(|s| {
            let (p, m) = s.split_once(':')?;
            Some(EmbedConfig {
                provider: Provider::parse(p)?,
                model: m.to_string(),
            })
        }))
    }

    pub fn set_embed_config(&self, cfg: Option<&EmbedConfig>) -> Result<(), RealmError> {
        let db = self.db();
        match cfg {
            Some(c) => {
                if default_model(c.provider).is_none() || !crate::gateway::valid_model(&c.model) {
                    return Err(RealmError::Invalid(
                        "That provider can't make embeddings — use Ollama, OpenAI or Google."
                            .into(),
                    ));
                }
                db.execute(
                    "INSERT INTO app_settings (key,value) VALUES ('embed',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
                    [format!("{}:{}", c.provider.id(), c.model)],
                )?;
            }
            None => {
                db.execute("DELETE FROM app_settings WHERE key='embed'", [])?;
            }
        }
        Ok(())
    }

    pub fn semantic_status(&self, realm_id: &str) -> Result<SemanticStatus, RealmError> {
        let cfg = self.embed_config()?;
        let db = self.db();
        let total: i64 = db.query_row(
            "SELECT COUNT(*) FROM realm_memory WHERE realm_id=?1",
            [realm_id],
            |r| r.get(0),
        )?;
        let indexed: i64 = match &cfg {
            Some(c) => db.query_row(
                "SELECT COUNT(*) FROM memory_vectors v JOIN realm_memory m ON m.id=v.memory_id WHERE m.realm_id=?1 AND v.model=?2",
                params![realm_id, c.model],
                |r| r.get(0),
            )?,
            None => 0,
        };
        Ok(SemanticStatus {
            provider: cfg
                .as_ref()
                .map(|c| c.provider.id().to_string())
                .unwrap_or_else(|| "off".into()),
            model: cfg.map(|c| c.model),
            indexed,
            total,
        })
    }

    /// Memories in a realm that have no vector for `model` yet (newest first).
    pub fn unembedded(
        &self,
        realm_id: &str,
        model: &str,
        limit: u32,
    ) -> Result<Vec<(i64, String)>, RealmError> {
        let db = self.db();
        let mut st = db.prepare(
            "SELECT m.id, m.content FROM realm_memory m LEFT JOIN memory_vectors v ON v.memory_id=m.id AND v.model=?2
             WHERE m.realm_id=?1 AND v.memory_id IS NULL ORDER BY m.updated_at DESC LIMIT ?3",
        )?;
        let v = st
            .query_map(params![realm_id, model, limit.min(256)], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(v)
    }

    pub fn store_vectors(&self, model: &str, items: &[(i64, Vec<f32>)]) -> Result<(), RealmError> {
        let mut db = self.db();
        let tx = db.transaction()?;
        for (id, v) in items {
            tx.execute(
                "INSERT INTO memory_vectors (memory_id, model, dim, vec) VALUES (?1,?2,?3,?4)
                 ON CONFLICT(memory_id) DO UPDATE SET model=excluded.model, dim=excluded.dim, vec=excluded.vec",
                params![id, model, v.len() as i64, to_blob(v)],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Hybrid recall: BM25 ∪ cosine, fused by rank. With no query vector this is plain FTS5.
    pub fn hybrid_recall(
        &self,
        realm_id: &str,
        query: &str,
        qvec: Option<(&str, &[f32])>,
        limit: u32,
    ) -> Result<Vec<MemoryItem>, RealmError> {
        let lexical = self.recall(realm_id, query, 30)?;
        let Some((model, q)) = qvec else {
            return Ok(lexical.into_iter().take(limit as usize).collect());
        };
        let mut scored: Vec<(i64, f32)> = {
            let db = self.db();
            let mut st = db.prepare(
                "SELECT v.memory_id, v.vec FROM memory_vectors v JOIN realm_memory m ON m.id=v.memory_id WHERE m.realm_id=?1 AND v.model=?2",
            )?;
            let rows = st.query_map(params![realm_id, model], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, Vec<u8>>(1)?))
            })?;
            rows.filter_map(Result::ok)
                .map(|(id, b)| (id, cosine(q, &from_blob(&b))))
                .filter(|(_, s)| *s > 0.25)
                .collect()
        };
        scored.sort_by(|a, b| b.1.total_cmp(&a.1));
        scored.truncate(30);
        let ids = rrf(
            &[
                lexical.iter().map(|m| m.id).collect(),
                scored.iter().map(|(id, _)| *id).collect(),
            ],
            limit as usize,
        );
        let mut by_id: HashMap<i64, MemoryItem> = lexical.into_iter().map(|m| (m.id, m)).collect();
        for m in self.memories(realm_id)? {
            by_id.entry(m.id).or_insert(m);
        }
        Ok(ids.into_iter().filter_map(|id| by_id.remove(&id)).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vectors_round_trip_and_cosine_behaves() {
        let v = vec![0.5f32, -1.25, 3.0];
        assert_eq!(from_blob(&to_blob(&v)), v);
        assert!((cosine(&[1.0, 0.0], &[1.0, 0.0]) - 1.0).abs() < 1e-6);
        assert!(cosine(&[1.0, 0.0], &[0.0, 1.0]).abs() < 1e-6);
        assert_eq!(
            cosine(&[1.0], &[1.0, 2.0]),
            0.0,
            "dimension mismatch never panics"
        );
        assert_eq!(cosine(&[0.0, 0.0], &[1.0, 1.0]), 0.0);
    }

    #[test]
    fn rrf_rewards_agreement() {
        let fused = rrf(&[vec![1, 2, 3], vec![3, 4, 1]], 4);
        assert_eq!(fused[0], 1, "top of one list and present in both");
        assert_eq!(fused[1], 3);
        assert_eq!(fused.len(), 4);
    }

    #[test]
    fn hybrid_recall_finds_meaning_that_words_miss() {
        let s = RealmStore::in_memory().unwrap();
        let a = s
            .remember(
                "realm_ebay",
                "fact",
                "Never list items below twenty dollars",
                "operator",
            )
            .unwrap();
        let b = s
            .remember(
                "realm_ebay",
                "fact",
                "Ship on Tuesdays and Fridays",
                "operator",
            )
            .unwrap();
        let c = s
            .remember(
                "realm_saas",
                "fact",
                "Minimum price rule for SaaS",
                "operator",
            )
            .unwrap();
        // Pretend embeddings: dimension 0 = "pricing", dimension 1 = "shipping".
        s.store_vectors(
            "m",
            &[
                (a.id, vec![0.9, 0.1]),
                (b.id, vec![0.1, 0.9]),
                (c.id, vec![1.0, 0.0]),
            ],
        )
        .unwrap();
        assert_eq!(s.unembedded("realm_ebay", "m", 10).unwrap(), vec![]);
        assert_eq!(
            s.unembedded("realm_ebay", "other-model", 10).unwrap().len(),
            2
        );
        // "minimum price" shares no words with memory A, but means the same thing.
        let lexical = s
            .hybrid_recall("realm_ebay", "what's my minimum price?", None, 5)
            .unwrap();
        assert!(lexical.is_empty());
        let hybrid = s
            .hybrid_recall(
                "realm_ebay",
                "what's my minimum price?",
                Some(("m", &[1.0, 0.0])),
                5,
            )
            .unwrap();
        assert_eq!(hybrid.first().map(|m| m.id), Some(a.id));
        assert!(hybrid.iter().all(|m| m.id != c.id), "never crosses realms");
        // Forgetting drops the vector too.
        s.forget("realm_ebay", a.id).unwrap();
        assert!(s
            .hybrid_recall("realm_ebay", "minimum price", Some(("m", &[1.0, 0.0])), 5)
            .unwrap()
            .iter()
            .all(|m| m.id != a.id));
    }

    #[test]
    fn embed_config_is_validated() {
        let s = RealmStore::in_memory().unwrap();
        assert_eq!(s.embed_config().unwrap(), None);
        let cfg = EmbedConfig {
            provider: Provider::Ollama,
            model: "nomic-embed-text".into(),
        };
        s.set_embed_config(Some(&cfg)).unwrap();
        assert_eq!(s.embed_config().unwrap(), Some(cfg));
        assert!(s
            .set_embed_config(Some(&EmbedConfig {
                provider: Provider::Anthropic,
                model: "x".into()
            }))
            .is_err());
        assert!(s
            .set_embed_config(Some(&EmbedConfig {
                provider: Provider::Openai,
                model: "../evil".into()
            }))
            .is_err());
        s.set_embed_config(None).unwrap();
        assert_eq!(s.semantic_status("realm_ebay").unwrap().provider, "off");
    }
}
