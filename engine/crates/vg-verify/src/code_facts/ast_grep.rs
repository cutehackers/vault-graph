use std::cell::RefCell;
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::str::FromStr;

use ast_grep_core::tree_sitter::StrDoc;
use ast_grep_core::{AstGrep, Node};
use ast_grep_language::SupportLang;
use ast_grep_outline::DEFAULT_OUTLINE_RULES;
use ast_grep_outline::combined_extractor::CombinedExtractors;
use ast_grep_outline::extractor::{SerializableOutlineRule, parse_outline_rules};
use ast_grep_outline::model::OutlineEntry;
use ast_grep_outline::options::{
    OutlineEntryDetail, OutlineExtractorOptions, OutlineFlagFilter, OutlineMemberOptions,
};

use super::kinds;
use super::targets;
use super::{
    CodeReadError, CodeReader, Definition, DefinitionScope, FileFacts, ImportSyntax,
    LANGUAGE_TABLES, LanguageSupport, LanguageTable, Link, LinkKind, NameAt, OutlineRulesError,
    ReExport, TestNameRule,
};

type SyntaxNode<'tree> = Node<'tree, StrDoc<SupportLang>>;

const IMPL_KIND: &str = "impl_item";
const RULE_SEPARATOR: &str = "---";
const BODY_KIND: &str = "block";
const INLINE_MODULE_KIND: &str = "mod_item";

struct ParserLanguage {
    table: &'static LanguageTable,
    language: SupportLang,
    outline: CombinedExtractors<SupportLang>,
}

const PARSED_LIMIT: usize = 4096;
const PACKAGE_INIT_FILE: &str = "__init__.py";

type ParsedKey = (&'static str, bool, usize, u64);

pub struct AstGrepReader {
    languages: Vec<ParserLanguage>,
    parsed: RefCell<HashMap<ParsedKey, FileFacts>>,
}

fn hash_source(source: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    source.hash(&mut hasher);
    hasher.finish()
}

struct PendingRules {
    table: &'static LanguageTable,
    language: SupportLang,
    rules: Vec<SerializableOutlineRule<SupportLang>>,
}

fn split_rule_documents(rules: &str) -> Vec<String> {
    let mut documents = vec![String::new()];
    for line in rules.lines() {
        if line.trim_end() == RULE_SEPARATOR {
            documents.push(String::new());
            continue;
        }
        if let Some(document) = documents.last_mut() {
            document.push_str(line);
            document.push('\n');
        }
    }
    documents.retain(|document| !document.trim().is_empty());
    documents
}

fn build_outline_options() -> OutlineExtractorOptions {
    OutlineExtractorOptions {
        imports: OutlineFlagFilter::No,
        detail: OutlineEntryDetail::Name,
        members: Some(OutlineMemberOptions {
            public: OutlineFlagFilter::Any,
            detail: OutlineEntryDetail::Name,
        }),
        ..OutlineExtractorOptions::default()
    }
}

fn find_rule_language(document: &str) -> Result<Option<SupportLang>, OutlineRulesError> {
    let named = parse_outline_rules::<String>(document)
        .map_err(|error| OutlineRulesError::Rule(error.to_string()))?;
    Ok(named
        .first()
        .and_then(|rule| SupportLang::from_str(&rule.common().language).ok()))
}

impl AstGrepReader {
    pub fn load() -> Result<Self, OutlineRulesError> {
        let mut pending = Vec::new();
        for table in LANGUAGE_TABLES
            .iter()
            .copied()
            .filter(|table| table.is_compiled)
        {
            let language = SupportLang::from_str(table.name)
                .map_err(|_| OutlineRulesError::Parser(table.name))?;
            pending.push(PendingRules {
                table,
                language,
                rules: Vec::new(),
            });
        }
        for document in split_rule_documents(DEFAULT_OUTLINE_RULES) {
            let Some(language) = find_rule_language(&document)? else {
                continue;
            };
            let Some(entry) = pending.iter_mut().find(|entry| entry.language == language) else {
                continue;
            };
            let rules = parse_outline_rules::<SupportLang>(&document)
                .map_err(|error| OutlineRulesError::Rule(error.to_string()))?;
            entry.rules.extend(rules);
        }
        let mut languages = Vec::new();
        for entry in pending {
            if entry.table.has_outline_rules && entry.rules.is_empty() {
                return Err(OutlineRulesError::Missing(entry.table.name));
            }
            let outline = CombinedExtractors::try_from_rules(
                entry.rules,
                build_outline_options(),
                &Default::default(),
            )
            .map_err(|error| OutlineRulesError::Rule(error.to_string()))?;
            languages.push(ParserLanguage {
                table: entry.table,
                language: entry.language,
                outline,
            });
        }
        Ok(Self {
            languages,
            parsed: RefCell::new(HashMap::new()),
        })
    }

    fn find_parser_language(&self, path: &Path) -> Result<&ParserLanguage, CodeReadError> {
        let shown = path.display().to_string();
        match super::find_language_support(path) {
            LanguageSupport::Compiled(name) => self
                .languages
                .iter()
                .find(|language| language.table.name == name)
                .ok_or(CodeReadError::NotCompiled {
                    path: shown,
                    language: name,
                }),
            LanguageSupport::NotCompiled(name) => Err(CodeReadError::NotCompiled {
                path: shown,
                language: name,
            }),
            LanguageSupport::Unknown => Err(CodeReadError::UnknownLanguage { path: shown }),
        }
    }
}

impl CodeReader for AstGrepReader {
    fn find_language(&self, path: &Path) -> LanguageSupport {
        super::find_language_support(path)
    }

    fn read_facts(&self, path: &Path, source: &str) -> Result<FileFacts, CodeReadError> {
        let parser_language = self.find_parser_language(path)?;
        let is_package_init = path
            .file_name()
            .is_some_and(|name| name == PACKAGE_INIT_FILE);
        let key = (
            parser_language.table.name,
            is_package_init,
            source.len(),
            hash_source(source),
        );
        if let Some(facts) = self.parsed.borrow().get(&key) {
            return Ok(facts.clone());
        }
        let root = AstGrep::<StrDoc<SupportLang>>::try_new(source, parser_language.language)
            .map_err(|message| CodeReadError::Parse {
                path: path.display().to_string(),
                language: parser_language.table.name,
                message,
            })?;
        let top = root.root();
        let mut facts = FileFacts {
            has_syntax_error: top.get_inner_node().has_error(),
            ..FileFacts::default()
        };
        let name_lines =
            collect_tree_facts(&top, parser_language.table, is_package_init, &mut facts);
        for item in parser_language.outline.extract(top.clone()) {
            if item.is_import {
                continue;
            }
            push_outline_definition(
                &item.entry,
                DefinitionScope::TopLevel,
                &name_lines,
                &mut facts,
            );
            for member in &item.members {
                push_outline_definition(
                    &member.entry,
                    DefinitionScope::Member,
                    &name_lines,
                    &mut facts,
                );
            }
        }
        facts.sort();
        let mut parsed = self.parsed.borrow_mut();
        if parsed.len() >= PARSED_LIMIT {
            parsed.clear();
        }
        parsed.insert(key, facts.clone());
        drop(parsed);
        Ok(facts)
    }
}

fn normalize_definition_name(name: &str) -> String {
    let without_generics = name.split('<').next().unwrap_or_default();
    without_generics
        .rsplit("::")
        .next()
        .unwrap_or_default()
        .trim()
        .to_string()
}

fn push_outline_definition(
    entry: &OutlineEntry<'_>,
    scope: DefinitionScope,
    name_lines: &NameLines,
    facts: &mut FileFacts,
) {
    let kind = if entry.ast_kind == IMPL_KIND {
        "impl".to_string()
    } else {
        format!("{:?}", entry.symbol_type).to_lowercase()
    };
    facts.definitions.push(Definition {
        line: name_lines
            .get(&(entry.range.byte_offset.start, entry.range.byte_offset.end))
            .copied()
            .unwrap_or(entry.range.start.line),
        name: normalize_definition_name(&entry.name),
        kind,
        scope,
    });
}

fn is_import_node(node: &SyntaxNode<'_>, kind: &str) -> bool {
    kinds::is_import_kind(kind, node.field(kinds::SOURCE_FIELD).is_some())
}

type NameLines = HashMap<(usize, usize), usize>;

fn read_text_without_comments(node: &SyntaxNode<'_>) -> String {
    let start = node.range().start;
    let text = node.text();
    let mut comments = Vec::new();
    let mut pending = vec![node.clone()];
    while let Some(current) = pending.pop() {
        if kinds::is_comment(&current.kind()) {
            comments.push(current.range());
            continue;
        }
        pending.extend(current.children());
    }
    comments.sort_by_key(|range| range.start);
    let mut kept = String::new();
    let mut cursor = 0;
    for range in comments {
        let from = range.start.saturating_sub(start);
        let to = range.end.saturating_sub(start);
        if from < cursor {
            continue;
        }
        kept.push_str(text.get(cursor..from).unwrap_or_default());
        kept.push(' ');
        cursor = to;
    }
    kept.push_str(text.get(cursor..).unwrap_or_default());
    kinds::join_words(&kept)
}

fn collect_script_reexports(
    node: &SyntaxNode<'_>,
    line: usize,
    end_line: usize,
    reexports: &mut Vec<ReExport>,
) {
    let Some(source_node) = node.field(kinds::SOURCE_FIELD) else {
        return;
    };
    let target = trim_title(&source_node);
    if target.is_empty() {
        return;
    }
    if let Some(namespace) = node
        .children()
        .find(|child| child.kind() == "namespace_export")
        && let Some(name) = namespace
            .children()
            .find(|child| child.kind() == "identifier")
            .map(|child| child.text().to_string())
    {
        reexports.push(ReExport {
            line,
            end_line,
            exported_name: name,
            source_name: "*".to_owned(),
            target,
            is_wildcard: true,
        });
        return;
    }
    if let Some(clause) = node
        .children()
        .find(|child| child.kind() == "export_clause")
    {
        for specifier in clause
            .children()
            .filter(|child| child.kind() == "export_specifier")
        {
            let name = specifier
                .field("name")
                .or_else(|| {
                    specifier
                        .children()
                        .find(|child| !matches!(child.kind().as_ref(), "type" | "as"))
                })
                .map(|child| child.text().to_string());
            let Some(source_name) = name else {
                continue;
            };
            let alias = specifier
                .field("alias")
                .map(|child| child.text().to_string());
            let exported_name = alias.unwrap_or_else(|| source_name.clone());
            reexports.push(ReExport {
                line,
                end_line,
                exported_name,
                source_name,
                target: target.clone(),
                is_wildcard: false,
            });
        }
        return;
    }
    if node
        .children()
        .any(|child| child.kind() == "*" || child.text() == "*")
    {
        reexports.push(ReExport {
            line,
            end_line,
            exported_name: "*".to_owned(),
            source_name: "*".to_owned(),
            target,
            is_wildcard: true,
        });
    }
}

fn collect_tree_facts(
    top: &SyntaxNode<'_>,
    table: &LanguageTable,
    is_package_init: bool,
    facts: &mut FileFacts,
) -> NameLines {
    let mut name_lines = NameLines::new();
    let mut pending = vec![(top.clone(), false, false)];
    while let Some((node, is_in_import, is_in_member_body)) = pending.pop() {
        let kind = node.kind();
        let line = node.start_pos().line();
        let end_line = node.end_pos().line();
        if kinds::is_masked(&kind) {
            if kinds::is_string(&kind) {
                for text in kinds::list_path_tokens(&node.text()) {
                    facts.links.push(Link {
                        line,
                        end_line,
                        kind: LinkKind::StringPath,
                        targets: vec![text.clone()],
                        text,
                    });
                }
            }
            continue;
        }
        let starts_import = !is_in_import && is_import_node(&node, &kind);
        if starts_import {
            let text = read_text_without_comments(&node);
            let depth = node
                .ancestors()
                .filter(|ancestor| ancestor.kind() == INLINE_MODULE_KIND)
                .count();
            facts.links.push(Link {
                line,
                end_line,
                kind: LinkKind::Import,
                targets: targets::read_import_targets(table.import_syntax, &text, depth),
                text: text.clone(),
            });
            match table.import_syntax {
                ImportSyntax::RustUse
                    if kind == "use_declaration"
                        && node
                            .children()
                            .any(|child| child.kind() == "visibility_modifier") =>
                {
                    facts
                        .reexports
                        .extend(targets::read_rust_reexports(&text, depth, line, end_line));
                }
                ImportSyntax::Quoted if kind == "export_statement" => {
                    collect_script_reexports(&node, line, end_line, &mut facts.reexports);
                }
                ImportSyntax::PythonImport
                    if is_package_init
                        && matches!(
                            kind.as_ref(),
                            "import_from_statement" | "import_statement"
                        ) =>
                {
                    facts
                        .reexports
                        .extend(targets::read_python_reexports(&text, line, end_line));
                }
                _ => {}
            }
        }
        if table.definition_kinds.contains(&kind.as_ref())
            && let Some(name) = node.field("name")
        {
            facts.definitions.push(Definition {
                line,
                name: name.text().to_string(),
                kind: kind.to_string(),
                scope: if is_in_member_body {
                    DefinitionScope::Member
                } else {
                    DefinitionScope::TopLevel
                },
            });
        }
        if node.is_leaf() && kinds::is_code_name(&kind) {
            facts.code_names.push(NameAt {
                line,
                name: node.text().to_string(),
            });
        }
        let name_line = node.field("name").map(|name| name.start_pos().line());
        if let Some(name_line) = name_line {
            let range = node.range();
            name_lines.insert((range.start, range.end), name_line);
        }
        if let Some(name) = table
            .test_names
            .iter()
            .find_map(|rule| find_test_name(&node, &kind, *rule))
        {
            facts.tests.push(NameAt {
                line: name_line.unwrap_or(line),
                name,
            });
        }
        let starts_member_body = table.member_body_kinds.contains(&kind.as_ref());
        pending.extend(node.children().map(|child| {
            (
                child,
                is_in_import || starts_import,
                is_in_member_body || starts_member_body,
            )
        }));
    }
    name_lines
}

fn read_name(node: &SyntaxNode<'_>) -> Option<String> {
    node.field("name").map(|name| name.text().to_string())
}

fn read_marker_name(text: &str) -> &str {
    let inner = text.trim_start_matches(['#', '!', '[', '@']).trim_start();
    let path = inner
        .split(|c: char| c == '(' || c == ']' || c.is_whitespace())
        .next()
        .unwrap_or_default();
    path.rsplit([':', '.']).next().unwrap_or_default()
}

fn list_markers<'tree>(node: &SyntaxNode<'tree>, marker_kinds: &[&str]) -> Vec<SyntaxNode<'tree>> {
    let mut markers = Vec::new();
    let mut previous = node.prev();
    while let Some(sibling) = previous {
        let kind = sibling.kind();
        if marker_kinds.contains(&kind.as_ref()) {
            markers.push(sibling.clone());
        } else if !kinds::is_comment(&kind) {
            break;
        }
        previous = sibling.prev();
    }
    for child in node.children().filter(|child| child.kind() != BODY_KIND) {
        if marker_kinds.contains(&child.kind().as_ref()) {
            markers.push(child.clone());
        }
        markers.extend(
            child
                .children()
                .filter(|grandchild| marker_kinds.contains(&grandchild.kind().as_ref())),
        );
    }
    markers
}

fn trim_title(title: &SyntaxNode<'_>) -> String {
    title
        .text()
        .trim_matches(|c: char| c == '"' || c == '\'' || c == '`')
        .to_string()
}

fn read_call_title(node: &SyntaxNode<'_>) -> Option<String> {
    let arguments = node
        .field("arguments")
        .or_else(|| node.children().find(|child| child.kind() == "arguments"))?;
    let title = arguments
        .children()
        .find(|argument| kinds::is_string(&argument.kind()))?;
    Some(trim_title(&title))
}
fn find_test_name(node: &SyntaxNode<'_>, kind: &str, rule: TestNameRule) -> Option<String> {
    match rule {
        TestNameRule::MarkedFunction {
            function_kinds,
            marker_kinds,
            marker_names,
            marker_suffixes,
        } => {
            if !function_kinds.contains(&kind) {
                return None;
            }
            let is_marked = list_markers(node, marker_kinds).iter().any(|marker| {
                let text = marker.text();
                let name = read_marker_name(&text);
                marker_names.contains(&name)
                    || marker_suffixes.iter().any(|suffix| name.ends_with(suffix))
            });
            if is_marked { read_name(node) } else { None }
        }
        TestNameRule::PrefixedFunction {
            function_kinds,
            prefix,
        } => {
            if !function_kinds.contains(&kind) {
                return None;
            }
            read_name(node).filter(|name| name.starts_with(prefix))
        }
        TestNameRule::TitledCall {
            call_kinds,
            callees,
            modifiers,
            table_modifier,
        } => {
            if !call_kinds.contains(&kind) {
                return None;
            }
            let callee = node.field("function").or_else(|| node.child(0))?;
            let callee_text = if call_kinds.contains(&callee.kind().as_ref()) {
                let table = callee.field("function").or_else(|| callee.child(0))?;
                let text = table.text().to_string();
                let modifier = table_modifier?;
                text.strip_suffix(modifier)?.strip_suffix('.')?.to_owned()
            } else {
                callee.text().to_string()
            };
            let mut parts = callee_text.split('.');
            let base = parts.next().unwrap_or_default();
            if !callees.contains(&base) || !parts.all(|part| modifiers.contains(&part)) {
                return None;
            }
            read_call_title(node)
        }
        TestNameRule::SubtestCall {
            call_kinds,
            callee_suffix,
            function_kinds,
            function_prefix,
        } => {
            if !call_kinds.contains(&kind) {
                return None;
            }
            let callee = node.field("function").or_else(|| node.child(0))?;
            let is_in_test = node.ancestors().any(|ancestor| {
                function_kinds.contains(&ancestor.kind().as_ref())
                    && read_name(&ancestor).is_some_and(|name| name.starts_with(function_prefix))
            });
            if callee.text().ends_with(callee_suffix) && is_in_test {
                read_call_title(node)
            } else {
                None
            }
        }
    }
}
