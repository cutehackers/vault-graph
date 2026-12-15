use std::collections::BTreeSet;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::json;
use vg_model::{IndexedAcceptanceCriterion, ToolCall, Verdict};
use vg_store::{ChangeRecord, PromptRecord, StopMode, Store, read_clock};
use vg_verify::{QueryContext, QueryIntentItem, QueryResult, query_file_bundles, query_graph};

use crate::commands::check_and_log;
use crate::links::{RecordBranch, find_default_tip};
use crate::rules::describe;
use crate::tester::load_gate_section;
use crate::trace_status::{
    State, TRACE_STATUS, TraceStatus, TraceTip, read_status, read_tip, take_notice, write_status,
};
use crate::{HookKind, project};

const MAX_ITEMS: usize = 5;
const MAX_CHARS: usize = 1200;
const MAX_SENTENCE_CHARS: usize = 120;
const MAX_OPENED_BYTES: u64 = 1024 * 1024;
const MAX_PROPOSALS: usize = 5;
const MAX_CONFLICTS: usize = 2;
const MAX_REMINDERS: usize = 3;
const MAX_PROMPT_CHARS: usize = 200;
const RECENT_CALLS: usize = 200;
const NEW_LINKS_MARK: &str = "new-links";

const CORRECTION_STARTS: [&str; 14] = [
    "아니",
    "아냐",
    "아닌데",
    "틀렸",
    "그게 아니",
    "no,",
    "no.",
    "no ",
    "nope",
    "wrong",
    "that's wrong",
    "that is wrong",
    "not anymore",
    "actually",
];
const CORRECTION_WORDS: [&str; 7] = [
    "no longer",
    "not anymore",
    "is wrong",
    "is out of date",
    "더 이상",
    "이 아니라",
    "가 아니라",
];
const CONVENTION_WORDS: [&str; 10] = [
    "우리는",
    "우리 팀",
    "우리팀",
    "we use",
    "we always",
    "we never",
    "we don't use",
    "our team",
    "from now on",
    "앞으로는",
];
const RECORDING_TOOLS: [&str; 4] = ["vg_state", "vg_propose", "vg_rule", "vg_review"];

fn is_a_question(prompt: &str) -> bool {
    let text = prompt.trim();
    text.ends_with('?') || text.ends_with('？')
}

fn is_stating_a_correction(prompt: &str) -> bool {
    let text = prompt.trim().to_lowercase();
    !is_a_question(&text)
        && (CORRECTION_STARTS
            .iter()
            .any(|start| text.starts_with(start))
            || CORRECTION_WORDS.iter().any(|word| text.contains(word)))
}

fn is_stating_a_convention(prompt: &str) -> bool {
    let text = prompt.trim().to_lowercase();
    !is_a_question(&text) && CONVENTION_WORDS.iter().any(|word| text.contains(word))
}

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

#[derive(Debug, Default, Deserialize)]
struct CursorInput {
    #[serde(default)]
    conversation_id: String,
    #[serde(default)]
    session_id: String,
    #[serde(default)]
    cwd: Option<String>,
    #[serde(default)]
    workspace_roots: Vec<String>,
    #[serde(default)]
    prompt: String,
    #[serde(default)]
    tool_name: String,
    #[serde(default)]
    tool_input: serde_json::Value,
    #[serde(default)]
    loop_count: u64,
}

const CURSOR_MARK: &str = "cursor_version";
const CURSOR_SHELL: &str = "Shell";
const CLAUDE_SHELL: &str = "Bash";

#[derive(Debug, Clone, PartialEq, Eq)]
enum Answer {
    Context(String),
    FileContext(String),
    Deny(String),
    FollowUp(String),
    SystemNotice(String),
}

impl CursorInput {
    fn convert(self) -> HookInput {
        let session_id = if self.conversation_id.is_empty() {
            self.session_id
        } else {
            self.conversation_id
        };
        let tool_name = if self.tool_name == CURSOR_SHELL {
            CLAUDE_SHELL.to_owned()
        } else {
            self.tool_name
        };
        HookInput {
            session_id,
            cwd: self.cwd.or_else(|| self.workspace_roots.into_iter().next()),
            prompt: self.prompt,
            tool_name,
            tool_input: self.tool_input,
            stop_hook_active: self.loop_count > 0,
        }
    }
}

fn format_for_claude(answer: Answer) -> String {
    match answer {
        Answer::Context(text) => text,
        Answer::FileContext(text) => json!({
            "hookSpecificOutput": {
                "hookEventName": "PreToolUse",
                "additionalContext": text,
            }
        })
        .to_string(),
        Answer::Deny(reason) => format_decision("deny", &reason),
        Answer::FollowUp(reason) => json!({ "decision": "block", "reason": reason }).to_string(),
        Answer::SystemNotice(text) => json!({ "systemMessage": text }).to_string(),
    }
}

fn format_for_cursor(answer: Answer) -> String {
    match answer {
        Answer::Context(text) | Answer::FileContext(text) => json!({ "additional_context": text }),
        Answer::Deny(reason) => json!({
            "permission": "deny",
            "user_message": reason,
            "agent_message": reason,
        }),
        Answer::FollowUp(text) => json!({ "followup_message": text }),
        Answer::SystemNotice(_) => json!({}),
    }
    .to_string()
}

fn format_nothing_for_cursor(kind: HookKind) -> String {
    match kind {
        HookKind::PreTool => json!({ "permission": "allow" }),
        HookKind::Prompt => json!({ "continue": true }),
        HookKind::SessionStart | HookKind::PostTool | HookKind::Stop => json!({}),
    }
    .to_string()
}

pub(crate) fn run(kind: HookKind, cursor: bool, explicit: Option<&Path>) {
    let output =
        std::panic::catch_unwind(|| run_checked(kind, cursor, explicit)).unwrap_or_else(|_| {
            Some(format_problem(
                kind,
                cursor,
                "the engine hit a defect, see the terminal output",
            ))
        });
    match output {
        Some(output) => println!("{output}"),
        None if cursor => println!("{}", format_nothing_for_cursor(kind)),
        None => {}
    }
}

fn read_input(text: &str, cursor: bool) -> Option<HookInput> {
    let value: serde_json::Value = match serde_json::from_str(text) {
        Ok(value) => value,
        Err(err) => {
            eprintln!("vg hook: the hook input is not valid JSON: {err}");
            return None;
        }
    };
    if cursor {
        return serde_json::from_value::<CursorInput>(value)
            .map_err(|err| eprintln!("vg hook: the hook input of Cursor was not read: {err}"))
            .ok()
            .map(CursorInput::convert);
    }
    if value.get(CURSOR_MARK).is_some() {
        return None;
    }
    serde_json::from_value(value)
        .map_err(|err| eprintln!("vg hook: the hook input was not read: {err}"))
        .ok()
}

fn run_checked(kind: HookKind, cursor: bool, explicit: Option<&Path>) -> Option<String> {
    let mut text = String::new();
    if let Err(err) = std::io::stdin().read_to_string(&mut text) {
        eprintln!("vg hook: cannot read the hook input: {err}");
        return None;
    }
    let mut input = read_input(&text, cursor)?;
    if input.session_id.is_empty() {
        input.session_id = "unknown".into();
    }
    let store = project::open(explicit, input.cwd.as_deref().map(Path::new)).ok()?;
    if !store.has_ontology() {
        return None;
    }
    let session = input.session_id.clone();
    let result = match kind {
        HookKind::SessionStart => handle_session_start(&store),
        HookKind::Prompt => handle_prompt(&store, &input, !cursor),
        HookKind::PreTool => handle_pre_tool(&store, input, !cursor),
        HookKind::PostTool if cursor => Ok(handle_post_tool(&store, &input)),
        HookKind::PostTool => Ok(None),
        HookKind::Stop => handle_stop(&store, &input),
    };
    match result {
        Ok(Some(answer)) if cursor => Some(format_for_cursor(answer)),
        Ok(Some(answer)) => Some(format_for_claude(answer)),
        Ok(None) => None,
        Err(err) => {
            eprintln!("vg hook: {err:#}");
            store
                .mark_once(&session, "problem")
                .unwrap_or(true)
                .then(|| format_problem(kind, cursor, &format!("{err:#}")))
        }
    }
}

fn format_problem(kind: HookKind, cursor: bool, error: &str) -> String {
    let message = format!(
        "[vg] The check did not run, so nothing is being blocked: {error}. Run `vg doctor` in the project folder."
    );
    if cursor {
        return match kind {
            HookKind::PreTool => json!({ "permission": "allow", "user_message": message }),
            HookKind::Prompt => json!({ "continue": true, "user_message": message }),
            HookKind::SessionStart | HookKind::PostTool => json!({
                "additional_context": format!("{message} Tell the user about this."),
            }),
            HookKind::Stop => json!({}),
        }
        .to_string();
    }
    let event = match kind {
        HookKind::SessionStart => Some("SessionStart"),
        HookKind::Prompt => Some("UserPromptSubmit"),
        HookKind::PreTool | HookKind::PostTool | HookKind::Stop => None,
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

fn handle_session_start(store: &Store) -> anyhow::Result<Option<Answer>> {
    let _ = store.prune_sessions(std::time::Duration::from_secs(SESSION_DAYS * 24 * 60 * 60));
    store.load()?;
    if let Err(err) = vg_build::vault::sync(store) {
        eprintln!("vg hook: the Vault pages were not read: {err}");
    }
    crate::links::refresh_links(store);
    if let Err(err) = vg_reason::ensure_compiled_index(store) {
        eprintln!("vg hook: the compiled graph index was not updated: {err}");
    }
    start_the_recorder(store);
    Ok(None)
}

fn find_the_record_tip(
    project: &Path,
    configured: Option<&str>,
    cached: Option<&TraceTip>,
) -> Option<RecordBranch> {
    match (configured, cached) {
        (Some(name), _) => find_default_tip(project, Some(name)),
        (None, Some(tip)) => {
            find_default_tip(project, Some(&tip.branch)).or_else(|| find_default_tip(project, None))
        }
        (None, None) => find_default_tip(project, None),
    }
}

fn is_recorded(cached: Option<&TraceTip>, found: &RecordBranch) -> bool {
    cached.is_some_and(|tip| tip.commit == found.tip && tip.branch == found.name)
}

fn is_recorder_running(store: &Store) -> bool {
    read_status(store).is_some_and(|status| matches!(status.state, State::Running { .. }))
}

fn start_the_recorder(store: &Store) {
    let Some(project) = store.locate_root().parent() else {
        return;
    };
    let cached = read_tip(store);
    let configured = crate::links::read_configured_branch(store);
    let Some(found) = find_the_record_tip(project, configured.as_deref(), cached.as_ref()) else {
        return;
    };
    if is_recorded(cached.as_ref(), &found) || is_recorder_running(store) {
        return;
    }
    let before = store.read_cache(TRACE_STATUS).ok().flatten();
    let process = match spawn_the_recorder(project) {
        Ok(process) => process,
        Err(err) => {
            eprintln!("vg hook: the trace recorder did not start: {err}");
            return;
        }
    };
    if store.read_cache(TRACE_STATUS).ok().flatten() != before {
        return;
    }
    if let Err(err) = write_status(store, &TraceStatus::make_running(process)) {
        eprintln!("vg hook: the trace status was not written: {err}");
    }
}

fn spawn_the_recorder(project: &Path) -> std::io::Result<u32> {
    let mut command = std::process::Command::new(std::env::current_exe()?);
    command
        .arg("--project")
        .arg(project)
        .args(["trace", "record", "--background"])
        .current_dir(project)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        command.process_group(0);
    }
    command.spawn().map(|child| child.id())
}

fn format_trace_notice(status: &TraceStatus) -> String {
    match status.state {
        State::Failed => format!(
            "[vg] The trace recording failed: {}. Nothing new was recorded; the next session starts it again, or run `vg trace record` in the project folder. Tell the user about this.",
            status
                .error
                .as_deref()
                .unwrap_or("no reason was left")
                .trim_end_matches('.')
        ),
        State::Done | State::Running { .. } => match status.count {
            0 => "[vg] The trace recording finished: no new commits of the record branch needed recording.".to_owned(),
            1 => "[vg] The trace recording finished: 1 commit of the record branch was recorded.".to_owned(),
            count => format!(
                "[vg] The trace recording finished: {count} commits of the record branch were recorded."
            ),
        },
    }
}

fn tell_the_trace_notice(store: &Store) -> Option<String> {
    take_notice(store).map(|status| format_trace_notice(&status))
}

fn join_parts(parts: impl IntoIterator<Item = Option<String>>) -> Option<String> {
    let parts: Vec<String> = parts.into_iter().flatten().collect();
    (!parts.is_empty()).then(|| parts.join("\n"))
}

fn format_context(heading: &str, found: &QueryResult, include_intents: bool) -> String {
    let pages = crate::graph::load_current_pages(found);
    let mut out = String::from(heading);
    for rule in found.rules.iter().take(MAX_ITEMS) {
        out.push_str(&format!("\n- rule: {}", rule.statement));
        if !rule.alternative.is_empty() {
            out.push_str(&format!(" Instead: {}", rule.alternative));
        }
    }
    if include_intents {
        for item in found.intents.iter().take(MAX_ITEMS) {
            out.push_str(&format!(
                "\n- {} {} ({}): {}",
                describe_kind(&item.kind),
                item.block,
                item.spec,
                item.title
            ));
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
    for contradiction in found.contradictions.iter().take(MAX_CONFLICTS) {
        out.push_str(&format!(
            "\n- two answers: {}. Ask the user which one holds before relying on either.",
            contradiction.message
        ));
    }
    for page in pages.iter().take(MAX_ITEMS) {
        out.push_str(&format!("\n- {}", crate::graph::format_page_line(page)));
    }
    let intent_left = if include_intents {
        found.intents.len().saturating_sub(MAX_ITEMS)
    } else {
        0
    };
    let left = found.rules.len().saturating_sub(MAX_ITEMS)
        + intent_left
        + found.facts.len().saturating_sub(MAX_ITEMS)
        + pages.len().saturating_sub(MAX_ITEMS);
    if left > 0 {
        out.push_str(&format!(
            "\n- and {left} more. Use the vg_query tool to see them."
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

fn query_for_prompt(store: &Store, prompt: &str) -> anyhow::Result<QueryResult> {
    let (gate, memory) = crate::why::load_compiled_graph(store)?;
    let mut found = query_graph(
        &gate,
        &memory,
        &QueryContext::PromptText {
            text: prompt.to_owned(),
        },
    );
    if !found.is_clearly_named {
        found.facts.clear();
        found.pages.clear();
        found.intents.clear();
        found.inferred_triples.clear();
        found.violations.clear();
        found.contradictions.clear();
    }
    Ok(found)
}

fn find_context_for_a_prompt(store: &Store, prompt: &str) -> anyhow::Result<Option<String>> {
    let found = query_for_prompt(store, prompt)?;
    let pages = crate::graph::load_current_pages(&found);
    if found.rules.is_empty()
        && found.intents.is_empty()
        && found.facts.is_empty()
        && pages.is_empty()
    {
        return Ok(None);
    }
    let mut out = format_context(
        "[vg] What the project knows that relates to this prompt:",
        &found,
        true,
    );
    if !found.facts.is_empty() && is_stating_a_correction(prompt) {
        out.push_str(
            "\n- If this prompt corrects a fact above, record the user's words with vg_state and name the old fact in `replaces`.",
        );
    }
    Ok(Some(out))
}

fn handle_prompt(
    store: &Store,
    input: &HookInput,
    answers_now: bool,
) -> anyhow::Result<Option<Answer>> {
    store.record_prompt(&PromptRecord {
        at: read_clock(),
        session_id: input.session_id.clone(),
        prompt: input.prompt.clone(),
    })?;
    if !answers_now {
        return Ok(None);
    }
    let context = find_context_for_a_prompt(store, &input.prompt)?;
    Ok(join_parts([tell_the_trace_notice(store), context]).map(Answer::Context))
}

fn tell_about_the_last_prompt(store: &Store, session_id: &str) -> Option<String> {
    let said = store
        .read_prompts()
        .ok()?
        .into_iter()
        .rfind(|record| record.session_id == session_id)?;
    let key = format!(
        "prompt-{}",
        vg_model::shorten_hash(&format!("{}\n{}", said.at, said.prompt))
    );
    if !store.mark_once(session_id, &key).unwrap_or(false) {
        return None;
    }
    find_context_for_a_prompt(store, &said.prompt)
        .ok()
        .flatten()
}

fn handle_post_tool(store: &Store, input: &HookInput) -> Option<Answer> {
    let call = ToolCall {
        tool: input.tool_name.clone(),
        input: input.tool_input.clone(),
    };
    join_parts([
        tell_the_trace_notice(store),
        tell_about_the_last_prompt(store, &input.session_id),
        tell_about_the_file(store, &input.session_id, input.cwd.as_deref(), &call),
    ])
    .map(Answer::Context)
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

const FILE_TOOLS: [&str; 6] = [
    "Read",
    "Edit",
    "Write",
    "MultiEdit",
    "NotebookEdit",
    "apply_patch",
];
const READ_TOOL: &str = "Read";
const INVARIANT_KIND: &str = "I";
const INTENT_HEADING_START: &str = "[vg] Approved spec items that ";
const INTENT_HEADING_END: &str = " implements. Keep them true when you change it:";
const ACCEPT_HEADING_START: &str = "[vg] Acceptance criteria checked by ";
const ACCEPT_HEADING_END: &str = ". Name tests so `vg verify` recognizes them:";
const GONE_LINE: &str = "\n  recorded line is no longer in this file: ";
const PATCH_FILE_LINES: [&str; 3] = ["*** Update File: ", "*** Add File: ", "*** Delete File: "];

fn find_path_in_a_patch(call: &ToolCall) -> Option<&str> {
    call.input
        .get("command")
        .and_then(serde_json::Value::as_str)?
        .lines()
        .find_map(|line| {
            PATCH_FILE_LINES
                .iter()
                .find_map(|start| line.strip_prefix(start))
        })
        .map(str::trim)
}

fn open_current_bundle_reader(store: &Store) -> Option<vg_store::BundleReader> {
    let fingerprint = store.compute_graph_fingerprint().ok()?;
    if let Ok(Some(reader)) = store
        .open_graph_index()
        .open_bundle_reader_if_current(fingerprint)
    {
        return Some(reader);
    }
    crate::links::refresh_links(store);
    if let Err(err) = vg_reason::compile_store(store) {
        eprintln!("vg hook: the compiled graph index was not updated: {err}");
        return None;
    }
    let refreshed = store.compute_graph_fingerprint().ok()?;
    store
        .open_graph_index()
        .open_bundle_reader_if_current(refreshed)
        .ok()
        .flatten()
}

fn tell_about_the_file(
    store: &Store,
    session_id: &str,
    cwd: Option<&str>,
    call: &ToolCall,
) -> Option<String> {
    if !FILE_TOOLS.contains(&call.tool.as_str()) {
        return None;
    }
    let path = ["file_path", "notebook_path", "path"]
        .iter()
        .find_map(|field| call.input.get(*field).and_then(serde_json::Value::as_str))
        .or_else(|| find_path_in_a_patch(call))?;
    let relative = make_project_relative(store, cwd, path);
    let relative_key = relative.as_deref().unwrap_or("");
    let found = match open_current_bundle_reader(store) {
        Some(mut reader) => query_file_bundles(&mut reader, path, relative_key, |ids| {
            mark_the_entities_once(store, session_id, ids)
        })
        .ok()?,
        None => {
            let compiled = vg_reason::compile_in_memory(store).ok()?;
            let mut result = query_graph(
                &compiled.gate,
                &compiled.memory,
                &QueryContext::FilePath {
                    path: relative.clone().unwrap_or_else(|| path.to_owned()),
                    is_write: call.tool != READ_TOOL,
                },
            );
            let ids: Vec<vg_model::EntityId> = result
                .entities
                .iter()
                .map(|entity| entity.id.clone())
                .collect();
            if !ids.is_empty() && !mark_the_entities_once(store, session_id, &ids) {
                result.rules.clear();
                result.facts.clear();
                result.pages.clear();
                result.contradictions.clear();
            }
            result
        }
    };
    let facts = format_the_file_context(&found);
    let is_edit = call.tool != READ_TOOL;
    let needs_first_edit = is_edit
        && (found.intents.iter().any(|item| item.kind == INVARIANT_KIND)
            || !found.acceptance.is_empty());
    let first_edit = relative.as_deref().and_then(|rel| {
        if needs_first_edit {
            mark_the_first_edit(store, session_id, rel)
        } else {
            Some(false)
        }
    });
    let intent = relative.as_deref().and_then(|rel| {
        first_edit.and_then(|is_first_edit| {
            tell_the_intent(store, session_id, &found.intents, rel, is_first_edit)
        })
    });
    let acceptance = relative.as_deref().and_then(|rel| {
        first_edit.and_then(|is_first_edit| {
            tell_the_acceptance(store, session_id, &found.acceptance, rel, is_first_edit)
        })
    });
    let parts: Vec<String> = [facts, intent, acceptance].into_iter().flatten().collect();
    (!parts.is_empty()).then(|| parts.join("\n"))
}

fn resolve_existing(path: &Path) -> PathBuf {
    for base in path.ancestors() {
        if let Ok(real) = base.canonicalize() {
            return match path.strip_prefix(base) {
                Ok(rest) if !rest.as_os_str().is_empty() => real.join(rest),
                _ => real,
            };
        }
    }
    path.to_owned()
}

fn make_project_relative(store: &Store, cwd: Option<&str>, path: &str) -> Option<String> {
    let project = store.locate_root().parent()?.to_owned();
    let given = Path::new(path);
    let full = if given.is_absolute() {
        given.to_owned()
    } else {
        cwd.map_or_else(|| project.clone(), PathBuf::from)
            .join(given)
    };
    let resolved = resolve_existing(&full);
    let root = project.canonicalize().unwrap_or(project);
    let relative = resolved.strip_prefix(&root).ok()?;
    let parts: Vec<String> = relative
        .components()
        .filter(|part| !matches!(part, std::path::Component::CurDir))
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    (!parts.is_empty()).then(|| parts.join("/"))
}

fn describe_kind(kind: &str) -> &'static str {
    match kind {
        "I" => "invariant",
        "D" => "decision",
        "M" => "design relation",
        "A" => "acceptance criterion",
        "F" => "failure behaviour",
        "R" => "risk",
        "X" => "fact",
        "O" => "open question",
        _ => "spec item",
    }
}

struct OpenedFile {
    source: String,
    lines: BTreeSet<String>,
}

fn read_the_opened_file(opened: &Path) -> Option<OpenedFile> {
    let size = std::fs::metadata(opened).ok()?.len();
    if size > MAX_OPENED_BYTES {
        return None;
    }
    let bytes = std::fs::read(opened).ok()?;
    let source = String::from_utf8_lossy(&bytes).into_owned();
    let lines = source.lines().map(|line| line.trim().to_owned()).collect();
    Some(OpenedFile { source, lines })
}

fn has_received_the_commit(project: &Path, commit: &str) -> bool {
    if !project
        .ancestors()
        .any(|folder| folder.join(".git").exists())
    {
        return true;
    }
    let is_hash = !commit.is_empty() && commit.chars().all(|letter| letter.is_ascii_hexdigit());
    is_hash
        && crate::gitflow::run_git(project, &["merge-base", "--is-ancestor", commit, "HEAD"])
            .is_some()
}

fn is_kept_in_another_file(project: &Path, item: &QueryIntentItem) -> bool {
    item.other_files.iter().any(|other| {
        let path = Path::new(&other.file);
        let is_inside = !path.is_absolute()
            && !path
                .components()
                .any(|part| matches!(part, std::path::Component::ParentDir));
        if !is_inside {
            return false;
        }
        let full = project.join(path);
        match read_the_opened_file(&full) {
            Some(file) => file.lines.contains(&other.evidence_line),
            None => full.exists(),
        }
    })
}

fn is_line_gone(
    store: &Store,
    relative: &str,
    item: &QueryIntentItem,
    opened: Option<&OpenedFile>,
    reader: &mut Option<Option<std::rc::Rc<vg_verify::AstGrepReader>>>,
) -> bool {
    let Some(opened) = opened else {
        return false;
    };
    if opened.lines.contains(&item.evidence_line) {
        return false;
    }
    let loaded = reader.get_or_insert_with(|| crate::code_reader::load_code_reader().ok());
    if let Some(code_reader) = loaded.as_deref()
        && vg_verify::is_trace_evidence_alive(
            code_reader,
            relative,
            &opened.source,
            &item.kind,
            &item.place,
            &item.evidence_line,
            None,
        )
    {
        return false;
    }
    let Some(project) = store.locate_root().parent() else {
        return false;
    };
    has_received_the_commit(project, &item.commit) && !is_kept_in_another_file(project, item)
}

fn shorten_line(line: &str) -> String {
    if line.chars().count() <= MAX_SENTENCE_CHARS {
        return line.to_owned();
    }
    let mut cut: String = line.chars().take(MAX_SENTENCE_CHARS - 1).collect();
    cut.push('…');
    cut
}

fn format_the_item(item: &QueryIntentItem, title: &str) -> String {
    format!(
        "\n- {} {} ({}): {}",
        describe_kind(&item.kind),
        item.block,
        item.spec,
        title
    )
}

fn format_the_rest(left: usize, relative: &str) -> String {
    format!("\n- {left} more: vg why {relative}")
}

fn shorten_to_fit(item: &QueryIntentItem, note: &str, room: usize) -> Option<String> {
    let fixed = format_the_item(item, "").chars().count() + 1 + note.chars().count();
    let kept = room.checked_sub(fixed)?;
    let title: String = item.title.chars().take(kept).collect();
    Some(format!("{}…{note}", format_the_item(item, &title)))
}

fn describe_a_gone_line(
    store: &Store,
    relative: &str,
    item: &QueryIntentItem,
    opened_file: &mut Option<Option<OpenedFile>>,
    opened: &Path,
    reader: &mut Option<Option<std::rc::Rc<vg_verify::AstGrepReader>>>,
) -> String {
    if item.evidence_line.is_empty() {
        return String::new();
    }
    let file = opened_file.get_or_insert_with(|| read_the_opened_file(opened));
    if !is_line_gone(store, relative, item, file.as_ref(), reader) {
        return String::new();
    }
    format!("{GONE_LINE}{}", shorten_line(&item.evidence_line))
}

fn mark_the_first_edit(store: &Store, session_id: &str, relative: &str) -> Option<bool> {
    let key = format!("edit-{}", vg_model::shorten_hash(relative));
    store.mark_once(session_id, &key).ok()
}

fn tell_the_intent(
    store: &Store,
    session_id: &str,
    items: &[QueryIntentItem],
    relative: &str,
    is_first_edit: bool,
) -> Option<String> {
    if items.is_empty() {
        return None;
    }
    let opened = store.locate_root().parent()?.join(relative);
    let retells = is_first_edit && items.iter().any(|item| item.kind == INVARIANT_KIND);
    let heading = format!("{INTENT_HEADING_START}{relative}{INTENT_HEADING_END}");
    let reserved = heading.chars().count() + format_the_rest(items.len(), relative).chars().count();
    let room = MAX_CHARS.checked_sub(reserved)?;
    let mut body = String::new();
    let mut used = 0;
    let mut shown = 0;
    let mut left = 0;
    let mut is_full = false;
    let mut opened_file = None;
    let mut reader = None;
    for item in items {
        let key = format!("intent-{}", vg_model::shorten_hash(&item.iri));
        let is_retold = retells && item.kind == INVARIANT_KIND;
        if !is_retold && store.has_mark(session_id, &key) {
            continue;
        }
        if is_full || shown == MAX_ITEMS {
            left += 1;
            continue;
        }
        let note = describe_a_gone_line(
            store,
            relative,
            item,
            &mut opened_file,
            &opened,
            &mut reader,
        );
        let mut text = format!("{}{note}", format_the_item(item, &item.title));
        if used + text.chars().count() > room {
            let shortened = (shown == 0)
                .then(|| {
                    shorten_to_fit(item, &note, room).or_else(|| shorten_to_fit(item, "", room))
                })
                .flatten();
            let Some(shortened) = shortened else {
                is_full = true;
                left += 1;
                continue;
            };
            text = shortened;
        }
        match store.mark_once(session_id, &key) {
            Ok(is_fresh) if is_fresh || is_retold => {}
            Ok(_) => continue,
            Err(err) => {
                eprintln!("vg hook: a spec item was not marked as told: {err}");
                return None;
            }
        }
        used += text.chars().count();
        body.push_str(&text);
        shown += 1;
    }
    if shown == 0 {
        return None;
    }
    let mut out = format!("{heading}{body}");
    if left > 0 {
        out.push_str(&format_the_rest(left, relative));
    }
    Some(out)
}

fn format_acceptance_item(criterion: &IndexedAcceptanceCriterion, title: &str) -> String {
    let mut out = if title.is_empty() {
        format!(
            "\n- acceptance criterion {} ({})",
            criterion.block, criterion.spec
        )
    } else {
        format!(
            "\n- acceptance criterion {} ({}): {}",
            criterion.block, criterion.spec, title
        )
    };
    let mut prefixes: Vec<&str> = criterion
        .invariants
        .iter()
        .map(|invariant| invariant.prefix.as_str())
        .filter(|prefix| !prefix.is_empty())
        .collect();
    if !criterion.prefix.is_empty() && !prefixes.contains(&criterion.prefix.as_str()) {
        prefixes.push(criterion.prefix.as_str());
    }
    for invariant in &criterion.invariants {
        if invariant.title.is_empty() {
            out.push_str(&format!("\n  covers: {}", invariant.block));
        } else {
            out.push_str(&format!(
                "\n  covers: {} {}",
                invariant.block, invariant.title
            ));
        }
    }
    if !prefixes.is_empty() {
        let patterns: Vec<String> = prefixes
            .iter()
            .map(|prefix| format!("{prefix}..."))
            .collect();
        out.push_str(&format!("\n  test names: {}", patterns.join(", ")));
    }
    out
}

fn shorten_acceptance_to_fit(
    criterion: &IndexedAcceptanceCriterion,
    room: usize,
) -> Option<String> {
    let fixed = format_acceptance_item(criterion, "").chars().count() + 1;
    if let Some(kept) = room.checked_sub(fixed) {
        let title: String = criterion.title.chars().take(kept).collect();
        return Some(format_acceptance_item(criterion, &format!("{title}…")));
    }
    let keep = room.checked_sub(1)?;
    let full = format_acceptance_item(criterion, &criterion.title);
    let cut: String = full.chars().take(keep).collect();
    Some(format!("{cut}…"))
}

fn tell_the_acceptance(
    store: &Store,
    session_id: &str,
    criteria: &[IndexedAcceptanceCriterion],
    relative: &str,
    is_first_edit: bool,
) -> Option<String> {
    if criteria.is_empty() {
        return None;
    }
    let heading = format!("{ACCEPT_HEADING_START}{relative}{ACCEPT_HEADING_END}");
    let reserved =
        heading.chars().count() + format_the_rest(criteria.len(), relative).chars().count();
    let room = MAX_CHARS.checked_sub(reserved)?;
    let mut body = String::new();
    let mut used = 0;
    let mut shown = 0;
    let mut left = 0;
    let mut is_full = false;
    for criterion in criteria {
        let key = format!("accept-{}", vg_model::shorten_hash(&criterion.iri));
        if !is_first_edit && store.has_mark(session_id, &key) {
            continue;
        }
        if is_full || shown == MAX_ITEMS {
            left += 1;
            continue;
        }
        let mut text = format_acceptance_item(criterion, &criterion.title);
        if used + text.chars().count() > room {
            let shortened = (shown == 0)
                .then(|| shorten_acceptance_to_fit(criterion, room))
                .flatten();
            let Some(shortened) = shortened else {
                is_full = true;
                left += 1;
                continue;
            };
            text = shortened;
        }
        match store.mark_once(session_id, &key) {
            Ok(is_fresh) if is_fresh || is_first_edit => {}
            Ok(_) => continue,
            Err(err) => {
                eprintln!("vg hook: an acceptance criterion was not marked as told: {err}");
                return None;
            }
        }
        used += text.chars().count();
        body.push_str(&text);
        shown += 1;
    }
    if shown == 0 {
        return None;
    }
    let mut out = format!("{heading}{body}");
    if left > 0 {
        out.push_str(&format_the_rest(left, relative));
    }
    Some(out)
}

fn mark_the_entities_once(store: &Store, session_id: &str, ids: &[vg_model::EntityId]) -> bool {
    let mut names: Vec<&str> = Vec::new();
    for id in ids {
        if !names.contains(&id.read_text()) {
            names.push(id.read_text());
        }
    }
    let key = format!("file-{}", vg_model::shorten_hash(&names.join("\n")));
    store.mark_once(session_id, &key).unwrap_or(false)
}

fn format_the_file_context(found: &QueryResult) -> Option<String> {
    let pages = crate::graph::load_current_pages(found);
    if found.rules.is_empty() && found.facts.is_empty() && pages.is_empty() {
        return None;
    }
    Some(format_context(
        "[vg] What the project knows about this file:",
        found,
        false,
    ))
}

fn handle_pre_tool(
    store: &Store,
    input: HookInput,
    tells_about_files: bool,
) -> anyhow::Result<Option<Answer>> {
    let call = ToolCall {
        tool: input.tool_name,
        input: input.tool_input,
    };
    let session_id = input.session_id.clone();
    let verdict = check_and_log(store, Some(input.session_id), call.clone())?;
    let Some(reason) = verdict.format_reason() else {
        if !tells_about_files {
            return Ok(None);
        }
        return Ok(join_parts([
            tell_the_trace_notice(store),
            tell_about_the_file(store, &session_id, input.cwd.as_deref(), &call),
        ])
        .map(Answer::FileContext));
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
    Ok(Some(Answer::Deny(reason)))
}

fn has_room_for_a_reminder(store: &Store, session_id: &str, prompt: &str) -> bool {
    let key = format!("remind-{}", vg_model::shorten_hash(prompt));
    if !store.mark_once(session_id, &key).unwrap_or(false) {
        return false;
    }
    (1..=MAX_REMINDERS).any(|number| {
        store
            .mark_once(session_id, &format!("remind-count-{number}"))
            .unwrap_or(false)
    })
}

fn remind_to_record(store: &Store, session_id: &str) -> anyhow::Result<Option<Answer>> {
    if !store.read_config()?.hooks.remind_to_record {
        return Ok(None);
    }
    let Some(said) = store
        .read_prompts()?
        .into_iter()
        .rfind(|record| record.session_id == session_id)
    else {
        return Ok(None);
    };
    let corrects = is_stating_a_correction(&said.prompt)
        && !query_for_prompt(store, &said.prompt)?.facts.is_empty();
    if !corrects && !is_stating_a_convention(&said.prompt) {
        return Ok(None);
    }
    let recorded = store
        .read_recent_verdicts(RECENT_CALLS)?
        .iter()
        .any(|record| {
            record.session_id.as_deref() == Some(session_id)
                && record.at >= said.at
                && RECORDING_TOOLS
                    .iter()
                    .any(|tool| record.call.tool.ends_with(tool))
        });
    if recorded || !has_room_for_a_reminder(store, session_id, &said.prompt) {
        return Ok(None);
    }
    let mut shown: String = said.prompt.chars().take(MAX_PROMPT_CHARS).collect();
    if said.prompt.chars().count() > MAX_PROMPT_CHARS {
        shown.push('…');
    }
    let what = if corrects {
        "may correct a fact vg showed"
    } else {
        "may state a rule or fact of the project"
    };
    let reason = format!(
        "[vg] The user's last message {what}: \"{shown}\". If it does, record it now with vg_state: the user's exact words in `quote`, and for a correction the old fact in `replaces`. Then tell the user in one line. If it does not, do nothing and do not mention this."
    );
    Ok(Some(Answer::FollowUp(reason)))
}

fn count_verified_new_links(store: &Store, session_id: &str) -> anyhow::Result<usize> {
    if has_shown_the_new_links(store, session_id) {
        return Ok(0);
    }
    let Some(dir) = store.locate_root().parent() else {
        return Ok(0);
    };
    if !is_at_the_verified_commit(store, dir) {
        return Ok(0);
    }
    let Ok(review) = crate::new_links::show_new_links(dir, store, None)? else {
        return Ok(0);
    };
    let count: usize = review.groups.iter().map(|group| group.lines.len()).sum();
    if count == 0 || !store.mark_once(session_id, NEW_LINKS_MARK)? {
        return Ok(0);
    }
    Ok(count)
}

fn summarize_stop_digest(store: &Store, session_id: &str) -> anyhow::Result<Option<Answer>> {
    let pending = vg_build::list_pending_to_ask(store, session_id)?.len();
    let concepts = if has_a_concept_to_ask(store, session_id)? {
        vg_build::list_batch_entries(store)?
            .iter()
            .filter(|entry| matches!(entry, vg_build::BatchEntry::Concept(_)))
            .count()
    } else {
        0
    };
    let new_links = count_verified_new_links(store, session_id).unwrap_or(0);
    let mut parts = Vec::new();
    if pending > 0 {
        parts.push(format!("{pending} proposal(s)"));
    }
    if concepts > 0 {
        parts.push(format!("{concepts} unbound concept(s)"));
    }
    if new_links > 0 {
        parts.push(format!("{new_links} new link(s)"));
    }
    if parts.is_empty() {
        return Ok(None);
    }
    Ok(Some(Answer::SystemNotice(format!(
        "[vg] Waiting for review before PR: {}. Run `vg review open` or `vg diff`.",
        parts.join(", ")
    ))))
}

fn handle_stop(store: &Store, input: &HookInput) -> anyhow::Result<Option<Answer>> {
    if input.stop_hook_active {
        return Ok(None);
    }
    match store.read_config()?.hooks.stop_mode {
        StopMode::Off => return Ok(None),
        StopMode::Digest => return summarize_stop_digest(store, &input.session_id),
        StopMode::Block => {}
    }
    if let Some(reminder) = remind_to_record(store, &input.session_id)? {
        return Ok(Some(reminder));
    }
    let new_links = tell_the_new_links(store, &input.session_id);
    let reason = match (format_the_proposals(store, &input.session_id)?, new_links) {
        (None, Err(err)) => return Err(err),
        (None, Ok(None)) => return Ok(None),
        (None, Ok(Some(links))) => links,
        (Some(proposals), Ok(None)) => proposals,
        (Some(proposals), Ok(Some(links))) => format!("{proposals}\n\n{links}"),
        (Some(proposals), Err(err)) => {
            eprintln!("vg hook: {err:#}");
            if store
                .mark_once(&input.session_id, "problem")
                .unwrap_or(true)
            {
                format!(
                    "{proposals}\n\n[vg] New links were not checked, so nothing is being blocked: {err:#}. Tell the user to run `vg doctor` in the project folder."
                )
            } else {
                proposals
            }
        }
    };
    Ok(Some(Answer::FollowUp(reason)))
}

fn has_shown_the_new_links(store: &Store, session_id: &str) -> bool {
    store.has_mark(session_id, NEW_LINKS_MARK)
}

pub(crate) fn format_new_links_for_claude(review: &vg_verify::NewLinkReview) -> String {
    let list = crate::new_links::format_review(review);
    list.split_once("\nSettle:")
        .map_or(list.as_str(), |(head, _)| head)
        .trim_end()
        .to_owned()
}

fn is_at_the_verified_commit(store: &Store, dir: &Path) -> bool {
    let Ok(Some(record)) = store.read_cache(crate::gitflow::VERIFIED_COMMIT_FILE) else {
        return false;
    };
    let verified = record.trim();
    !verified.is_empty()
        && verified == crate::new_links::read_head(dir)
        && !crate::gitflow::has_changed_code(dir)
}

fn tell_the_new_links(store: &Store, session_id: &str) -> anyhow::Result<Option<String>> {
    if has_shown_the_new_links(store, session_id) {
        return Ok(None);
    }
    let Some(dir) = store.locate_root().parent() else {
        return Ok(None);
    };
    if !is_at_the_verified_commit(store, dir) {
        return Ok(None);
    }
    let Ok(review) = crate::new_links::show_new_links(dir, store, None)? else {
        return Ok(None);
    };
    if review.groups.iter().all(|group| group.lines.is_empty())
        || !store.mark_once(session_id, NEW_LINKS_MARK)?
    {
        return Ok(None);
    }
    let list = format_new_links_for_claude(&review);
    Ok(Some(format!(
        "[vg] The code has links between concepts that no spec names. Show this numbered list to the user as it is and ask once for one sentence: which numbers to add to the spec and which are implementation details. Numbers the user does not name stay for later. Nothing in this list blocks anything. After the user answered, call vg_review with action settle_new_links, `words` set to the user's own words, `to_spec` and `detail` set to the numbers the user named. Do not settle them yourself. If the user does not answer, drop the subject. You will not be asked again in this session.\n{}",
        list
    )))
}

fn has_a_concept_to_ask(store: &Store, session_id: &str) -> anyhow::Result<bool> {
    Ok(
        crate::graph::has_a_concept_line(&vg_build::list_batch_entries(store)?)
            && store.mark_once(session_id, "asked")?,
    )
}

fn format_the_proposals(store: &Store, session_id: &str) -> anyhow::Result<Option<String>> {
    let pending = vg_build::list_pending_to_ask(store, session_id)?;
    if pending.is_empty() && !has_a_concept_to_ask(store, session_id)? {
        return Ok(None);
    }
    let single: Vec<&vg_model::Proposal> = pending
        .iter()
        .filter(|proposal| !proposal.item.is_in_a_batch())
        .collect();
    let mut reason = String::from(
        "[vg] Proposals wait for the user's decision. Show them in a few lines and ask once. If the user says later or does not answer, drop the subject. You will not be asked again in this session.",
    );
    let batch = vg_build::show_batch_entries(store).unwrap_or_else(|err| {
        eprintln!("vg hook: {err:#}");
        reason.push_str(&format!(
            "\n[vg] The numbered list of kinds and concepts was not read: {err:#}. Tell the user to run `vg doctor` in the project folder."
        ));
        Vec::new()
    });
    if !batch.is_empty() {
        reason.push_str(
            "\nShow this numbered list as it is. Approving all of it is the default, and the user names only the numbers that are wrong, for example \"approve, but not 3\". After the user answered, call vg_review with action approve_batch, `words` set to the user's own words and `except` set to the numbers the user named. Nothing in this list can block a tool call.\n",
        );
        reason.push_str(crate::graph::format_batch(&batch).trim_end());
        if crate::graph::has_a_concept_line(&batch) {
            reason.push('\n');
            reason.push_str(crate::graph::CONCEPT_ANSWER);
        }
    }
    if !single.is_empty() {
        reason.push_str(&format!(
            "\n{} proposed rule(s) or fact(s): approve, reject, or later. The vg_review tool tests, edits, approves and rejects them one by one.",
            single.len()
        ));
    }
    let gate = load_gate_section(store);
    for proposal in single.iter().take(MAX_PROPOSALS) {
        reason.push('\n');
        reason.push_str(&describe(&gate, proposal));
    }
    if single.len() > MAX_PROPOSALS {
        reason.push_str(&format!(
            "\nand {} more. List them with vg_review.",
            single.len() - MAX_PROPOSALS
        ));
    }
    Ok(Some(reason))
}
