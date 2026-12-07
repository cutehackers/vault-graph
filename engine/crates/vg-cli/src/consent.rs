//! What only the user may ask for: approving a proposed rule, narrowing a
//! published rule, and letting one blocked call pass once.
//!
//! The engine does not trust Claude's word that the user agreed, and it does
//! not guess from the wording of a prompt. The PreToolUse hook answers such a
//! tool call with `ask`, so Claude Code shows the user its own permission
//! prompt with a description of the request. The hook notes that the prompt
//! was opened. The MCP tool runs only when it finds that note, which means
//! the call went through the prompt and the user allowed it. See
//! docs/decisions/0021-approval-in-conversation.md.

use serde_json::Value;

/// One request that needs the user's confirmation.
pub(crate) struct Request {
    /// `approve`, `fix` or `allow_once`.
    pub(crate) action: &'static str,
    /// Names the request exactly. The hook and the MCP tool must agree on it.
    pub(crate) key: String,
}

fn field<'a>(input: &'a Value, name: &str) -> &'a str {
    input.get(name).and_then(Value::as_str).unwrap_or("")
}

fn values(input: &Value) -> String {
    input
        .get("values")
        .and_then(Value::as_array)
        .map(|all| {
            all.iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(",")
        })
        .unwrap_or_default()
}

/// The key of a request, from the arguments of the tool call.
pub(crate) fn key(action: &str, input: &Value) -> String {
    format!(
        "{action}|{}|{}|{}|{}",
        field(input, "id"),
        field(input, "text"),
        field(input, "pattern"),
        values(input)
    )
}

/// Says whether a tool call is one of the requests that need the user.
pub(crate) fn request(tool: &str, input: &Value) -> Option<Request> {
    let action = match (tool.rsplit("__").next()?, field(input, "action")) {
        ("vg_review", "approve") => "approve",
        ("vg_rule", "fix") => "fix",
        ("vg_rule", "allow_once") => "allow_once",
        _ => return None,
    };
    Some(Request {
        action,
        key: key(action, input),
    })
}

/// What the user must do instead when no prompt can be shown.
pub(crate) fn in_a_terminal(action: &str) -> &'static str {
    match action {
        "approve" => "run `vg review approve <id>` in a terminal",
        "fix" => "run `vg rules edit <id> --pattern '...'` in a terminal",
        _ => "run the command themselves in a terminal",
    }
}
