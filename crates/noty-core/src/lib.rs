//! NotY core: vault, Markdown parsing, SQLite+FTS5 index, search, graph, databases, formulas, import, AI client.
//! Clean-room implementation; independent from Tauri and from any UI toolkit.

pub mod ai;
pub mod databases;
pub mod error;
pub mod formula;
pub mod import;
pub mod index;
pub mod markdown;
pub mod search;
pub mod vault;

pub use error::{NotyError, Result};
pub use index::Index;
pub use vault::Vault;
