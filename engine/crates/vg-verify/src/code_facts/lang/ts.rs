use crate::code_facts::{ImportSyntax, LanguageTable, TestNameRule};

const TEST_TITLE_RULES: &[TestNameRule] = &[TestNameRule::TitledCall {
    call_kinds: &["call_expression"],
    callees: &["test", "it"],
    modifiers: &["only", "concurrent", "skip", "todo"],
    skip_modifiers: &["skip", "todo"],
    table_modifier: Some("each"),
}];

pub(crate) const TYPESCRIPT: LanguageTable = LanguageTable {
    name: "TypeScript",
    extensions: &["ts", "cts", "mts"],
    is_compiled: cfg!(feature = "lang-typescript"),
    has_outline_rules: true,
    definition_kinds: &[],
    member_body_kinds: &[],
    test_names: TEST_TITLE_RULES,
    import_syntax: ImportSyntax::Quoted,
};

pub(crate) const TSX: LanguageTable = LanguageTable {
    name: "TSX",
    extensions: &["tsx"],
    is_compiled: cfg!(feature = "lang-typescript"),
    has_outline_rules: true,
    definition_kinds: &[],
    member_body_kinds: &[],
    test_names: TEST_TITLE_RULES,
    import_syntax: ImportSyntax::Quoted,
};
