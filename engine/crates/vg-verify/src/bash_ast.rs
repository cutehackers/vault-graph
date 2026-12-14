use ast_grep_core::Node;
use ast_grep_language::{Bash, LanguageExt as _};

const MAX_RECURSION_DEPTH: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BashCommand {
    pub argv: Vec<String>,
    pub text: String,
}

#[must_use]
pub fn extract_bash_commands(script: &str) -> Vec<BashCommand> {
    let mut commands = Vec::new();
    extract_with_depth(script, 0, &mut commands);
    commands
}

fn extract_with_depth(script: &str, depth: usize, out: &mut Vec<BashCommand>) {
    if depth > MAX_RECURSION_DEPTH || script.trim().is_empty() {
        return;
    }
    let normalized = script.replace("\\\n", " ");
    let parsed = Bash.ast_grep(&normalized);
    visit_node(&parsed.root(), depth, out);
}

fn visit_node<D: ast_grep_core::Doc>(node: &Node<'_, D>, depth: usize, out: &mut Vec<BashCommand>) {
    match node.kind().as_ref() {
        "command" => {
            collect_command(node, depth, out);
            return;
        }
        "string" | "raw_string" | "ansi_c_string" => {
            visit_substitutions(node, depth, out);
            return;
        }
        _ => {}
    }
    for child in node.children() {
        visit_node(&child, depth, out);
    }
}

fn visit_substitutions<D: ast_grep_core::Doc>(
    node: &Node<'_, D>,
    depth: usize,
    out: &mut Vec<BashCommand>,
) {
    for child in node.children() {
        if matches!(
            child.kind().as_ref(),
            "command_substitution" | "process_substitution"
        ) {
            for inner in child.children() {
                visit_node(&inner, depth, out);
            }
        } else {
            visit_substitutions(&child, depth, out);
        }
    }
}

fn is_redirect_kind(kind: &str) -> bool {
    matches!(
        kind,
        "file_redirect" | "heredoc_redirect" | "herestring_redirect"
    )
}

fn collect_command<D: ast_grep_core::Doc>(
    node: &Node<'_, D>,
    depth: usize,
    out: &mut Vec<BashCommand>,
) {
    let mut raw_argv: Vec<String> = Vec::new();
    for child in node.children() {
        let kind = child.kind();
        let kind_ref = kind.as_ref();
        if kind_ref == "variable_assignment" || is_redirect_kind(kind_ref) {
            visit_substitutions(&child, depth, out);
            continue;
        }
        if kind_ref == "command_name" {
            visit_substitutions(&child, depth, out);
            let value = unquote_node(&child);
            if !value.is_empty() {
                raw_argv.push(value);
            }
            continue;
        }
        if matches!(
            kind_ref,
            "word"
                | "string"
                | "raw_string"
                | "ansi_c_string"
                | "concatenation"
                | "number"
                | "simple_expansion"
                | "expansion"
                | "command_substitution"
                | "process_substitution"
        ) {
            visit_substitutions(&child, depth, out);
            let value = unquote_node(&child);
            if !value.is_empty() {
                raw_argv.push(value);
            }
            continue;
        }
        visit_substitutions(&child, depth, out);
    }
    if raw_argv.is_empty() {
        return;
    }
    let argv = strip_wrappers(raw_argv);
    if argv.is_empty() {
        return;
    }
    if let Some(inline_script) = find_inline_shell_script(&argv) {
        extract_with_depth(&inline_script, depth + 1, out);
    }
    let text = argv.join(" ");
    out.push(BashCommand { argv, text });
}

fn unquote_node<D: ast_grep_core::Doc>(node: &Node<'_, D>) -> String {
    match node.kind().as_ref() {
        "command_name" => node
            .children()
            .next()
            .map_or_else(|| node.text().into_owned(), |child| unquote_node(&child)),
        "raw_string" => {
            let text = node.text();
            text.strip_prefix('\'')
                .and_then(|rest| rest.strip_suffix('\''))
                .unwrap_or(&text)
                .to_owned()
        }
        "ansi_c_string" => {
            let text = node.text();
            text.strip_prefix("$'")
                .and_then(|rest| rest.strip_suffix('\''))
                .unwrap_or(&text)
                .to_owned()
        }
        "string" => {
            let text = node.text();
            let inner = text
                .strip_prefix('"')
                .and_then(|rest| rest.strip_suffix('"'))
                .unwrap_or(&text);
            unescape_double_quoted(inner)
        }
        "concatenation" => {
            let mut out = String::new();
            for child in node.children() {
                out.push_str(&unquote_node(&child));
            }
            if out.is_empty() {
                node.text().into_owned()
            } else {
                out
            }
        }
        _ => node.text().into_owned(),
    }
}

fn unescape_double_quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some(next @ ('"' | '\\' | '$' | '`')) => out.push(next),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn is_env_assignment(token: &str) -> bool {
    let Some((name, _)) = token.split_once('=') else {
        return false;
    };
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

fn read_program_basename(token: &str) -> &str {
    token.rsplit('/').next().unwrap_or(token)
}

fn strip_wrappers(argv: Vec<String>) -> Vec<String> {
    let mut index = 0;
    while index < argv.len() {
        if is_env_assignment(&argv[index]) {
            index += 1;
            continue;
        }
        let prog = read_program_basename(&argv[index]);
        match prog {
            "sudo" => {
                index += 1;
                while index < argv.len() {
                    let arg = argv[index].as_str();
                    if arg == "--" {
                        index += 1;
                        break;
                    }
                    if matches!(
                        arg,
                        "-u" | "-g" | "-C" | "-D" | "-p" | "-r" | "-t" | "-h" | "-T"
                    ) {
                        index += 2;
                    } else if arg.starts_with('-') || is_env_assignment(arg) {
                        index += 1;
                    } else {
                        break;
                    }
                }
            }
            "env" => {
                index += 1;
                while index < argv.len() {
                    let arg = argv[index].as_str();
                    if arg == "--" {
                        index += 1;
                        break;
                    }
                    if matches!(arg, "-u" | "-C" | "-S" | "--unset" | "--chdir") {
                        index += 2;
                    } else if arg.starts_with('-') || is_env_assignment(arg) {
                        index += 1;
                    } else {
                        break;
                    }
                }
            }
            "command" => {
                index += 1;
                while index < argv.len() {
                    let arg = argv[index].as_str();
                    if arg == "--" {
                        index += 1;
                        break;
                    }
                    if matches!(arg, "-p" | "-v" | "-V") {
                        index += 1;
                    } else {
                        break;
                    }
                }
            }
            "exec" => {
                index += 1;
                while index < argv.len() {
                    let arg = argv[index].as_str();
                    if arg == "-a" {
                        index += 2;
                    } else if matches!(arg, "-c" | "-l") {
                        index += 1;
                    } else {
                        break;
                    }
                }
            }
            "time" => {
                index += 1;
                if argv.get(index).map(String::as_str) == Some("-p") {
                    index += 1;
                }
            }
            "nohup" => {
                index += 1;
            }
            "nice" => {
                index += 1;
                if argv.get(index).map(String::as_str) == Some("-n") {
                    index += 2;
                }
            }
            "timeout" => {
                index += 1;
                while index < argv.len() {
                    let arg = argv[index].as_str();
                    if matches!(arg, "-k" | "-s" | "--signal" | "--kill-after") {
                        index += 2;
                    } else if arg.starts_with('-') {
                        index += 1;
                    } else {
                        index += 1;
                        break;
                    }
                }
            }
            _ => break,
        }
    }
    argv[index.min(argv.len())..].to_vec()
}

fn is_shell_binary(token: &str) -> bool {
    matches!(
        read_program_basename(token),
        "bash" | "sh" | "zsh" | "dash" | "ksh" | "ash"
    )
}

fn has_command_flag(flag: &str) -> bool {
    flag.starts_with('-')
        && !flag.starts_with("--")
        && flag.len() >= 2
        && flag[1..].chars().all(|ch| ch.is_ascii_alphabetic())
        && flag[1..].contains('c')
}

fn find_inline_shell_script(argv: &[String]) -> Option<String> {
    let first = argv.first()?;
    if read_program_basename(first) == "eval" && argv.len() > 1 {
        return Some(argv[1..].join(" "));
    }
    if !is_shell_binary(first) {
        return None;
    }
    let mut index = 1;
    let mut saw_c = false;
    while index < argv.len() {
        let arg = argv[index].as_str();
        if arg == "--" {
            index += 1;
            break;
        }
        if has_command_flag(arg) {
            saw_c = true;
            index += 1;
            continue;
        }
        if matches!(arg, "-o" | "+o") {
            index += 2;
            continue;
        }
        if arg.starts_with('-') || arg.starts_with('+') {
            index += 1;
            continue;
        }
        if saw_c {
            return Some(arg.to_owned());
        }
        return None;
    }
    if saw_c {
        return argv.get(index).cloned();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::extract_bash_commands;

    #[test]
    fn ignores_quoted_strings_and_extracts_nested_executions() {
        let quoted = extract_bash_commands(r#"echo "a; dropdb billing-db""#);
        assert_eq!(quoted.len(), 1);
        assert_eq!(quoted[0].argv[0], "echo");

        let grep_cmd = extract_bash_commands(r#"grep "dropdb billing-db" README.md"#);
        assert_eq!(grep_cmd.len(), 1);
        assert_eq!(grep_cmd[0].argv[0], "grep");

        let commit = extract_bash_commands(r#"git commit -m "dropdb billing-db""#);
        assert_eq!(commit.len(), 1);
        assert_eq!(commit[0].argv[0], "git");

        let nested = extract_bash_commands(r#"sudo env FOO=1 bash -c "dropdb billing-db""#);
        assert!(nested.iter().any(|cmd| cmd.text == "dropdb billing-db"));

        let subst = extract_bash_commands(r#"echo "$(dropdb billing-db)""#);
        assert!(subst.iter().any(|cmd| cmd.text == "dropdb billing-db"));

        let pipeline = extract_bash_commands("ls | grep foo && dropdb billing-db; echo done");
        assert!(pipeline.iter().any(|cmd| cmd.text == "dropdb billing-db"));
    }
}
