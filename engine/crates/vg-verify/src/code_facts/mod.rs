mod ast_grep;
mod cache;
mod digest;
mod kinds;
mod targets;

mod lang {
    pub(super) mod dart;
    pub(super) mod go;
    pub(super) mod java;
    pub(super) mod js;
    pub(super) mod python;
    pub(super) mod rust;
    pub(super) mod ts;
    pub(super) mod yaml;
}

use std::path::Path;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use ast_grep::AstGrepReader;
pub(crate) use ast_grep::hash_canonical_text;
pub use cache::{CacheStats, CodeFactsSnapshot, SnapshotCodeReader};
pub use digest::compute_sha256;

#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub enum DefinitionScope {
    #[default]
    TopLevel,
    Member,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Definition {
    pub line: usize,
    pub end_line: usize,
    pub name: String,
    pub kind: String,
    pub scope: DefinitionScope,
    pub has_assertion: bool,
    pub body_hash: u64,
    pub called_names: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct TestFact {
    pub line: usize,
    pub end_line: usize,
    pub name: String,
    pub is_skipped: bool,
    pub has_assertion: bool,
    pub statement_count: usize,
    pub called_names: Vec<String>,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum LinkKind {
    Import,
    StringPath,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Link {
    pub line: usize,
    pub end_line: usize,
    pub kind: LinkKind,
    pub text: String,
    pub targets: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct NameAt {
    pub line: usize,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ReExport {
    pub line: usize,
    pub end_line: usize,
    pub exported_name: String,
    pub source_name: String,
    pub target: String,
    pub is_wildcard: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileFacts {
    pub definitions: Vec<Definition>,
    pub links: Vec<Link>,
    pub reexports: Vec<ReExport>,
    pub code_names: Vec<NameAt>,
    pub tests: Vec<TestFact>,
    pub has_syntax_error: bool,
}

impl FileFacts {
    fn sort(&mut self) {
        self.definitions.sort();
        self.definitions.dedup();
        self.links.sort();
        self.links.dedup();
        self.reexports.sort();
        self.reexports.dedup();
        self.code_names.sort();
        self.code_names.dedup();
        self.tests.sort();
        self.tests.dedup();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LanguageSupport {
    Compiled(&'static str),
    NotCompiled(&'static str),
    Unknown,
}

#[derive(Debug, Error)]
pub enum CodeReadError {
    #[error("{path} is {language}, which this build does not read")]
    NotCompiled {
        path: String,
        language: &'static str,
    },
    #[error("{path} has an extension that no reader knows")]
    UnknownLanguage { path: String },
    #[error("cannot parse {path} as {language}: {message}")]
    Parse {
        path: String,
        language: &'static str,
        message: String,
    },
}

#[derive(Debug, Error)]
pub enum OutlineRulesError {
    #[error("cannot read an outline rule of ast-grep: {0}")]
    Rule(String),
    #[error("ast-grep in this build has no parser for {0}")]
    Parser(&'static str),
    #[error("no outline rule of ast-grep was read for {0}")]
    Missing(&'static str),
}

pub trait CodeReader {
    fn find_language(&self, path: &Path) -> LanguageSupport;
    fn read_facts(&self, path: &Path, source: &str) -> Result<FileFacts, CodeReadError>;
    fn read_snippet_facts(&self, path: &Path, snippet: &str) -> Result<FileFacts, CodeReadError> {
        self.read_facts(path, snippet)
    }
}

impl<R: CodeReader + ?Sized> CodeReader for &R {
    fn find_language(&self, path: &Path) -> LanguageSupport {
        (**self).find_language(path)
    }

    fn read_facts(&self, path: &Path, source: &str) -> Result<FileFacts, CodeReadError> {
        (**self).read_facts(path, source)
    }

    fn read_snippet_facts(&self, path: &Path, snippet: &str) -> Result<FileFacts, CodeReadError> {
        (**self).read_snippet_facts(path, snippet)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestNameRule {
    MarkedFunction {
        function_kinds: &'static [&'static str],
        marker_kinds: &'static [&'static str],
        marker_names: &'static [&'static str],
        marker_suffixes: &'static [&'static str],
    },
    PrefixedFunction {
        function_kinds: &'static [&'static str],
        prefix: &'static str,
    },
    TitledCall {
        call_kinds: &'static [&'static str],
        callees: &'static [&'static str],
        modifiers: &'static [&'static str],
        skip_modifiers: &'static [&'static str],
        table_modifier: Option<&'static str>,
    },
    SubtestCall {
        call_kinds: &'static [&'static str],
        callee_suffix: &'static str,
        function_kinds: &'static [&'static str],
        function_prefix: &'static str,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportSyntax {
    RustUse,
    Quoted,
    PythonImport,
    JavaImport,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LanguageTable {
    pub name: &'static str,
    pub extensions: &'static [&'static str],
    pub is_compiled: bool,
    pub has_outline_rules: bool,
    pub definition_kinds: &'static [&'static str],
    pub member_body_kinds: &'static [&'static str],
    pub test_names: &'static [TestNameRule],
    pub import_syntax: ImportSyntax,
}

const LANGUAGE_TABLES: &[&LanguageTable] = &[
    &lang::rust::RUST,
    &lang::ts::TYPESCRIPT,
    &lang::ts::TSX,
    &lang::js::JAVASCRIPT,
    &lang::python::PYTHON,
    &lang::go::GO,
    &lang::java::JAVA,
    &lang::yaml::YAML,
    &lang::dart::DART,
];

const LANGUAGES_NOT_BUILT: &[(&str, &[&str])] = &[
    ("Kotlin", &["kt", "kts", "ktm"]),
    ("Swift", &["swift"]),
    ("C#", &["cs"]),
    ("C", &["c", "h"]),
    ("C++", &["cc", "cpp", "cxx", "hpp", "hh"]),
    ("Ruby", &["rb"]),
    ("PHP", &["php"]),
    ("Scala", &["scala"]),
];

fn read_extension(path: &Path) -> Option<&str> {
    path.extension().and_then(|extension| extension.to_str())
}

fn find_language_table(path: &Path) -> Option<&'static LanguageTable> {
    let extension = read_extension(path)?;
    LANGUAGE_TABLES
        .iter()
        .copied()
        .find(|table| table.extensions.contains(&extension))
}

fn find_language_support(path: &Path) -> LanguageSupport {
    if let Some(table) = find_language_table(path) {
        return if table.is_compiled {
            LanguageSupport::Compiled(table.name)
        } else {
            LanguageSupport::NotCompiled(table.name)
        };
    }
    read_extension(path)
        .and_then(|extension| {
            LANGUAGES_NOT_BUILT
                .iter()
                .find(|(_, extensions)| extensions.contains(&extension))
        })
        .map_or(LanguageSupport::Unknown, |(name, _)| {
            LanguageSupport::NotCompiled(name)
        })
}
