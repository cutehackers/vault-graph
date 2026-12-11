use crate::code_facts::{ImportSyntax, LanguageTable, TestNameRule};

pub(crate) const JAVA: LanguageTable = LanguageTable {
    name: "Java",
    extensions: &["java"],
    is_compiled: cfg!(feature = "lang-java"),
    has_outline_rules: true,
    definition_kinds: &[],
    member_body_kinds: &[],
    test_names: &[TestNameRule::MarkedFunction {
        function_kinds: &["method_declaration"],
        marker_kinds: &["marker_annotation", "annotation"],
        marker_names: &[
            "Test",
            "ParameterizedTest",
            "RepeatedTest",
            "TestFactory",
            "TestTemplate",
        ],
        marker_suffixes: &[],
    }],
    import_syntax: ImportSyntax::JavaImport,
};
