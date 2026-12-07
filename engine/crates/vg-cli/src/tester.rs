use vg_build::RuleTester;
use vg_model::{ActionDef, Rule};

/// Tries rules with the verify layer, so a self-test runs the same check as the hook.
pub(crate) struct GateTester;

impl RuleTester for GateTester {
    fn blocks(&self, action: &ActionDef, rule: &Rule, text: &str) -> Result<bool, String> {
        vg_verify::blocks(action, rule, text).map_err(|err| err.to_string())
    }
}
