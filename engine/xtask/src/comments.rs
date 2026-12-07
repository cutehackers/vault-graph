use std::path::{Path, PathBuf};

use anyhow::{Context as _, ensure};

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Comment {
    pub(crate) line: usize,
    pub(crate) text: String,
}

pub(crate) fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn has_text_at(chars: &[char], at: usize, text: &str) -> bool {
    text.chars()
        .enumerate()
        .all(|(offset, c)| chars.get(at + offset) == Some(&c))
}

pub(crate) fn find_raw_string_end(chars: &[char], at: usize) -> Option<usize> {
    let after_prefix = ["br", "cr", "r"]
        .iter()
        .find(|prefix| has_text_at(chars, at, prefix))
        .map(|prefix| at + prefix.len())?;
    let hashes = chars[after_prefix..]
        .iter()
        .take_while(|c| **c == '#')
        .count();
    let open = after_prefix + hashes;
    if chars.get(open) != Some(&'"') {
        return None;
    }
    let mut i = open + 1;
    while i < chars.len() {
        if chars[i] == '"'
            && chars[i + 1..]
                .iter()
                .take(hashes)
                .filter(|c| **c == '#')
                .count()
                == hashes
        {
            return Some(i + 1 + hashes);
        }
        i += 1;
    }
    Some(chars.len())
}

pub(crate) fn find_comments(source: &str) -> Vec<Comment> {
    let chars: Vec<char> = source.chars().collect();
    let mut found = Vec::new();
    let mut line = 1;
    let mut i = 0;
    let advance = |from: usize, to: usize, line: &mut usize| {
        *line += chars[from..to.min(chars.len())]
            .iter()
            .filter(|c| **c == '\n')
            .count();
        to
    };
    while i < chars.len() {
        let c = chars[i];
        if has_text_at(&chars, i, "//") {
            let end = chars[i..]
                .iter()
                .position(|c| *c == '\n')
                .map_or(chars.len(), |offset| i + offset);
            found.push(Comment {
                line,
                text: chars[i..end].iter().collect(),
            });
            i = end;
        } else if has_text_at(&chars, i, "/*") {
            let mut depth = 1;
            let mut end = i + 2;
            while end < chars.len() && depth > 0 {
                if has_text_at(&chars, end, "/*") {
                    depth += 1;
                    end += 2;
                } else if has_text_at(&chars, end, "*/") {
                    depth -= 1;
                    end += 2;
                } else {
                    end += 1;
                }
            }
            found.push(Comment {
                line,
                text: chars[i..end.min(chars.len())].iter().take(60).collect(),
            });
            i = advance(i, end, &mut line);
        } else if c == '"' {
            let mut end = i + 1;
            while end < chars.len() && chars[end] != '"' {
                end += if chars[end] == '\\' { 2 } else { 1 };
            }
            i = advance(i, end + 1, &mut line);
        } else if matches!(c, 'r' | 'b' | 'c')
            && (i == 0 || !is_ident(chars[i - 1]))
            && let Some(end) = find_raw_string_end(&chars, i)
        {
            i = advance(i, end, &mut line);
        } else if c == '\'' {
            if chars.get(i + 1) == Some(&'\\') {
                let end = chars[(i + 3).min(chars.len())..]
                    .iter()
                    .position(|c| *c == '\'')
                    .map_or(chars.len(), |offset| i + 3 + offset + 1);
                i = advance(i, end, &mut line);
            } else if chars.get(i + 2) == Some(&'\'') {
                i = advance(i, i + 3, &mut line);
            } else {
                i += 1;
            }
        } else {
            if c == '\n' {
                line += 1;
            }
            i += 1;
        }
    }
    found
}

fn count_line_at(chars: &[char], at: usize) -> usize {
    1 + chars[..at.min(chars.len())]
        .iter()
        .filter(|c| **c == '\n')
        .count()
}

fn make_comment_at(chars: &[char], from: usize, to: usize) -> Comment {
    Comment {
        line: count_line_at(chars, from),
        text: chars[from..to.min(chars.len())].iter().take(60).collect(),
    }
}

fn end_of(chars: &[char], from: usize, closing: &str) -> usize {
    (from..chars.len())
        .find(|at| has_text_at(chars, *at, closing))
        .map_or(chars.len(), |at| at + closing.chars().count())
}

fn find_between(source: &str, opening: &str, closing: &str) -> Vec<Comment> {
    let chars: Vec<char> = source.chars().collect();
    let mut found = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if has_text_at(&chars, i, opening) {
            let end = end_of(&chars, i, closing);
            found.push(make_comment_at(&chars, i, end));
            i = end;
        } else {
            i += 1;
        }
    }
    found
}

const WORDS_BEFORE_A_PATTERN: [&str; 7] =
    ["return", "typeof", "case", "in", "of", "delete", "void"];

fn is_pattern_start(last: Option<char>, word: &str) -> bool {
    match last {
        None => true,
        Some(c) if "(,=:[!&|?{};+-*%<>~^".contains(c) => true,
        Some(_) => WORDS_BEFORE_A_PATTERN.contains(&word),
    }
}

pub(crate) fn find_quoted_end(chars: &[char], from: usize, quote: char) -> usize {
    let mut end = from + 1;
    while end < chars.len() && chars[end] != quote {
        end += if chars[end] == '\\' { 2 } else { 1 };
    }
    end + 1
}

fn find_pattern_end(chars: &[char], from: usize) -> usize {
    let mut end = from + 1;
    let mut in_class = false;
    while end < chars.len() {
        match chars[end] {
            '\\' => end += 1,
            '[' => in_class = true,
            ']' => in_class = false,
            '/' if !in_class => return end + 1,
            _ => {}
        }
        end += 1;
    }
    end
}

fn find_template_piece_end(chars: &[char], from: usize) -> (usize, bool) {
    let mut end = from + 1;
    while end < chars.len() {
        if chars[end] == '\\' {
            end += 2;
        } else if chars[end] == '`' {
            return (end + 1, false);
        } else if has_text_at(chars, end, "${") {
            return (end + 2, true);
        } else {
            end += 1;
        }
    }
    (end, false)
}

pub(crate) fn find_in_script(source: &str) -> Vec<Comment> {
    let chars: Vec<char> = source.chars().collect();
    let mut found = Vec::new();
    let mut open_braces: Vec<usize> = Vec::new();
    let mut last: Option<char> = None;
    let mut word = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if has_text_at(&chars, i, "//") {
            let end = end_of(&chars, i, "\n") - 1;
            found.push(make_comment_at(&chars, i, end));
            i = end.max(i + 2);
        } else if has_text_at(&chars, i, "/*") {
            let end = end_of(&chars, i + 2, "*/");
            found.push(make_comment_at(&chars, i, end));
            i = end;
        } else if c == '"' || c == '\'' {
            i = find_quoted_end(&chars, i, c);
            last = Some(c);
            word.clear();
        } else if c == '`' || (c == '}' && open_braces.last() == Some(&0)) {
            if c == '}' {
                open_braces.pop();
            }
            let (end, opens_code) = find_template_piece_end(&chars, i);
            if opens_code {
                open_braces.push(0);
            }
            i = end;
            last = Some(if opens_code { '(' } else { '`' });
            word.clear();
        } else if c == '/' && is_pattern_start(last, &word) {
            i = find_pattern_end(&chars, i);
            last = Some(')');
            word.clear();
        } else {
            if let Some(depth) = open_braces.last_mut() {
                if c == '{' {
                    *depth += 1;
                } else if c == '}' {
                    *depth = depth.saturating_sub(1);
                }
            }
            if !c.is_whitespace() {
                let continues = i > 0 && (is_ident(chars[i - 1]) || chars[i - 1] == '$');
                if is_ident(c) || c == '$' {
                    if !continues {
                        word.clear();
                    }
                    word.push(c);
                } else {
                    word.clear();
                }
                last = Some(c);
            }
            i += 1;
        }
    }
    found
}

fn find_in_file(path: &Path, source: &str) -> Option<Vec<Comment>> {
    match path.extension()?.to_str()? {
        "rs" => Some(find_comments(source)),
        "js" => Some(find_in_script(source)),
        "css" => Some(find_between(source, "/*", "*/")),
        "html" => Some(find_between(source, "<!--", "-->")),
        _ => None,
    }
}

pub(crate) fn collect_code_files(folder: &Path, files: &mut Vec<PathBuf>) -> anyhow::Result<()> {
    let entries =
        std::fs::read_dir(folder).with_context(|| format!("cannot read {}", folder.display()))?;
    for entry in entries {
        let path = entry?.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|name| name == "target") {
                continue;
            }
            collect_code_files(&path, files)?;
        } else if find_in_file(&path, "").is_some() {
            files.push(path);
        }
    }
    Ok(())
}

pub(crate) fn check(folders: &[PathBuf]) -> anyhow::Result<()> {
    let mut files = Vec::new();
    for folder in folders {
        collect_code_files(folder, &mut files)?;
    }
    files.sort();
    let mut report = Vec::new();
    for file in &files {
        let source = std::fs::read_to_string(file)
            .with_context(|| format!("cannot read {}", file.display()))?;
        for comment in find_in_file(file, &source).unwrap_or_default() {
            report.push(format!(
                "{}:{}: {}",
                file.display(),
                comment.line,
                comment.text
            ));
        }
    }
    ensure!(
        report.is_empty(),
        "the code has {} comment(s). Code carries no comments: rename, or write it in ARCHITECTURE.md or a decision record.\n{}",
        report.len(),
        report.join("\n")
    );
    println!("no comments in {} code files", files.len());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list_lines(source: &str) -> Vec<usize> {
        find_comments(source)
            .iter()
            .map(|comment| comment.line)
            .collect()
    }

    #[test]
    fn code_without_comments_passes() {
        let source = "fn url() -> &'static str {\n    let c = '/';\n    let q = '\\'';\n    let raw = r#\"// \"not\" a comment\"#;\n    \"https://example.com /* text */\"\n}\n";
        assert_eq!(list_lines(source), Vec::<usize>::new());
    }

    #[test]
    fn every_kind_of_comment_is_found() {
        let source = "//! crate\n/// item\nfn a() {} // trailing\n/* block\n /* nested */ */\nfn b<'a>(x: &'a str) {}\n// last";
        assert_eq!(list_lines(source), vec![1, 2, 3, 4, 7]);
    }

    #[test]
    fn viewer_code_without_comments_passes() {
        let script = "const url = \"http://a/b\";\nconst half = a / 2; const b = c / d;\nconst pattern = /\\/\\/[/*]/g;\nconst text = `a // ${x ? `/* ${y} */` : \"//\"} b`;\nif (ok) return /\\s*\\/\\/x/.test(s);\n";
        assert_eq!(find_in_script(script), Vec::new());
        assert_eq!(find_between("a { color: red; }", "/*", "*/"), Vec::new());
        assert_eq!(find_between("<p>a</p>", "<!--", "-->"), Vec::new());
    }

    #[test]
    fn a_comment_in_the_viewer_code_is_found() {
        let script = "const a = 1; // why\n/* block\n */\nconst b = `x`; // after a template\n";
        let found: Vec<usize> = find_in_script(script).iter().map(|c| c.line).collect();
        assert_eq!(found, vec![1, 2, 4]);
        assert_eq!(find_between("a {}\n/* note */\n", "/*", "*/")[0].line, 2);
        assert_eq!(find_between("<p>\n<!-- note -->", "<!--", "-->")[0].line, 2);
    }

    #[test]
    fn one_comment_line_in_a_viewer_file_fails_the_check() {
        let folder =
            std::env::temp_dir().join(format!("vg-viewer-comments-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("viewer")).unwrap();
        let file = folder.join("viewer/app.js");
        std::fs::write(&file, "const a = 1;\n").unwrap();
        assert!(check(std::slice::from_ref(&folder)).is_ok());
        std::fs::write(&file, "const a = 1;\n// why\n").unwrap();
        let error = check(std::slice::from_ref(&folder))
            .unwrap_err()
            .to_string();
        std::fs::remove_dir_all(&folder).ok();
        assert!(error.contains("app.js:2: // why"), "{error}");
    }

    #[test]
    fn one_comment_line_in_a_folder_fails_the_check() {
        let folder = std::env::temp_dir().join(format!("vg-comments-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("src")).unwrap();
        let file = folder.join("src/lib.rs");
        std::fs::write(&file, "fn a() {}\n").unwrap();
        assert!(check(std::slice::from_ref(&folder)).is_ok());
        std::fs::write(&file, "fn a() {}\n// why\n").unwrap();
        let error = check(std::slice::from_ref(&folder))
            .unwrap_err()
            .to_string();
        std::fs::remove_dir_all(&folder).ok();
        assert!(error.contains("lib.rs:2: // why"), "{error}");
    }
}
