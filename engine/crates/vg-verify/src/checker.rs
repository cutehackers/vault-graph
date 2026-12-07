use rudof_rdf::rdf_core::RDFFormat;
use rudof_rdf::rdf_impl::{OxigraphInMemory, ReaderMode};
use shacl::ir::IRSchema;
use shacl::rdf::ShaclParser;
use shacl::validator::processor::{GraphValidation, ShaclProcessor};
use shacl::validator::store::Graph;
use shacl::validator::{ShaclConfig, ShaclValidationMode};

use crate::VerifyError;

/// One violated shape.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShapeViolation {
    /// IRI of the shape that was violated, when it has one.
    pub source: Option<String>,
    /// The validator's message.
    pub message: String,
}

/// Validates a data graph against a shapes graph.
pub trait RuleChecker {
    /// Returns the violations of `data_ttl` against `shapes_ttl`. Both are Turtle text.
    ///
    /// # Errors
    /// Fails when either text cannot be read or validation cannot run.
    fn violations(
        &self,
        shapes_ttl: &str,
        data_ttl: &str,
    ) -> Result<Vec<ShapeViolation>, VerifyError>;
}

/// The default checker: the rudof `shacl` crate with its native in-memory engine.
#[derive(Debug, Clone, Copy, Default)]
pub struct ShaclChecker;

fn graph(what: &'static str, text: &str) -> Result<OxigraphInMemory, VerifyError> {
    OxigraphInMemory::from_str(text, &RDFFormat::Turtle, None, &ReaderMode::Strict).map_err(|err| {
        VerifyError::Rdf {
            what,
            message: err.to_string(),
        }
    })
}

impl RuleChecker for ShaclChecker {
    fn violations(
        &self,
        shapes_ttl: &str,
        data_ttl: &str,
    ) -> Result<Vec<ShapeViolation>, VerifyError> {
        let ast = ShaclParser::new(graph("shapes", shapes_ttl)?)
            .parse()
            .map_err(|err| VerifyError::Shapes(err.to_string()))?;
        let schema: IRSchema = ast
            .try_into()
            .map_err(|err| VerifyError::Shapes(format!("{err}")))?;
        let mut validation: GraphValidation = Graph::from(graph("data", data_ttl)?).into();
        let report = validation
            .validate(
                &schema,
                &ShaclValidationMode::Native,
                &ShaclConfig::default(),
            )
            .map_err(|err| VerifyError::Validation(err.to_string()))?;
        Ok(report
            .results()
            .iter()
            .map(|result| ShapeViolation {
                source: result
                    .source()
                    .map(|source| source.to_string().trim_matches(['<', '>']).to_owned()),
                message: format!("{:?}", result.message()),
            })
            .collect())
    }
}
