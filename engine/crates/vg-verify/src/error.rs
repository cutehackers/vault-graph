use thiserror::Error;

/// Errors of the verify layer.
#[derive(Debug, Error)]
pub enum VerifyError {
    /// The shapes or the data could not be read as RDF.
    #[error("cannot read {what} as Turtle: {message}")]
    Rdf {
        /// `shapes`, `data` or `rule`.
        what: &'static str,
        /// The parser message.
        message: String,
    },
    /// The shapes are not valid SHACL.
    #[error("the rules are not valid SHACL: {0}")]
    Shapes(String),
    /// The validator failed.
    #[error("validation failed: {0}")]
    Validation(String),
    /// An action definition has a pattern that does not compile.
    #[error("action {action} has an invalid pattern: {message}")]
    Pattern {
        /// The action identifier.
        action: String,
        /// The regex error.
        message: String,
    },
    /// A file of the project could not be read.
    #[error(transparent)]
    Store(#[from] vg_store::StoreError),
}
