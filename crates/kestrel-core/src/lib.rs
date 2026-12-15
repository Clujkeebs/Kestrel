//! # kestrel-core
//!
//! The deterministic heart of Kestrel OS. Everything that touches secrets,
//! the network, sandbox permissions or money lives here — never in the
//! TypeScript shell and never inside an LLM prompt.
//!
//! | Sprint | Module                       | Responsibility                                   |
//! |--------|------------------------------|--------------------------------------------------|
//! | 0      | [`system`]                   | Boot + host introspection for the shell          |
//! | 1      | [`vault`], [`gateway`], [`streams`] | OS keychain vault, streaming multi-model gateway, cancellation |
//! | 2      | `realms`, `context_engine`   | Hard-walled Realm DBs, prefix caching, ROI       |
//! | 3      | `mutator`                    | Path-confined widget writes + git2 rollback      |
//! | 4+     | `risk_engine`                | Spend caps, drawdown breakers, autonomy policy   |

pub mod agent;
pub mod appcalc;
pub mod appearance;
pub mod audit;
pub mod budget;
pub mod calendar;
pub mod catalog;
pub mod cdp;
pub mod chats_import;
pub mod clock;
pub mod cloud;
pub mod connector;
pub mod context;
pub mod docs;
pub mod embed;
pub mod export;
pub mod files;
pub mod firewall;
pub mod forge;
pub mod gateway;
pub mod ghost;
pub mod initiative;
pub mod mail;
pub mod mcp;
pub mod mcp_http;
pub mod mcp_oauth;
pub mod memory;
pub mod mutator;
pub mod passwords;
pub mod payments;
pub mod persona;
pub mod prices;
pub mod provider;
pub mod pty;
pub mod realms;
pub mod risk;
pub mod router;
pub mod routines;
pub mod rules;
pub mod search;
pub mod seed;
pub mod smtp;
pub mod sse;
pub mod streams;
pub mod sync;
pub mod system;
pub mod tasks;
pub mod team;
pub mod totp;
pub mod turn;
pub mod update;
pub mod vault;
pub mod wallet;
pub mod websearch;

pub use provider::Provider;
pub use system::{boot_info, BootInfo};

/// Semantic version of the core crate, surfaced in the shell's About pane.
pub const CORE_VERSION: &str = env!("CARGO_PKG_VERSION");
