use crate::code_facts::{ImportSyntax, LanguageTable, TestNameRule};

pub(crate) const JAVASCRIPT: LanguageTable = LanguageTable {
    name: "JavaScript",
    extensions: &["js", "cjs", "mjs", "jsx"],
    is_compiled: cfg!(feature = "lang-javascript"),
    has_outline_rules: true,
    definition_kinds: &[],
    member_body_kinds: &[],
    test_names: &[TestNameRule::TitledCall {
        call_kinds: &["call_expression"],
        callees: &["test", "it"],
        modifiers: &["only", "concurrent", "skip", "todo"],
        skip_modifiers: &["skip", "todo"],
        table_modifier: Some("each"),
    }],
    import_syntax: ImportSyntax::Quoted,
};
