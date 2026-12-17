//! "Download all my data": one zip with everything Kestrel keeps for you, in open formats.
//!
//! - `kestrel-data.json`: spaces, chats, memory, tasks, routines, apps and their data,
//!   widgets, rules, specialists and the On its own log.
//! - `files/…`: your home folder (hidden folders, `node_modules` and build output skipped,
//!   with size caps so the export stays downloadable; README.txt lists what was skipped).
//!
//! Keys, passwords and cards are not in it: they live in the vault and stay there.

use crate::realms::RealmStore;
use serde_json::{json, Value};
use std::io::Write;
use std::path::Path;

/// Largest single file copied into the export.
const MAX_FILE: u64 = 25 * 1024 * 1024;
/// Total size of copied files.
const MAX_FILES_TOTAL: u64 = 100 * 1024 * 1024;
const SKIP_DIRS: &[&str] = &["node_modules", "target", "dist", "__pycache__"];

/// Everything in the realm database that is yours, as one JSON document.
pub fn data_json(store: &RealmStore) -> Value {
    let realms = store.list().unwrap_or_default();
    let spaces: Vec<Value> = realms
        .iter()
        .map(|r| {
            json!({
                "space": r,
                "chat": store.messages(&r.id, 100_000).unwrap_or_default(),
                "memory": store.memories(&r.id).unwrap_or_default(),
                "routines": store.routines(Some(&r.id)).unwrap_or_default(),
            })
        })
        .collect();
    let apps: Vec<Value> = store
        .apps()
        .unwrap_or_default()
        .into_iter()
        .map(|a| {
            let data = store.app_data(&a.name).unwrap_or_default();
            json!({ "app": a, "data": data })
        })
        .collect();
    json!({
        "exportedAt": crate::realms::now_ms(),
        "format": "kestrel-export/1",
        "spaces": spaces,
        "tasks": store.tasks(i64::MAX / 4).unwrap_or_default(),
        "apps": apps,
        "widgets": store.widgets().unwrap_or_default(),
        "rules": store.rule_cards().unwrap_or_default(),
        "specialists": store.team().unwrap_or_default(),
        "onItsOwn": store.initiative_log(1000).unwrap_or_default(),
    })
}

fn walk(
    root: &Path,
    dir: &Path,
    out: &mut Vec<(String, std::path::PathBuf, u64)>,
    skipped: &mut Vec<String>,
) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = e.file_name().to_string_lossy().to_string();
        let path = e.path();
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            if name.starts_with('.') || SKIP_DIRS.contains(&name.as_str()) {
                skipped.push(format!("{rel}/ (folder skipped)"));
            } else {
                walk(root, &path, out, skipped);
            }
        } else if meta.is_file() {
            out.push((rel, path, meta.len()));
        }
    }
}

/// The whole export as zip bytes.
pub fn zip_all(store: &RealmStore, files_root: Option<&Path>) -> Result<Vec<u8>, String> {
    let mut buf = std::io::Cursor::new(Vec::new());
    let mut z = zip::ZipWriter::new(&mut buf);
    let o = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let e = |e: zip::result::ZipError| e.to_string();
    z.start_file("kestrel-data.json", o).map_err(e)?;
    let data = serde_json::to_vec_pretty(&data_json(store)).map_err(|x| x.to_string())?;
    z.write_all(&data).map_err(|x| x.to_string())?;

    let mut skipped = Vec::new();
    let mut copied = 0usize;
    if let Some(root) = files_root {
        let mut list = Vec::new();
        walk(root, root, &mut list, &mut skipped);
        let mut total = 0u64;
        for (rel, path, len) in list {
            if len > MAX_FILE {
                skipped.push(format!("{rel} (over 25 MB)"));
                continue;
            }
            if total + len > MAX_FILES_TOTAL {
                skipped.push(format!("{rel} (export size limit reached)"));
                continue;
            }
            let Ok(bytes) = std::fs::read(&path) else {
                skipped.push(format!("{rel} (couldn't be read)"));
                continue;
            };
            z.start_file(format!("files/{rel}"), o).map_err(e)?;
            z.write_all(&bytes).map_err(|x| x.to_string())?;
            total += len;
            copied += 1;
        }
    }
    let mut readme = format!(
        "Your Kestrel data\n\nkestrel-data.json: your spaces, chats, memory, tasks, routines, apps with their data, widgets, rules, specialists and what On its own did.\nfiles/: {copied} files from your home folder.\n\nNot included: keys, passwords and cards (they stay in your vault).\n"
    );
    if !skipped.is_empty() {
        readme.push_str("\nSkipped:\n");
        for s in skipped.iter().take(500) {
            readme.push_str(&format!("- {s}\n"));
        }
        if skipped.len() > 500 {
            readme.push_str(&format!("- …and {} more\n", skipped.len() - 500));
        }
    }
    z.start_file("README.txt", o).map_err(e)?;
    z.write_all(readme.as_bytes()).map_err(|x| x.to_string())?;
    z.finish().map_err(e)?;
    Ok(buf.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exports_chats_memory_tasks_and_files_but_no_hidden_folders() {
        let s = RealmStore::in_memory().unwrap();
        let realm = s.list().unwrap()[0].id.clone();
        s.append_user(&realm, "price my planters").unwrap();
        s.remember(&realm, "fact", "Sells planters in Portland.", "operator")
            .unwrap();
        s.add_task(&realm, "Ship the order", "", "", "you").unwrap();
        let dir = std::env::temp_dir().join(format!("kexp-{}", crate::realms::now_ms()));
        std::fs::create_dir_all(dir.join("Context")).unwrap();
        std::fs::create_dir_all(dir.join(".cache")).unwrap();
        std::fs::write(dir.join("Context/About me.md"), "hi").unwrap();
        std::fs::write(dir.join(".cache/x"), "junk").unwrap();
        let bytes = zip_all(&s, Some(&dir)).unwrap();
        let mut a = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        let names: Vec<String> = (0..a.len())
            .map(|i| a.by_index(i).unwrap().name().unwrap().to_string())
            .collect();
        assert!(
            names.contains(&"files/Context/About me.md".to_string()),
            "{names:?}"
        );
        assert!(!names.iter().any(|n| n.contains(".cache")));
        let mut j = String::new();
        std::io::Read::read_to_string(&mut a.by_name("kestrel-data.json").unwrap(), &mut j)
            .unwrap();
        assert!(
            j.contains("price my planters")
                && j.contains("Sells planters")
                && j.contains("Ship the order")
        );
        let mut r = String::new();
        std::io::Read::read_to_string(&mut a.by_name("README.txt").unwrap(), &mut r).unwrap();
        assert!(r.contains(".cache/ (folder skipped)"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
