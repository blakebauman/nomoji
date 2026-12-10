//! The derived link graph, backlinks, tags and search index.

mod files;
mod graph;
mod index;
mod moves;
mod query;
mod text;

pub use graph::{Backlinks, Destination, Graph};
pub use index::{Index, IndexError};
pub use moves::{LinkEdit, MovePlan};
pub use nomoji_markdown::split_frontmatter;
pub use query::SearchResults;
pub use text::{Excerpt, Mentions, Part};
