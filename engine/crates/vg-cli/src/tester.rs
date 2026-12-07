use vg_build::RuleTester;
use vg_model::{ActionDefinition, Rule};

pub(crate) struct GateTester;

impl RuleTester for GateTester {
    fn blocks(&self, action: &ActionDefinition, rule: &Rule, text: &str) -> Result<bool, String> {
        vg_verify::blocks(action, rule, text).map_err(|err| err.to_string())
    }
}
