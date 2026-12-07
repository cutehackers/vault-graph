use std::path::{Path, PathBuf};

use anyhow::{Context as _, ensure};

use crate::comments::{collect_code_files, find_quoted_end, find_raw_string_end, is_ident};

const BANNED_SUFFIXES: [&str; 6] = ["manager", "helper", "util", "utils", "data", "info"];
const BANNED_ABBREVIATIONS: [&str; 2] = ["cfg", "ctx"];

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct BadName {
    pub(crate) line: usize,
    pub(crate) name: String,
    pub(crate) reason: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Language {
    Rust,
    Script,
}

fn split_into_words(name: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    let mut word = String::new();
    let chars: Vec<char> = name.chars().collect();
    for (at, c) in chars.iter().enumerate() {
        let starts_a_word = c.is_uppercase()
            && at > 0
            && (chars[at - 1].is_lowercase()
                || chars.get(at + 1).is_some_and(|next| next.is_lowercase()));
        if (*c == '_' || starts_a_word) && !word.is_empty() {
            words.push(std::mem::take(&mut word));
        }
        if *c != '_' {
            word.extend(c.to_lowercase());
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

pub(crate) fn find_reason(name: &str) -> Option<String> {
    let words = split_into_words(name);
    if let Some(short) = words
        .iter()
        .find(|word| BANNED_ABBREVIATIONS.contains(&word.as_str()))
    {
        return Some(format!("`{short}` is an abbreviation"));
    }
    let last = words.last()?;
    (words.len() > 1 && BANNED_SUFFIXES.contains(&last.as_str()))
        .then(|| format!("the suffix `{last}` says nothing"))
}

fn find_attribute_end(chars: &[char], from: usize) -> usize {
    let mut depth = 0usize;
    let mut at = from;
    while at < chars.len() {
        match chars[at] {
            '[' => depth += 1,
            ']' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return at + 1;
                }
            }
            '"' => at = find_quoted_end(chars, at, '"') - 1,
            _ => {}
        }
        at += 1;
    }
    at
}

fn skip_text(chars: &[char], at: usize, language: Language) -> Option<usize> {
    let c = chars[at];
    let follows_a_name = at > 0 && is_ident(chars[at - 1]);
    match language {
        Language::Rust if c == '#' && matches!(chars.get(at + 1), Some('[' | '!')) => {
            Some(find_attribute_end(chars, at))
        }
        Language::Rust if matches!(c, 'r' | 'b' | 'c') && !follows_a_name => {
            find_raw_string_end(chars, at)
        }
        Language::Rust if c == '\'' => match (chars.get(at + 1), chars.get(at + 2)) {
            (Some('\\'), _) => Some(find_quoted_end(chars, at, '\'')),
            (_, Some('\'')) => Some(at + 3),
            _ => None,
        },
        Language::Script if c == '\'' || c == '`' => Some(find_quoted_end(chars, at, c)),
        _ if c == '"' => Some(find_quoted_end(chars, at, '"')),
        _ => None,
    }
}

pub(crate) fn find_bad_names(source: &str, language: Language) -> Vec<BadName> {
    let chars: Vec<char> = source.chars().collect();
    let mut found: Vec<BadName> = Vec::new();
    let mut line = 1;
    let mut at = 0;
    while at < chars.len() {
        if let Some(end) = skip_text(&chars, at, language) {
            let end = end.min(chars.len()).max(at + 1);
            line += chars[at..end].iter().filter(|c| **c == '\n').count();
            at = end;
        } else if is_ident(chars[at]) || chars[at] == '$' {
            let end = (at..chars.len())
                .find(|end| !is_ident(chars[*end]) && chars[*end] != '$')
                .unwrap_or(chars.len());
            let name: String = chars[at..end].iter().collect();
            let is_rust_macro = language == Language::Rust && chars.get(end) == Some(&'!');
            if let Some(reason) = find_reason(&name)
                && !is_rust_macro
                && !found.iter().any(|bad| bad.name == name)
            {
                found.push(BadName { line, name, reason });
            }
            at = end;
        } else {
            if chars[at] == '\n' {
                line += 1;
            }
            at += 1;
        }
    }
    found
}

fn find_language(path: &Path) -> Option<Language> {
    match path.extension()?.to_str()? {
        "rs" => Some(Language::Rust),
        "js" => Some(Language::Script),
        _ => None,
    }
}

pub(crate) fn check(folders: &[PathBuf]) -> anyhow::Result<()> {
    let mut files = Vec::new();
    for folder in folders {
        collect_code_files(folder, &mut files)?;
    }
    files.sort();
    let mut report = Vec::new();
    let mut checked = 0;
    for file in &files {
        let Some(language) = find_language(file) else {
            continue;
        };
        checked += 1;
        let source = std::fs::read_to_string(file)
            .with_context(|| format!("cannot read {}", file.display()))?;
        for bad in find_bad_names(&source, language) {
            report.push(format!(
                "{}:{}: {}: {}",
                file.display(),
                bad.line,
                bad.name,
                bad.reason
            ));
        }
    }
    ensure!(
        report.is_empty(),
        "{} name(s) break the rules in the Names section of ARCHITECTURE.md. Name the thing for what it is or does.\n{}",
        report.len(),
        report.join("\n")
    );
    println!("no banned suffix or abbreviation in the names of {checked} code files");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list_names(source: &str, language: Language) -> Vec<String> {
        find_bad_names(source, language)
            .into_iter()
            .map(|bad| bad.name)
            .collect()
    }

    #[test]
    fn names_that_say_what_the_thing_is_pass() {
        let source = "#[cfg(test)]\n#![cfg_attr(test, allow(x))]\nconst DEBUG: bool = cfg!(debug_assertions);\nstruct StoredTerm;\nfn read_config(database: &str, information: u8) -> Metadata {\n    let data = r#\"RuleInfo ctx\"#;\n    let info = \"clientInfo\";\n    let c = 'x';\n}\n";
        assert_eq!(list_names(source, Language::Rust), Vec::<String>::new());
        let script =
            "const input = `${a} tableData`; const text = 'ctx'; event.dataset.v = \"pageInfo\";";
        assert_eq!(list_names(script, Language::Script), Vec::<String>::new());
    }

    #[test]
    fn every_banned_suffix_and_abbreviation_is_found() {
        let source = "struct RuleInfo;\nstruct SessionManager;\nfn path_helper() {}\nmod string_utils {}\nlet page_data = 1;\nlet cfg = 2;\nlet lookup_ctx = 3;\nstruct HTTPUtil;\n";
        assert_eq!(
            list_names(source, Language::Rust),
            vec![
                "RuleInfo",
                "SessionManager",
                "path_helper",
                "string_utils",
                "page_data",
                "cfg",
                "lookup_ctx",
                "HTTPUtil"
            ]
        );
        assert_eq!(
            list_names("const drawCtx = 1; let nodeData;", Language::Script),
            vec!["drawCtx", "nodeData"]
        );
    }

    #[test]
    fn one_banned_suffix_in_a_folder_fails_the_check() {
        let folder = std::env::temp_dir().join(format!("vg-names-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("src")).unwrap();
        let file = folder.join("src/lib.rs");
        std::fs::write(&file, "pub struct StoredRule;\n").unwrap();
        assert!(check(std::slice::from_ref(&folder)).is_ok());
        std::fs::write(&file, "pub struct StoredRule;\npub struct RuleInfo;\n").unwrap();
        let error = check(std::slice::from_ref(&folder))
            .unwrap_err()
            .to_string();
        std::fs::remove_dir_all(&folder).ok();
        assert!(
            error.contains("lib.rs:2: RuleInfo: the suffix `info` says nothing"),
            "{error}"
        );
    }
}
