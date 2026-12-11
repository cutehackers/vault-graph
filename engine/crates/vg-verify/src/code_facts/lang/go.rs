use crate::code_facts::{ImportSyntax, LanguageTable, TestNameRule};

const TEST_FUNCTION_KINDS: &[&str] = &["function_declaration"];

const TEST_PREFIX: &str = "Test";

pub(crate) const GO: LanguageTable = LanguageTable {
    name: "Go",
    extensions: &["go"],
    is_compiled: cfg!(feature = "lang-go"),
    has_outline_rules: true,
    definition_kinds: &["type_spec", "type_alias"],
    member_body_kinds: &["block"],
    test_names: &[
        TestNameRule::PrefixedFunction {
            function_kinds: TEST_FUNCTION_KINDS,
            prefix: TEST_PREFIX,
        },
        TestNameRule::SubtestCall {
            call_kinds: &["call_expression"],
            callee_suffix: ".Run",
            function_kinds: TEST_FUNCTION_KINDS,
            function_prefix: TEST_PREFIX,
        },
    ],
    import_syntax: ImportSyntax::Quoted,
};
