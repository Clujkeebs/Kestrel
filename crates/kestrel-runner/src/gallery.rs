//! The server's setup gallery: people publish their Kestrel setup (a scrubbed `.seed`:
//! realms, rules, widgets, apps, Ghost-Tab recipes, team — never chats, memory, keys,
//! passwords or logins) and anyone on the server installs it in one tap. Installing only
//! adds; nothing existing is overwritten (`RealmStore::import_seed`).

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const MAX_PER_ACCOUNT: usize = 20;
const MAX_SEED_BYTES: usize = 2 * 1024 * 1024;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: String,
    pub title: String,
    pub blurb: String,
    /// The name the publisher chose to show (not their username).
    pub author: String,
    /// What's inside, for the card: e.g. {"realms":2,"widgets":3,…}.
    pub counts: serde_json::Value,
    pub installs: u64,
    pub created_at: i64,
    /// Accounts that added it (so the button says "Added" and a second tap can't duplicate).
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub added_by: Vec<String>,
    /// Publisher's account id: used for "remove", never sent to other people.
    #[serde(skip_serializing_if = "String::is_empty", default)]
    pub owner: String,
}

impl Entry {
    /// The public view (no owner id), with `mine` for the viewer.
    pub fn public(&self, viewer: &str) -> serde_json::Value {
        let mut e = self.clone();
        let mine = e.owner == viewer;
        let added = e.added_by.iter().any(|a| a == viewer);
        e.owner = String::new();
        e.added_by = Vec::new();
        let mut v = serde_json::to_value(e).unwrap_or_default();
        v["mine"] = serde_json::Value::Bool(mine);
        v["added"] = serde_json::Value::Bool(added);
        v
    }
}

pub struct Gallery {
    dir: PathBuf,
    lock: Mutex<()>,
}

fn now_ms() -> i64 {
    kestrel_core::realms::now_ms()
}

fn clean(s: &str, max: usize) -> String {
    s.chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .take(max)
        .collect::<String>()
        .trim()
        .to_string()
}

impl Gallery {
    pub fn open(data: &Path) -> Result<Self, String> {
        let dir = data.join("gallery");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        Ok(Self {
            dir,
            lock: Mutex::new(()),
        })
    }

    fn meta(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.json"))
    }
    fn seed_path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.seed"))
    }

    fn valid_id(id: &str) -> bool {
        id.starts_with("g_") && id.len() <= 40 && id[2..].chars().all(|c| c.is_ascii_hexdigit())
    }

    pub fn list(&self) -> Vec<Entry> {
        let mut out: Vec<Entry> = std::fs::read_dir(&self.dir)
            .map(|rd| {
                rd.flatten()
                    .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("json"))
                    .filter_map(|e| serde_json::from_slice(&std::fs::read(e.path()).ok()?).ok())
                    .collect()
            })
            .unwrap_or_default();
        out.sort_by(|a: &Entry, b: &Entry| {
            b.installs
                .cmp(&a.installs)
                .then(b.created_at.cmp(&a.created_at))
        });
        out
    }

    pub fn get(&self, id: &str) -> Option<Entry> {
        if !Self::valid_id(id) {
            return None;
        }
        serde_json::from_slice(&std::fs::read(self.meta(id)).ok()?).ok()
    }

    pub fn seed(&self, id: &str) -> Option<String> {
        if !Self::valid_id(id) {
            return None;
        }
        std::fs::read_to_string(self.seed_path(id)).ok()
    }

    pub fn publish(
        &self,
        owner: &str,
        title: &str,
        blurb: &str,
        author: &str,
        seed_json: &str,
        counts: serde_json::Value,
    ) -> Result<Entry, String> {
        let title = clean(title, 60);
        if title.chars().count() < 3 {
            return Err("Give your setup a name (3–60 characters).".into());
        }
        let author = clean(author, 40);
        if author.is_empty() {
            return Err("Add the name to show as the author.".into());
        }
        if seed_json.len() > MAX_SEED_BYTES {
            return Err("This setup is too big to publish (2 MB max).".into());
        }
        let _g = self.lock.lock().unwrap_or_else(|p| p.into_inner());
        if self.list().iter().filter(|e| e.owner == owner).count() >= MAX_PER_ACCOUNT {
            return Err("You've published 20 setups — remove one first.".into());
        }
        let e = Entry {
            id: format!("g_{}", kestrel_core::realms::random_hex(8)),
            title,
            blurb: clean(blurb, 400),
            author,
            counts,
            installs: 0,
            added_by: Vec::new(),
            created_at: now_ms(),
            owner: owner.to_string(),
        };
        std::fs::write(self.seed_path(&e.id), seed_json).map_err(|x| x.to_string())?;
        std::fs::write(
            self.meta(&e.id),
            serde_json::to_vec(&e).map_err(|x| x.to_string())?,
        )
        .map_err(|x| x.to_string())?;
        Ok(e)
    }

    pub fn remove(&self, owner: &str, id: &str) -> Result<(), String> {
        let _g = self.lock.lock().unwrap_or_else(|p| p.into_inner());
        let e = self.get(id).ok_or("That setup is gone.")?;
        if e.owner != owner {
            return Err("Only the person who published it can remove it.".into());
        }
        let _ = std::fs::remove_file(self.seed_path(id));
        std::fs::remove_file(self.meta(id)).map_err(|x| x.to_string())
    }

    pub fn added(&self, id: &str, account: &str) -> bool {
        self.get(id)
            .is_some_and(|e| e.added_by.iter().any(|a| a == account))
    }

    pub fn count_install(&self, id: &str, account: &str) {
        let _g = self.lock.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(mut e) = self.get(id) {
            if e.added_by.iter().any(|a| a == account) {
                return;
            }
            e.added_by.push(account.to_string());
            e.installs += 1;
            if let Ok(b) = serde_json::to_vec(&e) {
                let _ = std::fs::write(self.meta(id), b);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publish_list_install_remove() {
        let dir =
            std::env::temp_dir().join(format!("kgal-{}", kestrel_core::realms::random_hex(4)));
        let g = Gallery::open(&dir).unwrap();
        assert!(
            g.publish("acct_a", "x", "", "Sam", "{}", serde_json::json!({}))
                .is_err(),
            "name too short"
        );
        let e = g
            .publish(
                "acct_a",
                "Reseller setup",
                "Cards",
                "Sam",
                "{\"v\":1}",
                serde_json::json!({"widgets":2}),
            )
            .unwrap();
        assert_eq!(g.list().len(), 1);
        let pubv = e.public("acct_b");
        assert_eq!(pubv["mine"], false);
        assert!(pubv.get("owner").is_none(), "owner id never shown");
        assert_eq!(g.seed(&e.id).as_deref(), Some("{\"v\":1}"));
        g.count_install(&e.id, "acct_b");
        g.count_install(&e.id, "acct_b");
        assert_eq!(g.get(&e.id).unwrap().installs, 1, "one account counts once");
        assert!(g.added(&e.id, "acct_b"));
        assert_eq!(g.get(&e.id).unwrap().public("acct_b")["added"], true);
        assert!(g
            .get(&e.id)
            .unwrap()
            .public("acct_c")
            .get("addedBy")
            .is_none());
        assert!(
            g.remove("acct_b", &e.id).is_err(),
            "only the publisher removes"
        );
        g.remove("acct_a", &e.id).unwrap();
        assert!(g.list().is_empty());
        assert!(g.seed("../../etc/passwd").is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
