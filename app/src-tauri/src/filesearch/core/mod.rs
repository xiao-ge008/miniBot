// 内嵌自 https://github.com/GG-hmg/search-everything (MIT License)
// Copyright (c) 2026 GG-hmg

pub mod builder;
pub mod config;
pub mod content;
pub mod index;
pub mod persist;
pub mod query;
pub mod search;
pub mod watch;

pub use builder::{build_index, BuildOptions, BuildProgress};
pub use config::Config;
pub use index::Index;
pub use query::parse as parse_query;
pub use search::{search, SearchOptions, SortMode};
