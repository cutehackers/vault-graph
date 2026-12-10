use crate::code_facts::{LanguageTable, TestNameRule};

pub(crate) const YAML: LanguageTable = LanguageTable {
    name: "YAML",
    extensions: &["yaml", "yml"],
    is_compiled: cfg!(feature = "lang-yaml"),
    has_outline_rules: false,
    definition_kinds: &[],
    test_names: TestNameRule::None,
};
