use rudof_rdf::rdf_core::RDFFormat;
use rudof_rdf::rdf_impl::{OxigraphInMemory, ReaderMode};
use shacl::ir::IRSchema;
use shacl::rdf::ShaclParser;
use shacl::validator::processor::{GraphValidation, ShaclProcessor};
use shacl::validator::store::Graph;
use shacl::validator::{ShaclConfig, ShaclValidationMode};

use crate::VerifyError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShapeViolation {
    pub source: Option<String>,
    pub message: String,
}

pub trait RuleChecker {
    fn find_violations(
        &self,
        shapes_ttl: &str,
        data_ttl: &str,
    ) -> Result<Vec<ShapeViolation>, VerifyError>;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ShaclChecker;

fn load_graph(what: &'static str, text: &str) -> Result<OxigraphInMemory, VerifyError> {
    OxigraphInMemory::from_str(text, &RDFFormat::Turtle, None, &ReaderMode::Strict).map_err(|err| {
        VerifyError::Rdf {
            what,
            message: err.to_string(),
        }
    })
}

impl RuleChecker for ShaclChecker {
    fn find_violations(
        &self,
        shapes_ttl: &str,
        data_ttl: &str,
    ) -> Result<Vec<ShapeViolation>, VerifyError> {
        let ast = ShaclParser::new(load_graph("shapes", shapes_ttl)?)
            .parse()
            .map_err(|err| VerifyError::Shapes(err.to_string()))?;
        let schema: IRSchema = ast
            .try_into()
            .map_err(|err| VerifyError::Shapes(format!("{err}")))?;
        let mut validation: GraphValidation = Graph::from(load_graph("data", data_ttl)?).into();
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
