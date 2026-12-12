//! Spotlight search: files in your home folder (by name), plus this realm's
//! chats and memory (full-text). Realm walls hold here too — chats and
//! memories from other realms never show up.

use crate::memory::fts_query;
use crate::realms::{RealmError, RealmStore};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::RwLock;
use std::time::{Duration, Instant};

const MAX_FILES: usize = 60_000;
const MAX_DEPTH: usize = 8;
const BUILD_BUDGET: Duration = Duration::from_secs(4);
const STALE_AFTER: Duration = Duration::from_secs(10 * 60);
const SKIP_DIRS: &[&str] = &[
    "node_modules",
    "target",
    "Library",
    "AppData",
    "__pycache__",
    "venv",
    ".venv",
    "site-packages",
    "Caches",
    "cache",
    "dist",
    "build",
];

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FileHit {
    pub path: String,
    pub name: String,
    pub parent: String,
    pub is_dir: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MessageHit {
    pub id: i64,
    pub role: String,
    pub snippet: String,
    pub at: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MemoryHit {
    pub id: i64,
    pub kind: String,
    pub content: String,
}

fn is_weekday(v: &str) -> bool {
    let v = v.trim().to_lowercase();
    [
        "monday",
        "tuesday",
        "wednesday",
        "thursday",
        "friday",
        "saturday",
        "sunday",
    ]
    .iter()
    .any(|d| v == *d || v == d[..3])
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RecordHit {
    pub app: String,
    pub app_title: String,
    pub label: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct SearchResults {
    pub files: Vec<FileHit>,
    pub messages: Vec<MessageHit>,
    pub memories: Vec<MemoryHit>,
    pub records: Vec<RecordHit>,
    /// False while the first file index is still being built.
    pub files_ready: bool,
}

struct Entry {
    path: PathBuf,
    name_lower: String,
    is_dir: bool,
    depth: usize,
}

/// A name index of the home folder, rebuilt in the background when stale.
pub struct FileIndex {
    root: PathBuf,
    entries: RwLock<Vec<Entry>>,
    built: RwLock<Option<Instant>>,
    building: std::sync::atomic::AtomicBool,
}

impl FileIndex {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            entries: RwLock::new(Vec::new()),
            built: RwLock::new(None),
            building: false.into(),
        }
    }

    /// Walk breadth-first with depth, count and time budgets. Hidden and bulky dirs are skipped.
    pub fn rebuild(&self) {
        use std::sync::atomic::Ordering;
        if self.building.swap(true, Ordering::SeqCst) {
            return;
        }
        let start = Instant::now();
        let mut out = Vec::new();
        let mut queue = std::collections::VecDeque::from([(self.root.clone(), 0usize)]);
        while let Some((dir, depth)) = queue.pop_front() {
            if out.len() >= MAX_FILES || start.elapsed() > BUILD_BUDGET {
                break;
            }
            let Ok(rd) = std::fs::read_dir(&dir) else {
                continue;
            };
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if name.starts_with('.') {
                    continue;
                }
                let Ok(ft) = e.file_type() else { continue };
                if ft.is_symlink() {
                    continue;
                }
                let is_dir = ft.is_dir();
                if is_dir && SKIP_DIRS.contains(&name.as_str()) {
                    continue;
                }
                if is_dir && depth + 1 < MAX_DEPTH {
                    queue.push_back((e.path(), depth + 1));
                }
                out.push(Entry {
                    path: e.path(),
                    name_lower: name.to_lowercase(),
                    is_dir,
                    depth: depth + 1,
                });
                if out.len() >= MAX_FILES {
                    break;
                }
            }
        }
        *self.entries.write().unwrap_or_else(|p| p.into_inner()) = out;
        *self.built.write().unwrap_or_else(|p| p.into_inner()) = Some(Instant::now());
        self.building.store(false, Ordering::SeqCst);
    }

    pub fn is_ready(&self) -> bool {
        self.built
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .is_some()
    }

    pub fn is_stale(&self) -> bool {
        self.built
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .is_none_or(|t| t.elapsed() > STALE_AFTER)
    }

    /// Every query word must appear in the name (or, for multi-word queries, the path).
    pub fn search(&self, query: &str, limit: usize) -> Vec<FileHit> {
        let words: Vec<String> = query
            .split_whitespace()
            .map(str::to_lowercase)
            .filter(|w| !w.is_empty())
            .collect();
        if words.is_empty() || words.iter().map(String::len).sum::<usize>() < 2 {
            return vec![];
        }
        // What Kestrel writes (Kestrel/Drafts, notes) is read fresh on every search, so a draft
        // from a minute ago is found by name without waiting for the next full index.
        let own = self.root.join("Kestrel");
        let fresh = walk_small(&own, 4, 3_000);
        let entries = self.entries.read().unwrap_or_else(|p| p.into_inner());
        let mut scored: Vec<(i64, &Entry)> = entries
            .iter()
            .filter(|e| fresh.is_empty() || !e.path.starts_with(&own))
            .chain(fresh.iter())
            .filter_map(|e| {
                let path_lower = e.path.to_string_lossy().to_lowercase();
                if !words.iter().all(|w| {
                    e.name_lower.contains(w.as_str())
                        || (words.len() > 1 && path_lower.contains(w.as_str()))
                }) {
                    return None;
                }
                let w0 = &words[0];
                let mut s = 0i64;
                if e.name_lower == *w0 {
                    s += 300;
                } else if e.name_lower.starts_with(w0.as_str()) {
                    s += 200;
                } else if e.name_lower.contains(w0.as_str()) {
                    s += 100;
                }
                s -= e.depth as i64 * 6 + (e.name_lower.len() as i64 / 4);
                if e.is_dir {
                    s += 10;
                }
                Some((s, e))
            })
            .collect();
        scored.sort_by_key(|x| std::cmp::Reverse(x.0));
        scored
            .into_iter()
            .take(limit)
            .map(|(_, e)| FileHit {
                path: e.path.display().to_string(),
                name: e
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default(),
                parent: e
                    .path
                    .parent()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default(),
                is_dir: e.is_dir,
            })
            .collect()
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
}

/// A quick walk of one small folder (its entries plus the folder itself), skipping hidden names.
fn walk_small(dir: &Path, max_depth: usize, max: usize) -> Vec<Entry> {
    let mut out = Vec::new();
    if !dir.is_dir() {
        return out;
    }
    if let Some(n) = dir.file_name() {
        out.push(Entry {
            path: dir.to_path_buf(),
            name_lower: n.to_string_lossy().to_lowercase(),
            is_dir: true,
            depth: 1,
        });
    }
    let mut queue = std::collections::VecDeque::from([(dir.to_path_buf(), 1usize)]);
    while let Some((d, depth)) = queue.pop_front() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let Ok(ft) = e.file_type() else { continue };
            if name.starts_with('.') || ft.is_symlink() {
                continue;
            }
            if ft.is_dir() && depth + 1 < max_depth {
                queue.push_back((e.path(), depth + 1));
            }
            out.push(Entry {
                path: e.path(),
                name_lower: name.to_lowercase(),
                is_dir: ft.is_dir(),
                depth: depth + 1,
            });
            if out.len() >= max {
                return out;
            }
        }
    }
    out
}

impl RealmStore {
    /// Full-text search of one realm's chat history, newest-relevant first, with snippets.
    pub fn search_messages(
        &self,
        realm_id: &str,
        query: &str,
        limit: u32,
    ) -> Result<Vec<MessageHit>, RealmError> {
        let Some(q) = fts_query(query) else {
            return Ok(vec![]);
        };
        let db = self.db();
        let mut st = db.prepare(
            "SELECT m.id, m.role, snippet(realm_messages_fts, 0, '', '', '…', 14), m.created_at
             FROM realm_messages_fts f JOIN realm_messages m ON m.id = f.rowid
             WHERE realm_messages_fts MATCH ?2 AND m.realm_id = ?1
             ORDER BY bm25(realm_messages_fts) LIMIT ?3",
        )?;
        let v = st
            .query_map(rusqlite::params![realm_id, q, limit.min(20)], |r| {
                Ok(MessageHit {
                    id: r.get(0)?,
                    role: r.get(1)?,
                    snippet: r.get(2)?,
                    at: r.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(v)
    }

    /// Entries inside their built apps whose values hold every query word.
    pub fn search_records(&self, query: &str, limit: usize) -> Vec<RecordHit> {
        /// "dogName" / "deposit_owed" → "Dog name" / "Deposit owed".
        fn words_of(key: &str) -> String {
            let mut out = String::new();
            for (i, c) in key.chars().enumerate() {
                if c == '_' || c == '-' {
                    out.push(' ');
                } else if c.is_uppercase() && i > 0 {
                    out.push(' ');
                    out.extend(c.to_lowercase());
                } else if i == 0 {
                    out.extend(c.to_uppercase());
                } else {
                    out.push(c);
                }
            }
            out
        }
        // "3500" finds "$3,500" and "3,500" finds 3500: commas never decide a match.
        let fold = |s: &str| s.to_lowercase().replace(',', "");
        let words: Vec<String> = query
            .split_whitespace()
            .map(fold)
            .filter(|w| !w.is_empty())
            .collect();
        if words.is_empty() {
            return vec![];
        }
        const LABEL_KEYS: &[&str] = &[
            "name",
            "client",
            "customer",
            "student",
            "patient",
            "member",
            "guest",
            "family",
            "pet",
            "dog",
            "cafe",
            "café",
            "business",
            "company",
            "person",
            "title",
            "item",
            "product",
            "ingredient",
            "store",
            "shop",
            "vendor",
            "supplier",
            "place",
            "spot",
            "location",
            "venue",
            "site",
            "address",
        ];
        let mut out = Vec::new();
        for app in self.apps().unwrap_or_default() {
            // Field names as the app shows them ("Sold for"), else from the key.
            let labels = crate::agent::app_field_keys(&app.source);
            let words_of = |k: &str| {
                labels
                    .iter()
                    .find(|(key, l)| key == k && !l.is_empty())
                    .map(|(_, l)| l.clone())
                    .unwrap_or_else(|| words_of(k))
            };
            for v in self.app_data(&app.name).unwrap_or_default().values() {
                let Ok(serde_json::Value::Array(rows)) = serde_json::from_str(v) else {
                    continue;
                };
                for row in rows {
                    let Some(obj) = row.as_object() else { continue };
                    let fields: Vec<(String, String)> = obj
                        .iter()
                        .filter(|(k, _)| {
                            // "id", "clientId", "created_at", "updatedAt": bookkeeping, not theirs.
                            !k.starts_with('_')
                                && k.as_str() != "id"
                                && !k.ends_with("Id")
                                && !k.ends_with("_id")
                                && !k.ends_with("At")
                                && !k.ends_with("_at")
                        })
                        .filter_map(|(k, v)| match v {
                            serde_json::Value::String(s) if !s.trim().is_empty() => {
                                let t = s.trim();
                                // "2026-09-01" → "Sep 1, 2026", as everywhere else in Kestrel.
                                let t = chrono::NaiveDate::parse_from_str(
                                    t.get(..10).unwrap_or(t),
                                    "%Y-%m-%d",
                                )
                                .map(|d| d.format("%b %-d, %Y").to_string())
                                .unwrap_or_else(|_| t.to_string());
                                Some((k.clone(), t))
                            }
                            // Long numbers are stamps and ids, not something they typed.
                            serde_json::Value::Number(n) if n.to_string().len() < 10 => {
                                Some((k.clone(), money_or_plain(k, n.as_f64().unwrap_or(0.0))))
                            }
                            _ => None,
                        })
                        .collect();
                    // "owed" finds every entry with something owed: a field's name counts when it
                    // holds a value (zeros are nothing).
                    let named = |k: &str, v: &str| !(obj[k].is_number() && (v == "0" || v == "$0"));
                    let hay = fields
                        .iter()
                        .map(|(k, v)| {
                            if named(k, v) {
                                format!("{} {}", fold(&words_of(k)), fold(v))
                            } else {
                                fold(v)
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(" \u{1f} ");
                    if !words.iter().all(|w| hay.contains(w.as_str())) {
                        continue;
                    }
                    let label = LABEL_KEYS
                        .iter()
                        .find_map(|k| {
                            fields
                                .iter()
                                .find(|(fk, _)| {
                                    fk.eq_ignore_ascii_case(k)
                                        || fk.to_lowercase().ends_with(&format!("{k}name"))
                                })
                                .map(|x| x.1.clone())
                        })
                        // Else the first word-like value: a lesson reads "Ethan Brooks", not
                        // "$112.50" or "Dec 3, 2026".
                        .or_else(|| {
                            fields
                                .iter()
                                .find(|(_, v)| {
                                    v.chars().any(char::is_alphabetic)
                                        // "Tuesday" is when, not what.
                                        && !is_weekday(v)
                                        && chrono::NaiveDate::parse_from_str(
                                            v.get(..10).unwrap_or(v),
                                            "%Y-%m-%d",
                                        )
                                        .is_err()
                                        && !looks_like_date(v)
                                        && !matches!(
                                            v.to_lowercase().as_str(),
                                            "yes" | "no" | "true" | "false"
                                        )
                                })
                                .map(|x| x.1.clone())
                        })
                        .or_else(|| fields.first().map(|x| x.1.clone()))
                        .unwrap_or_default();
                    // What matched comes first, named ("Dog: Biscuit"); numbers always carry
                    // their field name ("Owed: 15") and zeros are left out.
                    let matched = |k: &str, v: &str| {
                        let v = format!("{} {}", fold(&words_of(k)), fold(v));
                        words.iter().any(|w| v.contains(w.as_str()))
                    };
                    let mut shown: Vec<&(String, String)> = fields
                        .iter()
                        .filter(|(k, v)| {
                            *v != label
                                && !(obj[k.as_str()].is_number() && (v == "0" || v == "0.0"))
                        })
                        .collect();
                    // Then where it stands (Sent / Paid), so a result says whether it's settled.
                    let standing = |k: &str| {
                        let k = k.to_lowercase();
                        ["status", "stage", "state", "paid"]
                            .iter()
                            .any(|w| k.contains(w))
                    };
                    shown.sort_by_key(|(k, v)| (!matched(k, v), !standing(k)));
                    let detail = shown
                        .iter()
                        .take(3)
                        .map(|(k, v)| {
                            let v: String = v.chars().take(40).collect();
                            // Money reads as money ("Cash: $120.50"), not "120.5".
                            let v = match v.parse::<f64>() {
                                Ok(n) if is_money_key(k) => format!("${n:.2}"),
                                _ => v,
                            };
                            // Every value carries its field name ("Due: Nov 15, 2026").
                            format!("{}: {v}", words_of(k))
                        })
                        .collect::<Vec<_>>()
                        .join(" · ");
                    out.push(RecordHit {
                        app: app.name.clone(),
                        app_title: app.title.clone(),
                        label: label.chars().take(80).collect(),
                        detail,
                    });
                    if out.len() >= limit {
                        return out;
                    }
                }
            }
        }
        out
    }

    pub fn search_all(
        &self,
        realm_id: &str,
        query: &str,
        files: Option<&FileIndex>,
    ) -> Result<SearchResults, RealmError> {
        let q = query.trim();
        if q.chars().count() < 2 {
            return Ok(SearchResults {
                files_ready: files.is_some_and(FileIndex::is_ready),
                ..Default::default()
            });
        }
        Ok(SearchResults {
            files: files.map(|f| f.search(q, 6)).unwrap_or_default(),
            files_ready: files.is_some_and(FileIndex::is_ready),
            messages: self.search_messages(realm_id, q, 4)?,
            records: self.search_records(q, 5),
            memories: self
                .recall(realm_id, q, 3)?
                .into_iter()
                .map(|m| MemoryHit {
                    id: m.id,
                    kind: m.kind,
                    content: m.content,
                })
                .collect(),
        })
    }
}

/// A field that holds money ("owed", "price", "ratePerClean").
pub(crate) fn is_money_key(key: &str) -> bool {
    let k = key.to_lowercase();
    [
        "owed", "owe", "price", "amount", "cost", "total", "rate", "balance", "fee", "paid",
        "deposit", "revenue", "income", "spent", "budget", "profit", "retainer", "charge",
        "salary", "wage", "payment", "cash", "card", "sales", "tips",
    ]
    .iter()
    .any(|w| k.contains(w))
        && !["date", "since", "status", "_at", "on"]
            .iter()
            .any(|w| k.ends_with(w))
}

/// 1234567 → "1,234,567".
fn grouped(n: i64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// 90 in an "owed" field → "$90"; 4 in "sessionsLeft" → "4".
pub(crate) fn money_or_plain(key: &str, n: f64) -> String {
    if is_money_key(key) {
        let cents = (n.abs() * 100.0).round() as i64;
        let sign = if n < 0.0 { "-" } else { "" };
        let whole = grouped(cents / 100);
        if cents % 100 == 0 {
            format!("{sign}${whole}")
        } else {
            format!("{sign}${whole}.{:02}", cents % 100)
        }
    } else if n.fract() == 0.0 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

/// "Dec 1, 2026", "Tue Dec 1", "December 1": a date shown in words, not a name.
fn looks_like_date(v: &str) -> bool {
    let l = v.trim().to_lowercase();
    let months = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    let words: Vec<&str> = l
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    words.len() <= 4
        && words.iter().any(|w| w.chars().all(|c| c.is_ascii_digit()))
        && words
            .iter()
            .filter(|w| w.chars().any(char::is_alphabetic))
            .all(|w| {
                months.iter().any(|m| w.starts_with(m))
                    || ["mon", "tue", "wed", "thu", "fri", "sat", "sun"]
                        .iter()
                        .any(|d| w.starts_with(d))
            })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money_has_thousands_separators() {
        assert_eq!(money_or_plain("deposit", 1000.0), "$1,000");
        assert_eq!(money_or_plain("payment", 1234567.5), "$1,234,567.50");
        assert_eq!(money_or_plain("owed", 90.0), "$90");
        assert_eq!(money_or_plain("sessionsLeft", 4.0), "4");
    }

    #[test]
    fn chats_are_searchable_within_their_realm_only() {
        let s = RealmStore::in_memory().unwrap();
        s.append_user(
            "realm_ebay",
            "What did the vintage Patagonia jacket sell for?",
        )
        .unwrap();
        s.append_user("realm_saas", "Patagonia is also a client project codename")
            .unwrap();
        let hits = s
            .search_messages("realm_ebay", "patagonia jackets", 5)
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert!(
            hits[0].snippet.to_lowercase().contains("patagonia"),
            "{:?}",
            hits[0]
        );
        assert_eq!(
            s.search_messages("realm_personal", "patagonia", 5)
                .unwrap()
                .len(),
            0
        );
        // Deleting history removes it from search too.
        s.clear_messages("realm_ebay").unwrap();
        assert!(s
            .search_messages("realm_ebay", "patagonia", 5)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn records_in_built_apps_are_found() {
        let s = RealmStore::in_memory().unwrap();
        s.save_app(
            "Clients",
            "Clients",
            "",
            "export default function C() { return null; }",
            "",
        )
        .unwrap();
        s.set_app_data(
            "Clients",
            "clients",
            Some(r#"[{"id":"a1","name":"Marcus Bell","sessionsLeft":4,"owed":"$200"},{"id":"a2","name":"Priya Shah"}]"#),
        )
        .unwrap();
        let hits = s.search_records("marcus", 5);
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert_eq!(hits[0].label, "Marcus Bell");
        assert_eq!(hits[0].app_title, "Clients");
        assert!(hits[0].detail.contains("$200"), "{hits:?}");
        assert!(s.search_records("nobody", 5).is_empty());
        s.set_app_data(
            "Clients",
            "balances",
            Some(r#"[{"id":"b1","name":"Lee wedding","balanceOwed":3500}]"#),
        )
        .unwrap();
        assert_eq!(s.search_records("3500", 5).len(), 1);
        // A field's name finds the entries that hold it.
        assert_eq!(s.search_records("balance owed", 5).len(), 1);
        assert_eq!(s.search_records("3,500", 5).len(), 1);
        s.set_app_data("Clients", "balances", None).unwrap();
        s.set_app_data(
            "Clients",
            "orders",
            Some(r#"[{"id":"o1","item":"Croissants","cafe":"Bean There Café","paid":"No","createdAt":1796261204375}]"#),
        )
        .unwrap();
        let o = &s.search_records("bean there", 5)[0];
        assert_eq!(o.label, "Bean There Café");
        assert!(
            o.detail.contains("Croissants") && o.detail.contains("No"),
            "{o:?}"
        );
        assert!(!o.detail.contains("1796"), "{o:?}");
        assert!(hits[0].detail.contains("Sessions left: 4"), "{hits:?}");
        s.set_app_data(
            "Clients",
            "pets",
            Some(r#"[{"id":"p1","name":"Maria Lopez","notes":"Sensitive skin","owed":0,"dogName":"Biscuit"}]"#),
        )
        .unwrap();
        let m = &s.search_records("biscuit", 5)[0];
        assert_eq!(m.label, "Maria Lopez");
        assert!(m.detail.starts_with("Dog name: Biscuit"), "{m:?}");
        assert!(!m.detail.contains(": 0"), "{m:?}");
    }

    #[test]
    fn file_index_finds_by_name_and_skips_noise() {
        let root =
            std::env::temp_dir().join(format!("kestrel-search-{}", crate::realms::random_hex(4)));
        for d in [
            "Documents/Taxes 2026",
            "node_modules/pkg",
            ".secret",
            "Projects/kestrel",
        ] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        std::fs::write(root.join("Documents/Taxes 2026/receipt-amazon.pdf"), "x").unwrap();
        std::fs::write(root.join("Documents/invoice_march.txt"), "x").unwrap();
        std::fs::write(root.join("node_modules/pkg/invoice.js"), "x").unwrap();
        std::fs::write(root.join(".secret/invoice.txt"), "x").unwrap();
        let idx = FileIndex::new(root.clone());
        assert!(!idx.is_ready() && idx.is_stale());
        idx.rebuild();
        assert!(idx.is_ready() && !idx.is_stale());
        let hits = idx.search("invoice", 10);
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert_eq!(hits[0].name, "invoice_march.txt");
        assert_eq!(
            idx.search("taxes receipt", 10)[0].name,
            "receipt-amazon.pdf",
            "multi-word matches the path"
        );
        assert_eq!(idx.search("TAXES", 10)[0].name, "Taxes 2026");
        assert!(idx.search("x", 10).is_empty(), "one letter is too short");
        // A draft written after the index was built is found right away.
        std::fs::create_dir_all(root.join("Kestrel/Drafts")).unwrap();
        std::fs::write(root.join("Kestrel/Drafts/reminder-okafor.md"), "x").unwrap();
        assert_eq!(idx.search("okafor", 10)[0].name, "reminder-okafor.md");
        let _ = std::fs::remove_dir_all(root);
    }
}
