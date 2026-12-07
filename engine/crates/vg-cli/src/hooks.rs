use std::io::Read as _;
use std::path::Path;

use anyhow::Context as _;
use serde::Deserialize;
use serde_json::json;
use vg_model::ToolCall;
use vg_store::{PromptRecord, now};
use vg_verify::lookup;

use crate::commands::check_and_log;
use crate::rules::describe;
use crate::{HookKind, project};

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

pub(crate) fn run(kind: HookKind, explicit: Option<&Path>) -> anyhow::Result<()> {
    let mut text = String::new();
    std::io::stdin()
        .read_to_string(&mut text)
        .context("cannot read the hook input")?;
    // Input the engine cannot read is nothing the user can repair, so it is
    // only noted on standard error.
    let input: HookInput = match serde_json::from_str(&text) {
        Ok(input) => input,
        Err(err) => {
            eprintln!("vg hook: the hook input is not valid JSON: {err}");
            return Ok(());
        }
    };
    let store = project::open(explicit, input.cwd.as_deref().map(Path::new))?;
    if !store.exists() {
        return Ok(());
    }
    let output = match kind {
        HookKind::Prompt => prompt(&store, &input)?,
        HookKind::PreTool => pre_tool(&store, input)?,
        HookKind::Stop => stop(&store, &input)?,
    };
    if let Some(output) = output {
        println!("{output}");
    }
    Ok(())
}

/// What a hook prints when the engine itself failed, for example because an
/// original file is not valid Turtle. The hook still exits with 0, so Claude
/// is never blocked by a broken engine. The user sees the message, and on a
/// prompt Claude is told that nothing is being checked.
pub(crate) fn problem_output(kind: HookKind, error: &str) -> String {
    let message = format!(
        "[vg] The check did not run, so nothing is being blocked: {error}. Run `vg doctor` in the project folder."
    );
    match kind {
        HookKind::Prompt => json!({
            "systemMessage": message,
            "hookSpecificOutput": {
                "hookEventName": "UserPromptSubmit",
                "additionalContext": format!("{message} Tell the user about this."),
            }
        }),
        HookKind::PreTool | HookKind::Stop => json!({ "systemMessage": message }),
    }
    .to_string()
}

/// Records the prompt, then tells Claude what the ontology knows about it.
fn prompt(store: &vg_store::Store, input: &HookInput) -> anyhow::Result<Option<String>> {
    store.record_prompt(&PromptRecord {
        at: now(),
        session_id: input.session_id.clone(),
        prompt: input.prompt.clone(),
    })?;
    let found = lookup(&store.load()?, &input.prompt);
    let pending = store.proposals()?.len();
    if found.is_empty() && pending == 0 {
        return Ok(None);
    }
    let mut out = String::from("[vg] Project ontology for this prompt:");
    for concept in &found.concepts {
        out.push_str(&format!("\n- concept: {}", concept.label));
        if !concept.aliases.is_empty() {
            out.push_str(&format!(" (also: {})", concept.aliases.join(", ")));
        }
    }
    for rule in &found.rules {
        out.push_str(&format!("\n- rule: {}", rule.statement));
    }
    for fact in &found.facts {
        out.push_str(&format!("\n- fact: {}", fact.statement));
    }
    if pending > 0 {
        out.push_str(&format!(
            "\n- {pending} proposal(s) wait for the user's approval. Use the vg_review tool to list them."
        ));
    }
    Ok(Some(out))
}

/// Asks the verify layer for a verdict. Emits JSON only when the call is denied.
fn pre_tool(store: &vg_store::Store, input: HookInput) -> anyhow::Result<Option<String>> {
    let call = ToolCall {
        tool: input.tool_name,
        input: input.tool_input,
    };
    let verdict = check_and_log(store, Some(input.session_id), call)?;
    Ok(verdict.reason().map(|reason| {
        json!({
            "hookSpecificOutput": {
                "hookEventName": "PreToolUse",
                "permissionDecision": "deny",
                "permissionDecisionReason": reason,
            }
        })
        .to_string()
    }))
}

/// Sends Claude back once when there are proposals the user has not heard about.
fn stop(store: &vg_store::Store, input: &HookInput) -> anyhow::Result<Option<String>> {
    if input.stop_hook_active {
        return Ok(None);
    }
    let fresh = vg_build::announce_pending(store)?;
    if fresh.is_empty() {
        return Ok(None);
    }
    let mut reason = String::from(
        "[vg] These proposals wait for the user's approval. Show them to the user and ask for one answer. \
After the user answers, call vg_review with action approve or reject.",
    );
    for proposal in &fresh {
        reason.push('\n');
        reason.push_str(&describe(proposal));
    }
    Ok(Some(
        json!({ "decision": "block", "reason": reason }).to_string(),
    ))
}
