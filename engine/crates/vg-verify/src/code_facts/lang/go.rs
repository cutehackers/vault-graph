use crate::code_facts::{LanguageTable, TestNameRule};

pub(crate) const GO: LanguageTable = LanguageTable {
    name: "Go",
    extensions: &["go"],
    is_compiled: cfg!(feature = "lang-go"),
    has_outline_rules: true,
    definition_kinds: &[],
    test_names: TestNameRule::PrefixedFunction {
        function_kinds: &["function_declaration"],
        prefix: "Test",
    },
};
