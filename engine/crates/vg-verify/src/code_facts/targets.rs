use super::ImportSyntax;

const RUST_SEPARATOR: &str = "::";
const RUST_SELF: &str = "self";
const RUST_SUPER: &str = "super";
const QUOTES: &[char] = &['"', '\'', '`'];

pub(super) fn read_import_targets(syntax: ImportSyntax, text: &str, depth: usize) -> Vec<String> {
    let mut targets = match syntax {
        ImportSyntax::RustUse => read_rust_targets(text, depth),
        ImportSyntax::Quoted => read_quoted_targets(text),
        ImportSyntax::PythonImport => read_python_targets(text),
        ImportSyntax::JavaImport => read_java_targets(text),
        ImportSyntax::None => Vec::new(),
    };
    targets.retain(|target| !target.is_empty());
    targets.dedup();
    targets
}

fn is_word(token: &str) -> bool {
    token.chars().all(|c| c.is_alphanumeric() || c == '_')
}

fn split_rust_tokens(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut tokens = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        let c = chars[at];
        if c.is_alphanumeric() || c == '_' {
            let start = at;
            while at < chars.len() && (chars[at].is_alphanumeric() || chars[at] == '_') {
                at += 1;
            }
            tokens.push(chars[start..at].iter().collect());
            continue;
        }
        if c == ':' && chars.get(at + 1) == Some(&':') {
            tokens.push(RUST_SEPARATOR.to_owned());
            at += 2;
            continue;
        }
        if matches!(c, '{' | '}' | ',' | '*' | ';') {
            tokens.push(c.to_string());
        }
        at += 1;
    }
    tokens
}

struct RustTree<'t> {
    tokens: &'t [String],
    at: usize,
    paths: Vec<Vec<String>>,
}

impl RustTree<'_> {
    fn peek(&self) -> Option<&str> {
        self.tokens.get(self.at).map(String::as_str)
    }

    fn read_group(&mut self, prefix: &[String]) {
        loop {
            self.read_tree(prefix);
            match self.peek() {
                Some(",") => {
                    self.at += 1;
                    if self.peek() == Some("}") {
                        self.at += 1;
                        return;
                    }
                }
                Some("}") => {
                    self.at += 1;
                    return;
                }
                _ => return,
            }
        }
    }

    fn read_tree(&mut self, prefix: &[String]) {
        let mut path = prefix.to_vec();
        loop {
            match self.peek() {
                Some(RUST_SEPARATOR) => {
                    self.at += 1;
                    if path.is_empty() {
                        path.push(String::new());
                    }
                }
                Some("{") => {
                    self.at += 1;
                    self.read_group(&path);
                    return;
                }
                Some("*") => {
                    self.at += 1;
                    path.push("*".to_owned());
                    break;
                }
                Some("as") => {
                    self.at += 2;
                    break;
                }
                Some(word) if is_word(word) => {
                    let is_group_self =
                        word == RUST_SELF && path.len() == prefix.len() && !prefix.is_empty();
                    if !is_group_self {
                        path.push(word.to_owned());
                    }
                    self.at += 1;
                }
                _ => break,
            }
        }
        if !path.is_empty() {
            self.paths.push(path);
        }
    }
}

fn leave_inline_modules(path: Vec<String>, depth: usize) -> Vec<String> {
    if depth == 0 {
        return path;
    }
    let supers = path.iter().take_while(|part| *part == RUST_SUPER).count();
    if supers == 0 {
        return path;
    }
    let rest = path[supers..].to_vec();
    let mut moved = if supers > depth {
        vec![RUST_SUPER.to_owned(); supers - depth]
    } else {
        vec![RUST_SELF.to_owned()]
    };
    moved.extend(rest);
    moved
}

fn read_rust_targets(text: &str, depth: usize) -> Vec<String> {
    let tokens = split_rust_tokens(text);
    let Some(start) = tokens
        .iter()
        .position(|token| token == "use" || token == "extern")
    else {
        return Vec::new();
    };
    if tokens[start] == "extern" {
        return tokens
            .iter()
            .skip(start + 2)
            .find(|token| is_word(token))
            .map(|name| vec![name.clone()])
            .unwrap_or_default();
    }
    let mut tree = RustTree {
        tokens: &tokens,
        at: start + 1,
        paths: Vec::new(),
    };
    tree.read_tree(&[]);
    tree.paths
        .into_iter()
        .map(|path| leave_inline_modules(path, depth).join(RUST_SEPARATOR))
        .collect()
}

fn read_quoted_targets(text: &str) -> Vec<String> {
    let mut targets = Vec::new();
    let mut open: Option<(char, usize)> = None;
    for (at, c) in text.char_indices() {
        match open {
            None if QUOTES.contains(&c) => open = Some((c, at + c.len_utf8())),
            Some((quote, start)) if c == quote => {
                targets.push(text[start..at].to_owned());
                open = None;
            }
            _ => {}
        }
    }
    targets
}

fn read_first_word(text: &str) -> &str {
    text.split_whitespace().next().unwrap_or_default()
}

fn read_python_targets(text: &str) -> Vec<String> {
    let flat = text.replace(['(', ')', '\\'], " ");
    let flat = flat.trim();
    if let Some(rest) = flat.strip_prefix("from ") {
        let Some((module, names)) = rest.split_once(" import ") else {
            return Vec::new();
        };
        let module = module.trim();
        let names: Vec<&str> = names.split(',').map(read_first_word).collect();
        if names.contains(&"*") {
            return vec![module.to_owned()];
        }
        return names
            .into_iter()
            .filter(|name| !name.is_empty())
            .map(|name| {
                if module.chars().all(|c| c == '.') {
                    format!("{module}{name}")
                } else {
                    format!("{module}.{name}")
                }
            })
            .collect();
    }
    flat.strip_prefix("import ")
        .map(|rest| {
            rest.split(',')
                .map(|part| read_first_word(part).to_owned())
                .collect()
        })
        .unwrap_or_default()
}

fn read_java_targets(text: &str) -> Vec<String> {
    text.split_whitespace()
        .filter(|word| *word != "import" && *word != "static")
        .map(|word| word.trim_end_matches(';').to_owned())
        .find(|word| !word.is_empty())
        .into_iter()
        .collect()
}
