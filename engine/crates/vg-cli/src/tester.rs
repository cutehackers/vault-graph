use vg_build::RuleTester;
use vg_model::{ActionDefinition, GateSection, Rule};
use vg_store::{GraphIndex as _, Store};

pub(crate) struct GateTester;

impl RuleTester for GateTester {
    fn is_blocking(
        &self,
        gate: &GateSection,
        action: &ActionDefinition,
        rule: &Rule,
        text: &str,
    ) -> Result<bool, String> {
        vg_verify::is_blocking_with_gate(gate, action, rule, text).map_err(|err| err.to_string())
    }
}

pub(crate) fn load_gate_section(store: &Store) -> GateSection {
    if let Ok(fingerprint) = store.compute_graph_fingerprint()
        && let Ok(Some(section)) = store.open_graph_index().read_gate_if_current(fingerprint)
    {
        return section;
    }
    vg_reason::compile_in_memory(store)
        .map(|compiled| compiled.gate)
        .unwrap_or_default()
}
