use crate::code_facts::{ImportSyntax, LanguageTable, TestNameRule};

pub(crate) const RUST: LanguageTable = LanguageTable {
    name: "Rust",
    extensions: &["rs"],
    is_compiled: cfg!(feature = "lang-rust"),
    has_outline_rules: true,
    definition_kinds: &[],
    member_body_kinds: &[],
    test_names: &[TestNameRule::MarkedFunction {
        function_kinds: &["function_item"],
        marker_kinds: &["attribute_item"],
        marker_names: &["test", "rstest"],
        marker_suffixes: &[],
    }],
    import_syntax: ImportSyntax::RustUse,
};
