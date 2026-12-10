const IMPORT_KINDS: &[&str] = &[
    "use_declaration",
    "extern_crate_declaration",
    "import_statement",
    "import_from_statement",
    "future_import_statement",
    "import_declaration",
    "import_spec",
    "import_header",
    "import_or_export",
    "part_directive",
];

const SOURCED_EXPORT_KIND: &str = "export_statement";

pub(super) const SOURCE_FIELD: &str = "source";

const CHARACTER_KINDS: &[&str] = &["char_literal", "character_literal", "rune_literal"];

const PATH_EDGE_CHARACTERS: &[char] = &[
    '"', '\'', '`', '(', ')', '[', ']', '{', '}', '<', '>', ',', ';', ':', '=',
];

pub(super) fn is_import_kind(kind: &str, has_source: bool) -> bool {
    IMPORT_KINDS.contains(&kind) || (kind == SOURCED_EXPORT_KIND && has_source)
}

pub(super) fn is_comment(kind: &str) -> bool {
    kind.contains("comment")
}

pub(super) fn is_string(kind: &str) -> bool {
    !is_comment(kind) && (kind.contains("string") || kind.ends_with("_scalar"))
}

pub(super) fn is_masked(kind: &str) -> bool {
    is_comment(kind) || is_string(kind) || CHARACTER_KINDS.contains(&kind)
}

pub(super) fn is_code_name(kind: &str) -> bool {
    kind.contains("identifier")
}

fn is_path_shaped(token: &str) -> bool {
    let Some((folder, last)) = token.rsplit_once('/') else {
        return false;
    };
    let is_relative = token.starts_with("./") || token.starts_with("../");
    let has_extension = last
        .rsplit_once('.')
        .is_some_and(|(stem, extension)| !stem.is_empty() && !extension.is_empty());
    !folder.contains("//") && (is_relative || has_extension)
}

pub(super) fn list_path_tokens(text: &str) -> Vec<String> {
    text.split(|c: char| c.is_whitespace() || PATH_EDGE_CHARACTERS.contains(&c))
        .map(|token| token.trim_end_matches(['.', '!', '?']))
        .filter(|token| is_path_shaped(token))
        .map(str::to_string)
        .collect()
}

pub(super) fn join_words(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
