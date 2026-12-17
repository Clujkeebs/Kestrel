//! Real terminal sessions: the user's own shell (zsh, bash, fish, PowerShell)
//! in a pseudo-terminal. Output is streamed to a callback; the shell layer
//! forwards it to xterm.js as `kestrel:pty` events.

use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use thiserror::Error;

pub const MAX_SESSIONS: usize = 16;
const MAX_WRITE: usize = 64 * 1024;

#[derive(Debug, Error)]
pub enum PtyError {
    #[error("Too many terminals open (max {MAX_SESSIONS}). Close one and try again.")]
    TooMany,
    #[error("That terminal session has ended.")]
    NoSession,
    #[error("Input too large.")]
    TooLarge,
    #[error("Couldn't start a shell: {0}")]
    Spawn(String),
    #[error("Terminal I/O failed: {0}")]
    Io(String),
}

struct Session {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    child: Box<dyn Child + Send + Sync>,
}

#[derive(Default)]
pub struct PtyManager {
    sessions: Arc<Mutex<HashMap<u32, Session>>>,
    next: AtomicU32,
}

fn size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        rows: rows.clamp(2, 500),
        cols: cols.clamp(2, 1000),
        pixel_width: 0,
        pixel_height: 0,
    }
}

/// Decodes a byte stream into UTF-8 strings without splitting characters.
#[derive(Default)]
pub struct Utf8Carry(Vec<u8>);

impl Utf8Carry {
    pub fn push(&mut self, bytes: &[u8]) -> String {
        self.0.extend_from_slice(bytes);
        match std::str::from_utf8(&self.0) {
            Ok(s) => {
                let out = s.to_string();
                self.0.clear();
                out
            }
            Err(e) => {
                let valid = e.valid_up_to();
                // An incomplete trailing sequence is at most 3 bytes; anything else is junk.
                let keep = if e.error_len().is_none() {
                    self.0.len() - valid
                } else {
                    0
                };
                let out = String::from_utf8_lossy(&self.0[..self.0.len() - keep]).into_owned();
                self.0.drain(..self.0.len() - keep);
                out
            }
        }
    }
}

impl PtyManager {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<u32, Session>> {
        self.sessions.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Start the user's default shell. `on_output` gets UTF-8 text as it arrives;
    /// `on_exit` fires once with the exit code when the shell ends.
    pub fn spawn(
        &self,
        cols: u16,
        rows: u16,
        on_output: impl Fn(String) + Send + 'static,
        on_exit: impl FnOnce(Option<u32>) + Send + 'static,
    ) -> Result<u32, PtyError> {
        if self.lock().len() >= MAX_SESSIONS {
            return Err(PtyError::TooMany);
        }
        let pair = native_pty_system()
            .openpty(size(cols, rows))
            .map_err(|e| PtyError::Spawn(e.to_string()))?;
        let mut cmd = CommandBuilder::new_default_prog();
        if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
            cmd.cwd(home);
        }
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("TERM_PROGRAM", "Kestrel");
        let child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| PtyError::Spawn(e.to_string()))?;
        drop(pair.slave);
        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| PtyError::Io(e.to_string()))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|e| PtyError::Io(e.to_string()))?;

        let id = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        self.lock().insert(
            id,
            Session {
                master: pair.master,
                writer,
                child,
            },
        );

        let sessions = self.sessions.clone();
        std::thread::Builder::new()
            .name(format!("kestrel-pty-{id}"))
            .spawn(move || {
                let mut buf = [0u8; 16 * 1024];
                let mut carry = Utf8Carry::default();
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            let s = carry.push(&buf[..n]);
                            if !s.is_empty() {
                                on_output(s);
                            }
                        }
                    }
                }
                let session = sessions
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .remove(&id);
                let code = session
                    .and_then(|mut s| s.child.wait().ok())
                    .map(|st| st.exit_code());
                on_exit(code);
            })
            .map_err(|e| PtyError::Spawn(e.to_string()))?;
        Ok(id)
    }

    pub fn write(&self, id: u32, data: &str) -> Result<(), PtyError> {
        if data.len() > MAX_WRITE {
            return Err(PtyError::TooLarge);
        }
        let mut map = self.lock();
        let s = map.get_mut(&id).ok_or(PtyError::NoSession)?;
        s.writer
            .write_all(data.as_bytes())
            .map_err(|e| PtyError::Io(e.to_string()))?;
        s.writer.flush().map_err(|e| PtyError::Io(e.to_string()))
    }

    pub fn resize(&self, id: u32, cols: u16, rows: u16) -> Result<(), PtyError> {
        let map = self.lock();
        let s = map.get(&id).ok_or(PtyError::NoSession)?;
        s.master
            .resize(size(cols, rows))
            .map_err(|e| PtyError::Io(e.to_string()))
    }

    pub fn kill(&self, id: u32) -> bool {
        match self.lock().get_mut(&id) {
            Some(s) => {
                let _ = s.child.kill();
                true
            }
            None => false,
        }
    }

    pub fn kill_all(&self) {
        for s in self.lock().values_mut() {
            let _ = s.child.kill();
        }
    }

    pub fn count(&self) -> usize {
        self.lock().len()
    }
}

impl Drop for PtyManager {
    fn drop(&mut self) {
        self.kill_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    #[test]
    fn utf8_carry_never_splits_characters() {
        let bytes = "ok 🦅 é".as_bytes();
        for split in 0..bytes.len() {
            let mut c = Utf8Carry::default();
            let s = c.push(&bytes[..split]) + &c.push(&bytes[split..]);
            assert_eq!(s, "ok 🦅 é", "split at {split}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn runs_a_real_shell_round_trip() {
        let pty = PtyManager::default();
        let (tx, rx) = mpsc::channel::<String>();
        let (etx, erx) = mpsc::channel();
        let id = pty
            .spawn(
                80,
                24,
                move |s| {
                    let _ = tx.send(s);
                },
                move |code| {
                    let _ = etx.send(code);
                },
            )
            .unwrap();
        pty.resize(id, 120, 40).unwrap();
        pty.write(id, "echo kestrel-$((6*7))\n").unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut out = String::new();
        while Instant::now() < deadline && !out.contains("kestrel-42") {
            if let Ok(s) = rx.recv_timeout(Duration::from_millis(200)) {
                out.push_str(&s);
            }
        }
        assert!(out.contains("kestrel-42"), "shell output: {out:?}");
        pty.write(id, "exit 3\n").unwrap();
        let code = erx
            .recv_timeout(Duration::from_secs(10))
            .expect("shell exited");
        assert_eq!(code, Some(3));
        assert_eq!(pty.count(), 0);
        assert!(matches!(pty.write(id, "x"), Err(PtyError::NoSession)));
    }
}
