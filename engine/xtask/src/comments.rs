use std::path::{Path, PathBuf};

use anyhow::{Context as _, ensure};

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Comment {
    pub(crate) line: usize,
    pub(crate) text: String,
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn starts_with(chars: &[char], at: usize, text: &str) -> bool {
    text.chars()
        .enumerate()
        .all(|(offset, c)| chars.get(at + offset) == Some(&c))
}

fn raw_string_end(chars: &[char], at: usize) -> Option<usize> {
    let after_prefix = ["br", "cr", "r"]
        .iter()
        .find(|prefix| starts_with(chars, at, prefix))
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

pub(crate) fn find(source: &str) -> Vec<Comment> {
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
        if starts_with(&chars, i, "//") {
            let end = chars[i..]
                .iter()
                .position(|c| *c == '\n')
                .map_or(chars.len(), |offset| i + offset);
            found.push(Comment {
                line,
                text: chars[i..end].iter().collect(),
            });
            i = end;
        } else if starts_with(&chars, i, "/*") {
            let mut depth = 1;
            let mut end = i + 2;
            while end < chars.len() && depth > 0 {
                if starts_with(&chars, end, "/*") {
                    depth += 1;
                    end += 2;
                } else if starts_with(&chars, end, "*/") {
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
            && let Some(end) = raw_string_end(&chars, i)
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

fn rust_files(folder: &Path, files: &mut Vec<PathBuf>) -> anyhow::Result<()> {
    let entries =
        std::fs::read_dir(folder).with_context(|| format!("cannot read {}", folder.display()))?;
    for entry in entries {
        let path = entry?.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|name| name == "target") {
                continue;
            }
            rust_files(&path, files)?;
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
    Ok(())
}

pub(crate) fn check(folders: &[PathBuf]) -> anyhow::Result<()> {
    let mut files = Vec::new();
    for folder in folders {
        rust_files(folder, &mut files)?;
    }
    files.sort();
    let mut report = Vec::new();
    for file in &files {
        let source = std::fs::read_to_string(file)
            .with_context(|| format!("cannot read {}", file.display()))?;
        for comment in find(&source) {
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
    println!("no comments in {} Rust files", files.len());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(source: &str) -> Vec<usize> {
        find(source).iter().map(|comment| comment.line).collect()
    }

    #[test]
    fn code_without_comments_passes() {
        let source = "fn url() -> &'static str {\n    let c = '/';\n    let q = '\\'';\n    let raw = r#\"// \"not\" a comment\"#;\n    \"https://example.com /* text */\"\n}\n";
        assert_eq!(lines(source), Vec::<usize>::new());
    }

    #[test]
    fn every_kind_of_comment_is_found() {
        let source = "//! crate\n/// item\nfn a() {} // trailing\n/* block\n /* nested */ */\nfn b<'a>(x: &'a str) {}\n// last";
        assert_eq!(lines(source), vec![1, 2, 3, 4, 7]);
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
