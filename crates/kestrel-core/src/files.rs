//! Files app backend. Everything is confined to a root (the user's home
//! directory by default): paths are canonicalized so `..` and symlinks can't
//! escape it. Deletes go to the system Trash, never straight to oblivion.

use serde::Serialize;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
use thiserror::Error;

const MAX_PREVIEW: u64 = 2 * 1024 * 1024;
const MAX_ENTRIES: usize = 5000;

#[derive(Debug, Error)]
pub enum FileError {
    #[error("That location is outside your home folder.")]
    OutsideRoot,
    #[error("Not found: {0}")]
    NotFound(String),
    #[error("{0}")]
    Invalid(String),
    #[error("Permission denied.")]
    Denied,
    #[error("{0}")]
    Io(String),
}

impl From<std::io::Error> for FileError {
    fn from(e: std::io::Error) -> Self {
        match e.kind() {
            std::io::ErrorKind::NotFound => FileError::NotFound(e.to_string()),
            std::io::ErrorKind::PermissionDenied => FileError::Denied,
            _ => FileError::Io(e.to_string()),
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified_ms: u64,
    pub hidden: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Listing {
    pub path: String,
    pub parent: Option<String>,
    pub entries: Vec<Entry>,
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub path: String,
    pub size: u64,
    /// `None` when the file is binary or too large to preview.
    pub text: Option<String>,
    pub reason: Option<String>,
}

pub struct Files {
    root: PathBuf,
}

fn valid_name(name: &str) -> Result<&str, FileError> {
    let n = name.trim();
    if n.is_empty() || n == "." || n == ".." || n.len() > 255 || n.contains(['/', '\\', '\0']) {
        return Err(FileError::Invalid(
            "Names can't be empty or contain slashes.".into(),
        ));
    }
    Ok(n)
}

impl Files {
    pub fn new(root: PathBuf) -> Result<Self, FileError> {
        Ok(Self {
            root: root.canonicalize()?,
        })
    }

    /// Rooted at the user's home directory.
    pub fn home() -> Result<Self, FileError> {
        Self::new(dirs::home_dir().ok_or_else(|| FileError::Io("No home directory".into()))?)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Canonicalize and confine an existing path to the root.
    fn resolve(&self, p: &str) -> Result<PathBuf, FileError> {
        let raw = if p.is_empty() {
            self.root.clone()
        } else {
            PathBuf::from(p)
        };
        let abs = if raw.is_absolute() {
            raw
        } else {
            self.root.join(raw)
        };
        let canon = abs.canonicalize()?;
        if !canon.starts_with(&self.root) {
            return Err(FileError::OutsideRoot);
        }
        Ok(canon)
    }

    pub fn places(&self) -> Vec<Place> {
        let mut out = vec![Place {
            name: "Home".into(),
            path: self.root.display().to_string(),
        }];
        for (name, dir) in [
            ("Desktop", dirs::desktop_dir()),
            ("Documents", dirs::document_dir()),
            ("Downloads", dirs::download_dir()),
            ("Pictures", dirs::picture_dir()),
        ] {
            if let Some(d) = dir.and_then(|d| d.canonicalize().ok()) {
                if d.starts_with(&self.root) && d != self.root && d.is_dir() {
                    out.push(Place {
                        name: name.into(),
                        path: d.display().to_string(),
                    });
                }
            }
        }
        out
    }

    pub fn list(&self, path: &str) -> Result<Listing, FileError> {
        let dir = self.resolve(path)?;
        if !dir.is_dir() {
            return Err(FileError::Invalid("That's a file, not a folder.".into()));
        }
        let mut entries = Vec::new();
        let mut truncated = false;
        for item in fs::read_dir(&dir)? {
            let Ok(item) = item else { continue };
            if entries.len() >= MAX_ENTRIES {
                truncated = true;
                break;
            }
            let name = item.file_name().to_string_lossy().into_owned();
            // Follow symlinks for type/size, but skip broken ones quietly.
            let Ok(meta) = fs::metadata(item.path()) else {
                continue;
            };
            entries.push(Entry {
                hidden: name.starts_with('.'),
                path: item.path().display().to_string(),
                is_dir: meta.is_dir(),
                size: if meta.is_dir() { 0 } else { meta.len() },
                modified_ms: meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0),
                name,
            });
        }
        entries.sort_by(|a, b| {
            b.is_dir
                .cmp(&a.is_dir)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        let parent = if dir == self.root {
            None
        } else {
            dir.parent().map(|p| p.display().to_string())
        };
        Ok(Listing {
            path: dir.display().to_string(),
            parent,
            entries,
            truncated,
        })
    }

    pub fn preview(&self, path: &str) -> Result<Preview, FileError> {
        let p = self.resolve(path)?;
        let meta = fs::metadata(&p)?;
        if meta.is_dir() {
            return Err(FileError::Invalid("That's a folder.".into()));
        }
        let base = Preview {
            path: p.display().to_string(),
            size: meta.len(),
            text: None,
            reason: None,
        };
        if meta.len() > MAX_PREVIEW {
            return Ok(Preview {
                reason: Some("Too large to preview — open it instead.".into()),
                ..base
            });
        }
        let mut bytes = Vec::with_capacity(meta.len() as usize);
        fs::File::open(&p)?
            .take(MAX_PREVIEW)
            .read_to_end(&mut bytes)?;
        if bytes.iter().take(8192).any(|&b| b == 0) {
            return Ok(Preview {
                reason: Some("Binary file — open it with its app.".into()),
                ..base
            });
        }
        Ok(Preview {
            text: Some(String::from_utf8_lossy(&bytes).into_owned()),
            ..base
        })
    }

    pub fn mkdir(&self, parent: &str, name: &str) -> Result<String, FileError> {
        let dir = self.resolve(parent)?;
        let target = dir.join(valid_name(name)?);
        if target.exists() {
            return Err(FileError::Invalid(
                "Something with that name already exists.".into(),
            ));
        }
        fs::create_dir(&target)?;
        Ok(target.display().to_string())
    }

    pub fn rename(&self, path: &str, new_name: &str) -> Result<String, FileError> {
        let src = self.resolve(path)?;
        if src == self.root {
            return Err(FileError::Invalid("Can't rename your home folder.".into()));
        }
        let target = src
            .parent()
            .ok_or(FileError::OutsideRoot)?
            .join(valid_name(new_name)?);
        if target.exists() {
            return Err(FileError::Invalid(
                "Something with that name already exists.".into(),
            ));
        }
        fs::rename(&src, &target)?;
        Ok(target.display().to_string())
    }

    /// Resolve a path that must already exist inside the root.
    pub fn resolve_existing(&self, p: &str) -> Result<PathBuf, FileError> {
        self.resolve(p)
    }

    /// Create a NEW text file (never overwrites), making missing folders inside the root.
    pub fn write_new(&self, path: &str, content: &str) -> Result<String, FileError> {
        self.write_agent(path, content, true).map(|w| w.0)
    }

    /// [`Files::write_new`] that also says whether an earlier draft was replaced.
    pub fn write_new_noting(&self, path: &str, content: &str) -> Result<(String, bool), FileError> {
        self.write_agent(path, content, true)
    }

    /// Like [`Files::write_new`], but never replaces anything: a run nobody is watching leaves a
    /// draft that's already there (maybe one they asked for in chat) exactly as it is.
    pub fn write_keep(&self, path: &str, content: &str) -> Result<String, FileError> {
        self.write_agent(path, content, false).map(|w| w.0)
    }

    /// Where an agent's write of `path` lands: missing folders made when `make_dirs`, and a
    /// new name for a draft that's already there resolving to that draft.
    fn agent_target(&self, path: &str, make_dirs: bool) -> Result<PathBuf, FileError> {
        let raw = Path::new(path);
        let abs = if raw.is_absolute() {
            raw.to_path_buf()
        } else {
            self.root.join(raw)
        };
        let name = abs
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| FileError::Invalid("Missing file name.".into()))?;
        let parent = abs.parent().ok_or(FileError::OutsideRoot)?;
        // "Kestrel/Drafts/x.txt" in a fresh home: make the missing folders first (only plain
        // names under the root; resolve() below still checks where they really lead).
        if let (true, Ok(rel)) = (make_dirs, parent.strip_prefix(&self.root)) {
            if rel
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_)))
            {
                let _ = fs::create_dir_all(self.root.join(rel));
            }
        }
        let dir = self.resolve(&parent.display().to_string())?;
        let target = dir.join(valid_name(name)?);
        // Kestrel's own folder (drafts, research, plans it wrote) may be edited in place, so a
        // better draft replaces the old one instead of piling up v2, v3… Everything else in
        // their home is never overwritten.
        let own = self.root.join("Kestrel");
        // One draft per subject: a new name for a draft that's already there
        // ("overdue-chase-halcyon-1042.txt" next to "reminder-halcyon.txt") replaces it.
        let target = if target.starts_with(own.join("Drafts")) && !target.exists() {
            let stem = |p: &Path| {
                p.file_stem()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .to_string()
            };
            let want = stem(&target);
            fs::read_dir(&dir)
                .ok()
                .and_then(|rd| {
                    rd.flatten().map(|e| e.path()).find(|p| {
                        p.is_file()
                            && p.extension() == target.extension()
                            && crate::tasks::same_subject(&stem(p), &want)
                    })
                })
                .unwrap_or(target)
        } else {
            target
        };
        Ok(target)
    }

    /// Whether writing `path` would replace a draft already in Kestrel's own folder.
    pub fn would_replace(&self, path: &str) -> bool {
        self.agent_target(path, false)
            .is_ok_and(|t| t.starts_with(self.root.join("Kestrel")) && t.is_file())
    }

    fn write_agent(
        &self,
        path: &str,
        content: &str,
        may_replace: bool,
    ) -> Result<(String, bool), FileError> {
        if content.len() > 1024 * 1024 {
            return Err(FileError::Invalid(
                "Files written by agents are limited to 1 MB.".into(),
            ));
        }
        let target = self.agent_target(path, true)?;
        let own = self.root.join("Kestrel");
        let replace = target.starts_with(&own) && target.is_file();
        if replace && !may_replace {
            return Err(FileError::Invalid(format!(
                "{} is already there. A run on its own leaves an existing draft as it is: don't rewrite it, and don't list it as done.",
                target.strip_prefix(&self.root).unwrap_or(&target).display()
            )));
        }
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(!replace)
            .truncate(replace)
            .open(&target)
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::AlreadyExists {
                    FileError::Invalid(format!(
                        "{} already exists — pick a new name (agents only replace files in the Kestrel folder).",
                        target.display()
                    ))
                } else {
                    e.into()
                }
            })?;
        std::io::Write::write_all(&mut f, content.as_bytes())?;
        Ok((target.display().to_string(), replace))
    }

    /// [`Files::upload`] for bytes sent as base64 (the shell's IPC is JSON).
    pub fn upload_base64(&self, folder: &str, name: &str, b64: &str) -> Result<String, FileError> {
        use base64::Engine;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(b64.trim())
            .map_err(|_| FileError::Invalid("That upload was damaged — try again.".into()))?;
        self.upload(folder, name, &bytes)
    }

    /// Save a file the operator uploaded (from a phone, tablet or another computer) into
    /// `folder` under the home root, creating the folder if needed. Never overwrites:
    /// a taken name becomes "name (2).ext". Returns the saved path.
    pub fn upload(&self, folder: &str, name: &str, bytes: &[u8]) -> Result<String, FileError> {
        if bytes.len() > 25 * 1024 * 1024 {
            return Err(FileError::Invalid("Files can be up to 25 MB.".into()));
        }
        let folder = folder.trim().trim_matches('/');
        let dir = if folder.is_empty() {
            self.root.clone()
        } else {
            let mut d = self.root.clone();
            for part in folder.split('/') {
                d = d.join(valid_name(part)?);
            }
            d
        };
        fs::create_dir_all(&dir)?;
        let dir = self.resolve(&dir.display().to_string())?;
        let name = valid_name(name.rsplit(['/', '\\']).next().unwrap_or(name))?;
        let (stem, ext) = match name.rsplit_once('.') {
            Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
            _ => (name.to_string(), String::new()),
        };
        for n in 1..1000 {
            let candidate = if n == 1 {
                format!("{stem}{ext}")
            } else {
                format!("{stem} ({n}){ext}")
            };
            let target = dir.join(&candidate);
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&target)
            {
                Ok(mut f) => {
                    std::io::Write::write_all(&mut f, bytes)?;
                    return Ok(target.display().to_string());
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.into()),
            }
        }
        Err(FileError::Invalid("Too many files with that name.".into()))
    }

    /// Moves to the system Trash / Recycle Bin (recoverable).
    pub fn trash(&self, path: &str) -> Result<(), FileError> {
        let p = self.resolve(path)?;
        let protected = p == self.root || self.places().iter().any(|pl| Path::new(&pl.path) == p);
        if protected {
            return Err(FileError::Invalid(
                "That's a system folder — it can't be moved to the Trash.".into(),
            ));
        }
        trash::delete(&p).map_err(|e| FileError::Io(e.to_string()))
    }

    /// Puts the most recently trashed item that came from `path` back where it was (the Undo
    /// after a move to the Trash). Windows and Linux only: macOS gives apps no way to restore.
    pub fn untrash(&self, path: &str) -> Result<(), FileError> {
        let raw = Path::new(path);
        let name = raw
            .file_name()
            .ok_or_else(|| FileError::Invalid("That isn't a file name.".into()))?;
        let parent = self.resolve(&raw.parent().unwrap_or(Path::new("")).display().to_string())?;
        let target = parent.join(name);
        if target.exists() {
            return Err(FileError::Invalid(format!(
                "Something named “{}” is already there.",
                name.to_string_lossy()
            )));
        }
        restore_from_trash(&target)
    }

    /// Open with the OS default app (or reveal a folder in the native file manager).
    pub fn open(&self, path: &str) -> Result<(), FileError> {
        let p = self.resolve(path)?;
        opener::open(&p).map_err(|e| FileError::Io(e.to_string()))
    }
}

#[cfg(any(
    target_os = "windows",
    all(
        unix,
        not(target_os = "macos"),
        not(target_os = "ios"),
        not(target_os = "android")
    )
))]
fn restore_from_trash(target: &Path) -> Result<(), FileError> {
    let items = trash::os_limited::list().map_err(|e| FileError::Io(e.to_string()))?;
    let newest = items
        .into_iter()
        .filter(|i| i.original_path() == target)
        .max_by_key(|i| i.time_deleted)
        .ok_or_else(|| FileError::Invalid("It's no longer in the Trash.".into()))?;
    trash::os_limited::restore_all([newest]).map_err(|e| FileError::Io(e.to_string()))
}

#[cfg(not(any(
    target_os = "windows",
    all(
        unix,
        not(target_os = "macos"),
        not(target_os = "ios"),
        not(target_os = "android")
    )
)))]
fn restore_from_trash(_target: &Path) -> Result<(), FileError> {
    Err(FileError::Invalid(
        "Open the Trash in Finder and choose Put Back.".into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn untrash_puts_it_back() {
        let (f, dir) = sandbox();
        let p = dir.join("blob.bin").canonicalize().unwrap();
        let path = p.display().to_string();
        // Some CI disks have no usable Trash; nothing to undo there.
        if f.trash(&path).is_err() {
            return;
        }
        assert!(!p.exists());
        f.untrash(&path).unwrap();
        assert!(p.exists());
        assert!(f.untrash(&path).is_err(), "a second undo finds nothing");
    }

    fn sandbox() -> (Files, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "kestrel-files-{}-{}",
            std::process::id(),
            rand_suffix()
        ));
        fs::create_dir_all(dir.join("Docs/Deep")).unwrap();
        fs::write(dir.join("Docs/readme.md"), "# hi").unwrap();
        fs::write(dir.join(".hidden"), "x").unwrap();
        fs::write(dir.join("blob.bin"), [0u8, 1, 2, 3]).unwrap();
        (Files::new(dir.clone()).unwrap(), dir)
    }

    fn rand_suffix() -> u128 {
        std::time::SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    }

    #[test]
    fn lists_dirs_first_and_flags_hidden() {
        let (f, dir) = sandbox();
        let l = f.list("").unwrap();
        let names: Vec<_> = l.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["Docs", ".hidden", "blob.bin"]);
        assert!(l.entries[1].hidden);
        assert!(l.parent.is_none(), "root has no parent");
        let sub = f.list(&dir.join("Docs").display().to_string()).unwrap();
        assert_eq!(
            sub.parent.as_deref(),
            Some(f.root().display().to_string().as_str())
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn cannot_escape_the_root() {
        let (f, dir) = sandbox();
        assert!(matches!(f.list("/"), Err(FileError::OutsideRoot)));
        assert!(matches!(
            f.list(&format!("{}/Docs/../..", dir.display())),
            Err(FileError::OutsideRoot)
        ));
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("/", dir.join("escape")).unwrap();
            assert!(matches!(
                f.list(&dir.join("escape").display().to_string()),
                Err(FileError::OutsideRoot)
            ));
        }
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn agents_edit_their_own_drafts_in_place_but_never_overwrite_yours() {
        let (f, dir) = sandbox();
        // A fresh home: the Drafts folder is made on the way.
        f.write_new("Kestrel/Drafts/plan.md", "v1").unwrap();
        assert!(f.write_new("../outside/x.md", "no").is_err());
        f.write_new("Kestrel/Drafts/plan.md", "v2").unwrap();
        assert_eq!(
            fs::read_to_string(dir.join("Kestrel/Drafts/plan.md")).unwrap(),
            "v2"
        );
        f.write_new("mine.md", "theirs").unwrap();
        assert!(f.write_new("mine.md", "agent").is_err());
        assert_eq!(fs::read_to_string(dir.join("mine.md")).unwrap(), "theirs");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn one_draft_per_subject() {
        let (f, dir) = sandbox();
        f.write_new("Kestrel/Drafts/reminder-halcyon.txt", "v1")
            .unwrap();
        let p = f
            .write_new("Kestrel/Drafts/overdue-chase-halcyon-co-1042.txt", "v2")
            .unwrap();
        assert!(p.ends_with("reminder-halcyon.txt"), "{p}");
        assert_eq!(
            fs::read_to_string(dir.join("Kestrel/Drafts/reminder-halcyon.txt")).unwrap(),
            "v2"
        );
        // A different client, or a different kind of note, is its own draft.
        // A run on its own never rewrites a draft that's there, under any name for it.
        assert!(f
            .write_keep("Kestrel/Drafts/halcyon-reminder.txt", "v3")
            .is_err());
        assert!(f
            .write_keep("Kestrel/Drafts/new-subject-alpha.txt", "n")
            .is_ok());
        f.write_new("Kestrel/Drafts/reminder-ortiz.txt", "o")
            .unwrap();
        f.write_new("Kestrel/Drafts/thank-you-halcyon.txt", "t")
            .unwrap();
        assert_eq!(fs::read_dir(dir.join("Kestrel/Drafts")).unwrap().count(), 4);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn previews_text_but_not_binary() {
        let (f, dir) = sandbox();
        let p = f
            .preview(&dir.join("Docs/readme.md").display().to_string())
            .unwrap();
        assert_eq!(p.text.as_deref(), Some("# hi"));
        let b = f
            .preview(&dir.join("blob.bin").display().to_string())
            .unwrap();
        assert!(b.text.is_none() && b.reason.is_some());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn mkdir_and_rename_validate_names() {
        let (f, dir) = sandbox();
        let root = dir.display().to_string();
        let made = f.mkdir(&root, "Projects").unwrap();
        assert!(Path::new(&made).is_dir());
        assert!(f.mkdir(&root, "Projects").is_err(), "no clobber");
        assert!(f.mkdir(&root, "../evil").is_err());
        assert!(f.mkdir(&root, "..").is_err());
        let renamed = f.rename(&made, "Work").unwrap();
        assert!(renamed.ends_with("Work"));
        assert!(f.rename(&renamed, "Docs").is_err(), "no clobber on rename");
        assert!(f.rename(&root, "x").is_err(), "root can't be renamed");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn root_is_protected_from_trash() {
        let (f, dir) = sandbox();
        assert!(f.trash(&dir.display().to_string()).is_err());
        let _ = fs::remove_dir_all(dir);
    }
}
