use crate::code_facts::{ImportSyntax, LanguageTable, TestNameRule};

pub(crate) const PYTHON: LanguageTable = LanguageTable {
    name: "Python",
    extensions: &["py", "pyi"],
    is_compiled: cfg!(feature = "lang-python"),
    has_outline_rules: true,
    definition_kinds: &[],
    member_body_kinds: &[],
    test_names: &[TestNameRule::PrefixedFunction {
        function_kinds: &["function_definition"],
        prefix: "test",
    }],
    import_syntax: ImportSyntax::PythonImport,
};
