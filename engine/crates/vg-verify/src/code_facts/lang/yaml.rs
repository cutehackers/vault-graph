use crate::code_facts::{ImportSyntax, LanguageTable};

pub(crate) const YAML: LanguageTable = LanguageTable {
    name: "YAML",
    extensions: &["yaml", "yml"],
    is_compiled: cfg!(feature = "lang-yaml"),
    has_outline_rules: false,
    definition_kinds: &[],
    member_body_kinds: &[],
    test_names: &[],
    import_syntax: ImportSyntax::None,
};
