//! Codebase intelligence engine: a local, incremental index of a repository.
//! It has no network code and never stores source text.

pub mod discover;
pub mod error;
pub mod facts;
pub mod git;
pub mod index;
pub mod parse;
pub mod project;
pub mod query;
pub mod report;
pub mod resolve;
pub mod secrets;
pub mod store;
pub mod util;

/// Directory, relative to the repository root, that holds all index state.
pub const DIR: &str = ".engineering-intelligence";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
