//! # kestrel-core
//!
//! The deterministic heart of Kestrel OS. Everything that touches secrets,
//! the network, sandbox permissions or money lives here — never in the
//! TypeScript shell and never inside an LLM prompt.
//!
//! Module roadmap (one per sprint, strictly sequential):
//!
//! | Sprint | Module              | Responsibility                                   |
//! |--------|---------------------|--------------------------------------------------|
//! | 0      | [`system`]          | Boot + host introspection for the shell          |
//! | 1      | `vault`, `gateway`  | OS keychain vault, streaming multi-model gateway |
//! | 2      | `realms`, `context_engine` | Hard-walled Realm DBs, prefix caching, ROI |
//! | 3      | `mutator`           | Path-confined widget writes + git2 rollback      |
//! | 4+     | `risk_engine`       | Spend caps, drawdown breakers, Kill Switch       |

pub mod system;

pub use system::{boot_info, BootInfo};

/// Semantic version of the core crate, surfaced in the shell's About pane.
pub const CORE_VERSION: &str = env!("CARGO_PKG_VERSION");
