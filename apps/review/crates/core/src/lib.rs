//! The review projects of papers-review, with no user interface: a folder,
//! what `review.toml` adds to it, and its files.

// the colours of a project, as Papers Write's have them: one palette for both apps
pub use write_core::colour;
// the files of a project, as Papers Write has them (review.toml left out, as write.toml is)
pub use write_core::files;
pub mod project;
#[cfg(test)]
mod properties;

pub use colour::Colour;
pub use files::{Kind, Node};
pub use project::{Error, MANIFEST, Manifest, Project, REVIEW, ReviewFile};
pub use toml_edit::Datetime;
