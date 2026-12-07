use std::io::Read as _;
use std::path::Path;

use serde::Deserialize;
use serde_json::json;
use vg_model::{ToolCall, Verdict};
use vg_store::{ChangeRecord, PromptRecord, Store, read_clock};
use vg_verify::{look_up_for_a_path, look_up_for_a_prompt};

use crate::commands::check_and_log;
use crate::rules::describe;
use crate::{HookKind, project};

const MAX_ITEMS: usize = 5;
const MAX_CHARS: usize = 1200;
const MAX_SENTENCE_CHARS: usize = 120;
const MAX_PROPOSALS: usize = 5;
const MAX_CONFLICTS: usize = 2;

#[derive(Debug, Deserialize)]
struct HookInput {
    #[serde(default)]
    session_id: String,
    #[serde(default)]
    cwd: Option<String>,
    #[serde(default)]
    prompt: String,
    #[serde(default)]
    tool_name: String,
    #[serde(default)]
    tool_input: serde_json::Value,
    #[serde(default)]
    stop_hook_active: bool,
}

const SESSION_DAYS: u64 = 30;

pub(crate) fn run(kind: HookKind, explicit: Option<&Path>) {
    if std::panic::catch_unwind(|| run_checked(kind, explicit)).is_err() {
        println!(
            "{}",
            format_problem(kind, "the engine hit a defect, see the terminal output")
        );
    }
}

fn run_checked(kind: HookKind, explicit: Option<&Path>) {
    let mut text = String::new();
    if let Err(err) = std::io::stdin().read_to_string(&mut text) {
        eprintln!("vg hook: cannot read the hook input: {err}");
        return;
    }
    let mut input: HookInput = match serde_json::from_str(&text) {
        Ok(input) => input,
        Err(err) => {
            eprintln!("vg hook: the hook input is not valid JSON: {err}");
            return;
        }
    };
    if input.session_id.is_empty() {
        input.session_id = "unknown".into();
    }
    let Ok(store) = project::open(explicit, input.cwd.as_deref().map(Path::new)) else {
        return;
    };
    if !store.has_ontology() {
        return;
    }
    let session = input.session_id.clone();
    let result = match kind {
        HookKind::SessionStart => handle_session_start(&store),
        HookKind::Prompt => handle_prompt(&store, &input),
        HookKind::PreTool => handle_pre_tool(&store, input),
        HookKind::Stop => handle_stop(&store, &input),
    };
    match result {
        Ok(Some(output)) => println!("{output}"),
        Ok(None) => {}
        Err(err) => {
            eprintln!("vg hook: {err:#}");
            if store.mark_once(&session, "problem").unwrap_or(true) {
                println!("{}", format_problem(kind, &format!("{err:#}")));
            }
        }
    }
}

fn format_problem(kind: HookKind, error: &str) -> String {
    let message = format!(
        "[vg] The check did not run, so nothing is being blocked: {error}. Run `vg doctor` in the project folder."
    );
    let event = match kind {
        HookKind::SessionStart => Some("SessionStart"),
        HookKind::Prompt => Some("UserPromptSubmit"),
        HookKind::PreTool | HookKind::Stop => None,
    };
    match event {
        Some(event) => json!({
            "systemMessage": message,
            "hookSpecificOutput": {
                "hookEventName": event,
                "additionalContext": format!("{message} Tell the user about this."),
            }
        }),
        None => json!({ "systemMessage": message }),
    }
    .to_string()
}

fn handle_session_start(store: &Store) -> anyhow::Result<Option<String>> {
    let _ = store.prune_sessions(std::time::Duration::from_secs(SESSION_DAYS * 24 * 60 * 60));
    store.load()?;
    if let Err(err) = vg_build::vault::sync(store) {
        eprintln!("vg hook: the Vault pages were not read: {err}");
    }
    Ok(None)
}

fn format_context(
    heading: &str,
    found: &vg_verify::Lookup,
    pages: &[&vg_model::VaultPage],
    conflicts: &[vg_build::Conflict],
) -> String {
    let mut out = String::from(heading);
    for rule in found.rules.iter().take(MAX_ITEMS) {
        out.push_str(&format!("\n- rule: {}", rule.statement));
        if let Some(alternative) = &rule.alternative {
            out.push_str(&format!(" Instead: {alternative}"));
        }
    }
    for fact in found.facts.iter().take(MAX_ITEMS) {
        out.push_str(&format!("\n- fact: {}", fact.statement));
        if !fact.evidence.quote.is_empty() && fact.evidence.quote != fact.statement {
            out.push_str(&format!(
                " (\"{}\", {})",
                shorten_sentence(&fact.evidence.quote),
                fact.evidence.source.label()
            ));
        }
    }
    for conflict in conflicts.iter().take(MAX_CONFLICTS) {
        out.push_str(&format!(
            "\n- two answers: {}. Ask the user which one holds before relying on either.",
            crate::graph::format_conflict(conflict)
        ));
    }
    for page in pages.iter().take(MAX_ITEMS) {
        out.push_str(&format!("\n- {}", crate::graph::format_page_line(page)));
    }
    let left = found.rules.len().saturating_sub(MAX_ITEMS)
        + found.facts.len().saturating_sub(MAX_ITEMS)
        + pages.len().saturating_sub(MAX_ITEMS);
    if left > 0 {
        out.push_str(&format!(
            "\n- and {left} more. Use the vg_lookup tool to see them."
        ));
    }
    if out.chars().count() > MAX_CHARS {
        out = out.chars().take(MAX_CHARS).collect();
        out.push('…');
    }
    out
}

fn shorten_sentence(sentence: &str) -> String {
    let joined = sentence.split_whitespace().collect::<Vec<_>>().join(" ");
    if joined.chars().count() <= MAX_SENTENCE_CHARS {
        return joined;
    }
    let mut cut: String = joined.chars().take(MAX_SENTENCE_CHARS).collect();
    cut.push('…');
    cut
}

fn handle_prompt(store: &Store, input: &HookInput) -> anyhow::Result<Option<String>> {
    store.record_prompt(&PromptRecord {
        at: read_clock(),
        session_id: input.session_id.clone(),
        prompt: input.prompt.clone(),
    })?;
    let pages = store.read_vault_pages().unwrap_or_default();
    let ontology = store.load()?;
    let found = look_up_for_a_prompt(&ontology, &pages, &input.prompt);
    let pages = crate::graph::load_current_pages(&found);
    if found.rules.is_empty() && found.facts.is_empty() && pages.is_empty() {
        return Ok(None);
    }
    let shown: Vec<vg_model::Fact> = found.facts.iter().take(MAX_ITEMS).cloned().collect();
    let conflicts = crate::graph::list_conflicts_about(store, &ontology, &shown);
    let out = format_context(
        "[vg] What the project knows that relates to this prompt:",
        &found,
        &pages,
        &conflicts,
    );
    Ok(Some(out))
}

fn format_decision(kind: &str, reason: &str) -> String {
    json!({
        "hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "permissionDecision": kind,
            "permissionDecisionReason": reason,
        }
    })
    .to_string()
}

const FILE_TOOLS: [&str; 5] = ["Read", "Edit", "Write", "MultiEdit", "NotebookEdit"];

fn tell_about_the_file(store: &Store, session_id: &str, call: &ToolCall) -> Option<String> {
    if !FILE_TOOLS.contains(&call.tool.as_str()) {
        return None;
    }
    let path = ["file_path", "notebook_path"]
        .iter()
        .find_map(|field| call.input.get(*field).and_then(serde_json::Value::as_str))?;
    let ontology = store.load().ok()?;
    if ontology.terms.is_empty() {
        return None;
    }
    let pages = store.read_vault_pages().unwrap_or_default();
    let found = look_up_for_a_path(&ontology, &pages, path);
    let pages = crate::graph::load_current_pages(&found);
    if found.rules.is_empty() && found.facts.is_empty() && pages.is_empty() {
        return None;
    }
    let names: Vec<&str> = found.terms.iter().map(|term| term.id.read_text()).collect();
    let key = format!("file-{}", vg_build::hash_content(&names.join("\n")));
    if !store.mark_once(session_id, &key).unwrap_or(false) {
        return None;
    }
    let shown: Vec<vg_model::Fact> = found.facts.iter().take(MAX_ITEMS).cloned().collect();
    let conflicts = crate::graph::list_conflicts_about(store, &ontology, &shown);
    let context = format_context(
        "[vg] What the project knows about this file:",
        &found,
        &pages,
        &conflicts,
    );
    Some(
        json!({
            "hookSpecificOutput": {
                "hookEventName": "PreToolUse",
                "additionalContext": context,
            }
        })
        .to_string(),
    )
}

fn handle_pre_tool(store: &Store, input: HookInput) -> anyhow::Result<Option<String>> {
    let call = ToolCall {
        tool: input.tool_name,
        input: input.tool_input,
    };
    let session_id = input.session_id.clone();
    let verdict = check_and_log(store, Some(input.session_id), call.clone())?;
    let Some(reason) = verdict.format_reason() else {
        return Ok(tell_about_the_file(store, &session_id, &call));
    };
    if let Some(fields) = call.input.as_object() {
        for text in fields.values().filter_map(serde_json::Value::as_str) {
            if store.take_allowance(&call.tool, text).unwrap_or(false) {
                let rules = match &verdict {
                    Verdict::Deny { violations } => violations
                        .iter()
                        .filter_map(|v| v.rule.as_ref().map(ToString::to_string))
                        .collect::<Vec<_>>()
                        .join(","),
                    Verdict::Allow => String::new(),
                };
                if let Err(err) = store.log_change(&ChangeRecord {
                    at: read_clock(),
                    event: "allowed_once".into(),
                    kind: "call".into(),
                    id: rules,
                    reason: text.to_owned(),
                }) {
                    eprintln!("vg hook: the allowance was not logged: {err}");
                }
                return Ok(None);
            }
        }
    }
    Ok(Some(format_decision("deny", &reason)))
}

fn handle_stop(store: &Store, input: &HookInput) -> anyhow::Result<Option<String>> {
    if input.stop_hook_active {
        return Ok(None);
    }
    let pending = vg_build::list_pending_to_ask(store, &input.session_id)?;
    if pending.is_empty() {
        return Ok(None);
    }
    let single: Vec<&vg_model::Proposal> = pending
        .iter()
        .filter(|proposal| !proposal.item.is_in_a_batch())
        .collect();
    let batch = vg_build::show_batch(store)?;
    let mut reason = String::from(
        "[vg] Proposals wait for the user's decision. Show them in a few lines and ask once. If the user says later or does not answer, drop the subject. You will not be asked again in this session.",
    );
    if !batch.is_empty() {
        reason.push_str(
            "\nShow this numbered list as it is. Approving all of it is the default, and the user names only the numbers that are wrong, for example \"approve, but not 3\". After the user answered, call vg_review with action approve_batch, `words` set to the user's own words and `except` set to the numbers the user named. Nothing in this list can block a tool call.\n",
        );
        reason.push_str(crate::graph::format_batch(&batch).trim_end());
    }
    if !single.is_empty() {
        reason.push_str(&format!(
            "\n{} proposed rule(s) or fact(s): approve, reject, or later. The vg_review tool tests, edits, approves and rejects them one by one.",
            single.len()
        ));
    }
    for proposal in single.iter().take(MAX_PROPOSALS) {
        reason.push('\n');
        reason.push_str(&describe(proposal));
    }
    if single.len() > MAX_PROPOSALS {
        reason.push_str(&format!(
            "\nand {} more. List them with vg_review.",
            single.len() - MAX_PROPOSALS
        ));
    }
    Ok(Some(
        json!({ "decision": "block", "reason": reason }).to_string(),
    ))
}
