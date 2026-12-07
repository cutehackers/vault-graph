use vg_build::RuleTester;
use vg_model::{ActionDefinition, Rule};

pub(crate) struct GateTester;

impl RuleTester for GateTester {
    fn is_blocking(
        &self,
        action: &ActionDefinition,
        rule: &Rule,
        text: &str,
    ) -> Result<bool, String> {
        vg_verify::is_blocking(action, rule, text).map_err(|err| err.to_string())
    }
}
