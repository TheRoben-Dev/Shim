//! Shim's core: the document (a feature list), its undo history and the
//! geometry the viewport draws. No Tauri here, so all of it is testable with
//! `cargo test -p shim-core` on any machine.

pub mod checks;
pub mod document;
pub mod eval;
pub mod history;
pub mod io;
pub mod mesh;
pub mod poly;
pub mod reshape;
pub mod templates;
pub mod text;

pub use document::{Document, Edit, Feature, FeatureId, FeatureKind, HoleHead, Mode, Op, Pattern, Transform};
pub use history::{DocState, Session};
pub use reshape::ShapeOp;

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum Error {
    #[error("no feature with id {0}")]
    NoFeature(FeatureId),
    #[error("{0}")]
    Invalid(String),
    #[error("this file was made by a newer Shim (format {0}); update Shim to open it")]
    NewerFormat(u32),
    #[error("couldn't read the document: {0}")]
    Parse(String),
}

pub type Result<T> = std::result::Result<T, Error>;
