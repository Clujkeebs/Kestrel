//! Registry of in-flight model streams so any of them — or all of them, via
//! the Kill Switch — can be cancelled deterministically.

use std::collections::HashMap;
use std::sync::Mutex;
use tokio_util::sync::CancellationToken;

#[derive(Default)]
pub struct StreamRegistry {
    inner: Mutex<HashMap<String, CancellationToken>>,
}

impl StreamRegistry {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, CancellationToken>> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Registers a new stream. Returns `None` if the id is already in flight.
    pub fn register(&self, id: &str) -> Option<CancellationToken> {
        let mut map = self.lock();
        if map.contains_key(id) {
            return None;
        }
        let token = CancellationToken::new();
        map.insert(id.to_string(), token.clone());
        Some(token)
    }

    pub fn finish(&self, id: &str) {
        self.lock().remove(id);
    }

    pub fn cancel(&self, id: &str) -> bool {
        match self.lock().remove(id) {
            Some(t) => {
                t.cancel();
                true
            }
            None => false,
        }
    }

    /// Kill Switch: cancel everything. Returns how many streams were live.
    pub fn cancel_all(&self) -> usize {
        let drained: Vec<_> = self.lock().drain().collect();
        for (_, t) in &drained {
            t.cancel();
        }
        drained.len()
    }

    pub fn active(&self) -> usize {
        self.lock().len()
    }
}

/// Request ids come from the UI; keep them boring.
pub fn valid_request_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_cancel_and_kill_all() {
        let r = StreamRegistry::default();
        let a = r.register("a").unwrap();
        assert!(r.register("a").is_none(), "duplicate ids rejected");
        let b = r.register("b").unwrap();
        assert!(r.cancel("a"));
        assert!(a.is_cancelled());
        assert_eq!(r.cancel_all(), 1);
        assert!(b.is_cancelled());
        assert_eq!(r.active(), 0);
    }

    #[test]
    fn request_id_validation() {
        assert!(valid_request_id("req_abc-123"));
        assert!(!valid_request_id(""));
        assert!(!valid_request_id("../etc"));
        assert!(!valid_request_id(&"x".repeat(65)));
    }
}
