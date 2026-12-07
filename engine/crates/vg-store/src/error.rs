use std::path::PathBuf;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("cannot access {path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{file} is not valid Turtle: {message}")]
    Turtle { file: String, message: String },
    #[error("bad JSON in {path}: {source}")]
    Json {
        path: PathBuf,
        source: serde_json::Error,
    },
    #[error("bad configuration in {path}: {message}")]
    Config { path: PathBuf, message: String },
    #[error(
        "another vg process holds {path} and does not release it. End that process, then try again"
    )]
    Busy { path: PathBuf },
    #[error(
        "the ontology in {path} has format {found}, and this vg reads up to format {supported}. Install the newer vg"
    )]
    NewerFormat {
        path: PathBuf,
        found: u32,
        supported: u32,
    },
    #[error("no pending proposal with id {0}")]
    UnknownProposal(String),
}

impl StoreError {
    pub(crate) fn from_io(path: impl Into<PathBuf>) -> impl FnOnce(std::io::Error) -> Self {
        let path = path.into();
        move |source| Self::Io { path, source }
    }

    pub(crate) fn from_json(path: impl Into<PathBuf>) -> impl FnOnce(serde_json::Error) -> Self {
        let path = path.into();
        move |source| Self::Json { path, source }
    }
}
