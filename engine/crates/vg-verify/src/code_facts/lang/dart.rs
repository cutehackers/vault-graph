use crate::code_facts::{LanguageTable, TestNameRule};

pub(crate) const DART: LanguageTable = LanguageTable {
    name: "Dart",
    extensions: &["dart"],
    is_compiled: cfg!(feature = "lang-dart"),
    has_outline_rules: false,
    definition_kinds: &[
        "class_declaration",
        "mixin_declaration",
        "enum_declaration",
        "extension_declaration",
        "extension_type_declaration",
        "function_signature",
        "getter_signature",
        "setter_signature",
        "constructor_signature",
        "constant_constructor_signature",
        "factory_constructor_signature",
        "redirecting_factory_constructor_signature",
        "static_final_declaration",
    ],
    test_names: TestNameRule::TitledCall {
        call_kinds: &["call_expression"],
        callees: &["test", "testWidgets"],
    },
};
