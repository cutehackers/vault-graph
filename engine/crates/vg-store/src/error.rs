use std::path::PathBuf;

use thiserror::Error;

/// Errors of the store layer.
#[derive(Debug, Error)]
pub enum StoreError {
    /// A file could not be read or written.
    #[error("cannot access {path}: {source}")]
    Io {
        /// The file or folder.
        path: PathBuf,
        /// The underlying error.
        source: std::io::Error,
    },
    /// An original file is not valid Turtle.
    #[error("{file} is not valid Turtle: {message}")]
    Turtle {
        /// Which original file.
        file: String,
        /// The parser message.
        message: String,
    },
    /// A JSON file could not be read or written.
    #[error("bad JSON in {path}: {source}")]
    Json {
        /// The file.
        path: PathBuf,
        /// The underlying error.
        source: serde_json::Error,
    },
    /// The configuration file is not valid.
    #[error("bad configuration in {path}: {message}")]
    Config {
        /// The file.
        path: PathBuf,
        /// The parser message.
        message: String,
    },
    /// Another process holds the lock of the store and does not let go.
    #[error(
        "another vg process holds {path} and does not release it. End that process, then try again"
    )]
    Busy {
        /// The lock file.
        path: PathBuf,
    },
    /// The ontology was written by a newer engine.
    #[error(
        "the ontology in {path} has format {found}, and this vg reads up to format {supported}. Install the newer vg"
    )]
    NewerFormat {
        /// The ontology folder.
        path: PathBuf,
        /// Format number in the folder.
        found: u32,
        /// Highest format this engine reads.
        supported: u32,
    },
    /// No proposal has this identifier.
    #[error("no pending proposal with id {0}")]
    UnknownProposal(String),
}

impl StoreError {
    pub(crate) fn io(path: impl Into<PathBuf>) -> impl FnOnce(std::io::Error) -> Self {
        let path = path.into();
        move |source| Self::Io { path, source }
    }

    pub(crate) fn json(path: impl Into<PathBuf>) -> impl FnOnce(serde_json::Error) -> Self {
        let path = path.into();
        move |source| Self::Json { path, source }
    }
}
