use std::io::Read as _;
use std::path::Path;

use serde::Deserialize;
use serde_json::json;
use vg_model::{ToolCall, Verdict};
use vg_store::{ChangeRecord, PromptRecord, Store, now};
use vg_verify::lookup;

use crate::commands::check_and_log;
use crate::rules::describe;
use crate::{HookKind, project};

/// Most rules and facts the prompt hook tells Claude about.
const MAX_ITEMS: usize = 5;
/// Longest text, in characters, the prompt hook adds to Claude's context.
const MAX_CHARS: usize = 1200;
/// Most proposals the Stop hook spells out.
const MAX_PROPOSALS: usize = 5;

/// The fields of the hook input the engine reads. Claude Code sends more.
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

/// Sessions that did not write for this long lose their prompt records.
const SESSION_DAYS: u64 = 30;

/// Runs one hook. Never fails: a hook must not stop Claude Code.
///
/// When the engine itself cannot work, for example because an original file
/// is broken, the user is told once per session and nothing is blocked.
pub(crate) fn run(kind: HookKind, explicit: Option<&Path>) {
    // A defect in the engine must look like any other failure of a hook: one
    // notice, and Claude Code goes on.
    if std::panic::catch_unwind(|| run_checked(kind, explicit)).is_err() {
        println!(
            "{}",
            problem_output(kind, "the engine hit a defect, see the terminal output")
        );
    }
}

fn run_checked(kind: HookKind, explicit: Option<&Path>) {
    let mut text = String::new();
    if let Err(err) = std::io::stdin().read_to_string(&mut text) {
        eprintln!("vg hook: cannot read the hook input: {err}");
        return;
    }
    // Input the engine cannot read is nothing the user can repair, so it is
    // only noted on standard error.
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
    if !store.exists() {
        return;
    }
    let session = input.session_id.clone();
    let result = match kind {
        HookKind::SessionStart => session_start(&store),
        HookKind::Prompt => prompt(&store, &input),
        HookKind::PreTool => pre_tool(&store, input),
        HookKind::Stop => stop(&store, &input),
    };
    match result {
        Ok(Some(output)) => println!("{output}"),
        Ok(None) => {}
        Err(err) => {
            eprintln!("vg hook: {err:#}");
            // Say it once per session. When even the marker cannot be
            // written, say it anyway: silence would hide that nothing is checked.
            if store.mark_once(&session, "problem").unwrap_or(true) {
                println!("{}", problem_output(kind, &format!("{err:#}")));
            }
        }
    }
}

/// What a hook prints when the engine itself failed. The user sees the
/// message, and Claude is told that nothing is being checked.
fn problem_output(kind: HookKind, error: &str) -> String {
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

/// Reads the ontology once when a session starts, so a broken or too new
/// ontology is reported before the first tool call. Silent when all is well.
fn session_start(store: &Store) -> anyhow::Result<Option<String>> {
    let _ = store.prune_sessions(std::time::Duration::from_secs(SESSION_DAYS * 24 * 60 * 60));
    store.load()?;
    Ok(None)
}

/// Records the prompt. Tells Claude about rules and facts that relate to it,
/// and stays silent when there are none.
fn prompt(store: &Store, input: &HookInput) -> anyhow::Result<Option<String>> {
    store.record_prompt(&PromptRecord {
        at: now(),
        session_id: input.session_id.clone(),
        prompt: input.prompt.clone(),
    })?;
    let found = lookup(&store.load()?, &input.prompt);
    if found.rules.is_empty() && found.facts.is_empty() {
        return Ok(None);
    }
    let mut out = String::from("[vg] Project rules that relate to this prompt:");
    for rule in found.rules.iter().take(MAX_ITEMS) {
        out.push_str(&format!("\n- rule: {}", rule.statement));
        if let Some(alternative) = &rule.alternative {
            out.push_str(&format!(" Instead: {alternative}"));
        }
    }
    for fact in found.facts.iter().take(MAX_ITEMS) {
        out.push_str(&format!("\n- fact: {}", fact.statement));
    }
    let left =
        found.rules.len().saturating_sub(MAX_ITEMS) + found.facts.len().saturating_sub(MAX_ITEMS);
    if left > 0 {
        out.push_str(&format!(
            "\n- and {left} more. Use the vg_lookup tool to see them."
        ));
    }
    if out.chars().count() > MAX_CHARS {
        out = out.chars().take(MAX_CHARS).collect();
        out.push('…');
    }
    Ok(Some(out))
}

/// Asks the verify layer for a verdict. Emits JSON only when the call is denied.
/// The answer of the PreToolUse hook as Claude Code reads it.
fn decision(kind: &str, reason: &str) -> String {
    json!({
        "hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "permissionDecision": kind,
            "permissionDecisionReason": reason,
        }
    })
    .to_string()
}

fn pre_tool(store: &Store, input: HookInput) -> anyhow::Result<Option<String>> {
    let call = ToolCall {
        tool: input.tool_name,
        input: input.tool_input,
    };
    let verdict = check_and_log(store, Some(input.session_id), call.clone())?;
    let Some(reason) = verdict.reason() else {
        return Ok(None);
    };
    // The user may have allowed exactly this call once.
    if let Some(fields) = call.input.as_object() {
        for text in fields.values().filter_map(serde_json::Value::as_str) {
            // When the allowance cannot be read, the call stays blocked.
            if store.take_allowance(&call.tool, text).unwrap_or(false) {
                let rules = match &verdict {
                    Verdict::Deny { violations } => violations
                        .iter()
                        .filter_map(|v| v.rule.as_ref().map(ToString::to_string))
                        .collect::<Vec<_>>()
                        .join(","),
                    Verdict::Allow => String::new(),
                };
                // The allowance is used up, so the call passes even when
                // this cannot be written down.
                if let Err(err) = store.log_change(&ChangeRecord {
                    at: now(),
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
    Ok(Some(decision("deny", &reason)))
}

/// Sends Claude back to ask about the review queue, at most once per session.
fn stop(store: &Store, input: &HookInput) -> anyhow::Result<Option<String>> {
    if input.stop_hook_active {
        return Ok(None);
    }
    let pending = vg_build::pending_to_ask(store, &input.session_id)?;
    if pending.is_empty() {
        return Ok(None);
    }
    let mut reason = format!(
        "[vg] {} proposed rule(s) wait for the user's decision. Show them in a few lines and ask once: approve, reject, or later. \
The vg_review tool tests, edits, approves and rejects them. If the user says later or does not answer, drop the subject. \
You will not be asked again in this session.",
        pending.len()
    );
    for proposal in pending.iter().take(MAX_PROPOSALS) {
        reason.push('\n');
        reason.push_str(&describe(proposal));
    }
    if pending.len() > MAX_PROPOSALS {
        reason.push_str(&format!(
            "\nand {} more. List them with vg_review.",
            pending.len() - MAX_PROPOSALS
        ));
    }
    Ok(Some(
        json!({ "decision": "block", "reason": reason }).to_string(),
    ))
}
