//! Pure-Rust port of [gositter](https://github.com/dobbo-ca/gositter) v0.2.0, itself a
//! pure-Go port of the tree-sitter v0.25.0 runtime, with the runtime changes up to v0.25.10.

mod api;
mod export;
mod language;
mod length;
mod lexer;
mod node;
mod parser;
mod stack;
mod subtree;
#[cfg(test)]
mod test_language;
mod tree;
mod tree_cursor;

pub use api::*;
#[doc(hidden)]
pub use export::{SummaryCheck, advance_run_matches_reference};
pub use node::Node;
pub use parser::{DEFAULT_WORK_PER_BYTE, LanguageError, Limits, Parser};
#[doc(hidden)]
pub use stack::{SHRINK_LINKS, SHRINK_NODES};
#[doc(hidden)]
pub use subtree::{KEPT_HEAP_CHUNKS, SHRINK_CHILDREN};
pub use tree::Tree;
pub use tree_cursor::TreeCursor;
