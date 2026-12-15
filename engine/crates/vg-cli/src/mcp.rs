use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::Context as _;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{ElicitRequestParams, ElicitationAction, ElicitationSchema, ProtocolVersion};
use rmcp::service::{ElicitationMode, RequestContext};
use rmcp::{RoleServer, ServerHandler, ServiceExt as _, schemars, tool, tool_handler, tool_router};
use serde::Deserialize;
use vg_build::{RuleEdit, StateOutcome, Stated};
use vg_model::{
    Approval, Approver, ConstraintKind, IntentPutSubmission, ProposalItem, ProposalSubmission,
    RuleDraft, Verdict,
};
use vg_store::{Store, read_clock};
use vg_verify::{QueryContext, query_graph};

use crate::project;
use crate::rules::{
    describe, describe_outcome, find_pending_id, find_rule_id, format_published, format_rule_lines,
};
use crate::tester::{GateTester, load_gate_section};

const RECENT_VERDICTS: usize = 50;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct QueryParams {
    #[serde(default)]
    #[schemars(
        description = "Prompt or free text to search for entities, rules, specs, facts, conflicts and Vault pages."
    )]
    text: Option<String>,
    #[serde(default)]
    #[schemars(description = "Exact entity name, id, alias, or code anchor to inspect.")]
    entity: Option<String>,
    #[serde(default)]
    #[schemars(
        description = "Project-relative file path to inspect for anchored entities, rules, spec items, facts and Vault pages."
    )]
    file: Option<String>,
    #[serde(default)]
    #[schemars(
        description = "Optional 1-based line number within `file` to highlight enclosing definitions and git-blamed spec promises."
    )]
    line: Option<usize>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct RuleShape {
    #[schemars(
        description = "Short name of the action the rule is about, for example `git force push`."
    )]
    action_name: String,
    #[schemars(description = "Claude Code tool that performs the action, for example `Bash`.")]
    tool: String,
    #[schemars(
        description = "Input field of the tool that holds the text to match, for example `command`."
    )]
    field: String,
    #[schemars(
        description = r#"Regular expression (Rust regex syntax) that recognizes the tool call. For Bash it is matched where a command starts, so begin it with the command name, for example `git\s+push`. Use named groups for parameters. Write `\s+` between words. Match every usual spelling of an option, such as `(?:--force|-f)`, and do not rely on the order of options when the command takes them in any order. Do not use `.*`, which reaches into the next command of the line: use `[^;&|]*`."#
    )]
    pattern: String,
    #[schemars(description = "The kind of constraint.")]
    constraint: ConstraintKind,
    #[serde(default)]
    #[schemars(
        description = "Parameter the constraint is about: a named group of `pattern`. Empty for `never`."
    )]
    param: String,
    #[serde(default)]
    #[schemars(
        description = "Values of the parameter (or kind names for `param_is_kind`). Empty for `never` and `param_has_relation`."
    )]
    values: Vec<String>,
    #[serde(default)]
    #[schemars(description = "Relation predicate for `param_has_relation`.")]
    predicate: String,
    #[serde(default)]
    #[schemars(description = "Target entity id or name for `param_has_relation`.")]
    target: String,
    #[schemars(
        description = "One realistic content of `field` that the rule must block. The engine tries the rule on it and refuses a rule that does not block it."
    )]
    blocked_example: String,
    #[serde(default)]
    #[schemars(description = "A similar content of `field` that must stay allowed. May be empty.")]
    allowed_example: String,
    #[serde(default)]
    #[schemars(
        description = "What to do instead of the forbidden action, as one sentence. Claude reads it when the rule blocks a call. Empty when the user named nothing."
    )]
    alternative: String,
    #[serde(default)]
    #[schemars(
        description = "Leave this false for a command. The pattern then matches only where a command starts (also after `&&`, `;`, `|`, `sudo` or `VAR=x`), so `echo`, `grep` or a commit message that only mentions the text is not blocked. Set true only when the forbidden text is an argument inside another command, such as SQL given to `psql -c`."
    )]
    match_anywhere: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct EntityShape {
    #[schemars(description = "Canonical name of the entity.")]
    label: String,
    #[serde(default)]
    #[schemars(description = "Other names or translations of the entity.")]
    aliases: Vec<String>,
    #[serde(default)]
    #[schemars(description = "Kinds of the entity, such as `database` or `service`.")]
    kinds: Vec<String>,
    #[serde(default)]
    #[schemars(description = "Code anchors such as `src/db.rs#BillingDb` or `src/db.rs`.")]
    anchors: Vec<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct StateParams {
    #[schemars(description = "The fact, rule or entity statement as one sentence.")]
    statement: String,
    #[schemars(
        description = "The user's exact words that state it, copied from the user's message."
    )]
    quote: String,
    #[serde(default)]
    #[schemars(
        description = "Give this only when the user corrects a fact vg showed: the old fact or the sentence quoted with it, exactly as vg showed it. The new fact replaces it, and the old one is no longer looked up. Leave it out otherwise."
    )]
    replaces: Option<String>,
    #[serde(default)]
    #[schemars(
        description = "Give this only when vg showed two facts as two answers and the user says both hold: put one of the two facts in `statement` and the other one here, each exactly as vg showed it. vg stops reporting them. Leave it out otherwise."
    )]
    holds_with: Option<String>,
    #[serde(default)]
    #[schemars(
        description = "Give this only when registering or updating a project entity directly from what the user stated."
    )]
    entity: Option<EntityShape>,
    #[serde(default)]
    #[schemars(
        description = "Give this only for a rule that should block tool calls. Leave it out for a fact."
    )]
    rule: Option<RuleShape>,
}

#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
enum ReviewAction {
    List,
    Test,
    Edit,
    Approve,
    ApproveBatch,
    SettleNewLinks,
    ProposeKind,
    Reject,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct ReviewParams {
    #[schemars(
        description = "list: show what waits, and the numbered list of new links that no spec names. approve_batch: approve the numbered list of kinds, relation definitions and concepts with the user's words. settle_new_links: settle the numbered list of new links with the user's words. propose_kind: put a kind the user named for some terms into that list. test: try a pending rule on `text`. edit: change a pending rule. approve, reject: decide one proposal."
    )]
    action: ReviewAction,
    #[serde(default)]
    #[schemars(description = "Proposal id, or the start of it. Needed for everything but list.")]
    id: Option<String>,
    #[serde(default)]
    #[schemars(
        description = "For test: the content of the tool's input field to try, for example a shell command."
    )]
    text: Option<String>,
    #[serde(default)]
    #[schemars(description = "For edit: new regular expression.")]
    pattern: Option<String>,
    #[serde(default)]
    #[schemars(description = "For edit: new values of the constraint.")]
    values: Option<Vec<String>>,
    #[serde(default)]
    #[schemars(
        description = r"For edit: a short regular expression for calls the rule must let pass, for example `npm\s+publish\s+--dry-run`. It is added to the rule's exceptions."
    )]
    exception: Option<String>,
    #[serde(default)]
    #[schemars(description = "For edit: new text the rule must block.")]
    blocked_example: Option<String>,
    #[serde(default)]
    #[schemars(description = "For edit: new text the rule must let pass.")]
    allowed_example: Option<String>,
    #[serde(default)]
    #[schemars(description = "For edit: new sentence that says what to do instead.")]
    alternative: Option<String>,
    #[serde(default)]
    #[schemars(
        description = "For approve_batch and settle_new_links: the user's own words that answer the list, copied exactly from the user's latest message, for example `approve, but not 3` or `1 goes into the spec, the rest are details`."
    )]
    words: Option<String>,
    #[serde(default)]
    #[schemars(
        description = "For settle_new_links: the numbers of the new-link list the user said to add to the spec."
    )]
    to_spec: Option<Vec<usize>>,
    #[serde(default)]
    #[schemars(
        description = "For settle_new_links: the numbers of the new-link list the user called implementation details. Numbers in neither list stay for later."
    )]
    detail: Option<Vec<usize>>,
    #[serde(default)]
    #[schemars(
        description = "For approve_batch: the numbers of the list the user said are wrong. They are rejected and the rest is approved."
    )]
    except: Option<Vec<usize>>,
    #[serde(default)]
    #[schemars(
        description = "For approve_batch: what the user said about a concept line, each as `<number>=entity:<entity>` (or `<number>=term:<entity>`) or `<number>=new:<kind>`."
    )]
    choose: Option<Vec<String>>,
    #[serde(default)]
    #[schemars(
        description = "For propose_kind: the name of the kind the user said, a short singular noun such as `database`."
    )]
    kind: Option<String>,
    #[serde(default)]
    #[schemars(description = "For propose_kind: the terms the user said have this kind.")]
    terms: Option<Vec<String>>,
    #[serde(default)]
    #[schemars(description = "For propose_kind: optional parent kind name, such as `database`.")]
    parent: Option<String>,
    #[serde(default)]
    #[schemars(
        description = "For propose_kind: one sentence that says what the kind is, from the user's words."
    )]
    description: Option<String>,
}

#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
enum RuleAction {
    List,
    Test,
    Fix,
    AllowOnce,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct RuleParams {
    #[schemars(
        description = "list: show the published rules. test: try a rule on `text`. fix: make a rule stop blocking `text`, which it blocked by mistake, by adding an `exception`. allow_once: let the call `text`, which a rule blocks, pass one time. It works before or after the call was tried."
    )]
    action: RuleAction,
    #[serde(default)]
    #[schemars(description = "Rule id, or the start of it. Needed for test and fix.")]
    id: Option<String>,
    #[serde(default)]
    #[schemars(
        description = "test: the text to try. fix: the exact text that was blocked by mistake. allow_once: the exact text of the call, for example the whole shell command."
    )]
    text: Option<String>,
    #[serde(default)]
    #[schemars(
        description = r"For fix, the usual way: a short regular expression for the calls the rule must let pass, for example `npm\s+publish\s+--dry-run`. The rule keeps its pattern and stops blocking what the exception matches. Write it like the rule's pattern, starting with the same command, and keep it as narrow as the user's words. For a command it must not reach past `;`, `&` or `|`."
    )]
    exception: Option<String>,
    #[serde(default)]
    #[schemars(
        description = "For fix, only when the rule's pattern itself is wrong: the whole new regular expression. Do not use it to carve out one case, give `exception` for that. A pattern over 200 characters is refused."
    )]
    pattern: Option<String>,
    #[serde(default)]
    #[schemars(description = "For fix: new values of the constraint.")]
    values: Option<Vec<String>>,
    #[serde(default)]
    #[schemars(description = "For fix: new sentence that says what to do instead.")]
    alternative: Option<String>,
}

#[derive(Debug, Clone)]
struct VgServer {
    explicit: Option<PathBuf>,
}

fn find_block_of_text(
    store: &Store,
    ontology: &vg_store::Ontology,
    text: &str,
) -> anyhow::Result<Option<(String, Verdict)>> {
    let mut tried: Vec<(&str, &str)> = Vec::new();
    for action in ontology.actions.iter().map(vg_model::Published::get) {
        let place = (action.tool.as_str(), action.field.as_str());
        if tried.contains(&place) {
            continue;
        }
        tried.push(place);
        let mut input = serde_json::Map::new();
        input.insert(
            action.field.clone(),
            serde_json::Value::String(text.to_owned()),
        );
        let call = vg_model::ToolCall {
            tool: action.tool.clone(),
            input: serde_json::Value::Object(input),
        };
        let verdict = vg_verify::Gate::make().check_project(store, &call)?;
        if !verdict.is_allow() {
            return Ok(Some((action.tool.clone(), verdict)));
        }
    }
    Ok(None)
}

const DIALOG_TEXT_CHARS: usize = 160;

fn shorten_for_dialog(text: &str) -> String {
    let one_line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if one_line.chars().count() <= DIALOG_TEXT_CHARS {
        return format!("`{one_line}`");
    }
    let head: String = one_line.chars().take(DIALOG_TEXT_CHARS).collect();
    format!("`{head}…`")
}

fn format_terminal_command(action: &str) -> &'static str {
    match action {
        "approve" => "run `vg review approve <id>` in a terminal",
        "fix" => "run `vg rules edit <id> --add-exception '...'` in a terminal",
        _ => "run the command themselves in a terminal",
    }
}

async fn ask_and_refuse(
    context: &RequestContext<RoleServer>,
    action: &str,
    message: String,
) -> Option<String> {
    let cannot_ask = |why: &str| {
        Some(format!(
            "Refused. vg asks the user to confirm this in a dialog, and {why}. Ask the user to {}.",
            format_terminal_command(action)
        ))
    };
    if !context
        .peer
        .supported_elicitation_modes()
        .contains(&ElicitationMode::Form)
    {
        return cannot_ask(
            "this client cannot show one. It needs an interactive session of Claude Code 2.1.287 or later",
        );
    }
    let asked = context
        .peer
        .create_elicitation(ElicitRequestParams::FormElicitationParams {
            meta: None,
            message,
            requested_schema: ElicitationSchema::new(BTreeMap::new()),
        })
        .await;
    match asked {
        Ok(answer) if answer.action == ElicitationAction::Accept => None,
        Ok(_) => Some(format!(
            "Not done. The user did not confirm it in the dialog. Do not ask again unless the user brings it up. If no dialog appeared, the user can {}.",
            format_terminal_command(action)
        )),
        Err(err) => cannot_ask(&format!("the dialog could not be shown: {err}")),
    }
}

fn has_said_after(store: &Store, shown_at: u64, words: &str) -> anyhow::Result<bool> {
    let said_after = store
        .read_latest_prompt()?
        .is_some_and(|prompt| prompt.at > shown_at);
    Ok(said_after && store.has_latest_prompt_saying(words)?)
}

fn locate_project_dir(store: &Store) -> anyhow::Result<&Path> {
    store
        .locate_root()
        .parent()
        .context("cannot find the project folder of the .vg folder")
}

fn show_the_new_links(store: &Store) -> anyhow::Result<Option<String>> {
    let Ok(review) = crate::new_links::show_new_links(locate_project_dir(store)?, store, None)?
    else {
        return Ok(None);
    };
    if review.groups.iter().all(|group| group.lines.is_empty()) {
        return Ok(None);
    }
    Ok(Some(format!(
        "{}\nShow this numbered list of new links to the user as it is and ask for one sentence: which numbers to add to the spec and which are implementation details. Numbers the user does not name stay for later. When the user answered, call settle_new_links with `words` set to the user's own words and `to_spec` and `detail` set to the numbers the user named. Nothing in this list blocks anything.\n",
        crate::hooks::format_new_links_for_claude(&review)
    )))
}

fn settle_in_conversation(
    store: &Store,
    words: &str,
    to_spec: Vec<usize>,
    detail: Vec<usize>,
) -> anyhow::Result<String> {
    let shown = crate::new_links::read_shown_new_links(store)?;
    if shown.shown.is_empty() {
        return Ok(
            "Refused. No new-link list was shown yet, so the numbers mean nothing. Call vg_review with action list, show the new-link list to the user and wait for the answer. Nothing was written."
                .into(),
        );
    }
    if !has_said_after(store, shown.shown_at, words)? {
        return Ok(
            "Refused. New links are settled only with the user's own words, written after the list was shown. Show the list, wait for the user's answer, then pass that answer in `words` exactly as the user wrote it. Nothing was written. In a terminal the user can run `vg new-links settle --spec <numbers> --detail <numbers>`."
                .into(),
        );
    }
    let lines = crate::new_links::settle_shown_new_links(
        locate_project_dir(store)?,
        store,
        Approver::Conversation,
        words,
        &crate::new_links::NewLinkChoice {
            to_spec,
            detail,
            rest: None,
        },
    )?;
    Ok(format!(
        "{}\nTell the user in one line what was settled.",
        lines.join("\n")
    ))
}

impl VgServer {
    fn open_store(&self) -> anyhow::Result<Store> {
        project::open_existing(self.explicit.as_deref())
    }

    fn format_query(&self, params: QueryParams) -> anyhow::Result<String> {
        let store = self.open_store()?;
        let (gate, memory) = crate::why::load_compiled_graph(&store)?;
        let context = if let Some(file) = params.file.filter(|text| !text.trim().is_empty()) {
            let project_dir = locate_project_dir(&store)?;
            let relative = crate::why::make_project_relative(project_dir, &file);
            if let Some(line) = params.line {
                let (definitions, commit) =
                    crate::why::read_line_context(project_dir, &relative, line)
                        .unwrap_or_else(|_| (Vec::new(), None));
                QueryContext::FileLine {
                    path: relative,
                    line,
                    definitions,
                    commit,
                }
            } else {
                QueryContext::FilePath {
                    path: relative,
                    is_write: false,
                }
            }
        } else if let Some(entity) = params.entity.filter(|text| !text.trim().is_empty()) {
            QueryContext::EntityName { name: entity }
        } else if let Some(text) = params.text.filter(|text| !text.trim().is_empty()) {
            QueryContext::PromptText { text }
        } else {
            anyhow::bail!("give `text`, `entity`, or `file` to query");
        };
        let found = query_graph(&gate, &memory, &context);
        if found.is_empty() {
            return Ok("The project ontology has nothing about this query.".into());
        }
        Ok(crate::graph::format_query_result(&found, &gate))
    }

    fn propose(&self, submission: ProposalSubmission) -> anyhow::Result<String> {
        let store = self.open_store()?;
        let project_dir = locate_project_dir(&store)?.to_owned();
        let report = vg_build::propose(&store, &project_dir, submission, &GateTester)?;
        Ok(crate::commands::format_proposal_report(&report))
    }

    fn put_intent(&self, submission: IntentPutSubmission) -> anyhow::Result<String> {
        let store = self.open_store()?;
        let lines = crate::intent::put_submission(&store, &submission)?;
        Ok(lines.join("\n"))
    }

    fn state(&self, params: StateParams) -> anyhow::Result<String> {
        anyhow::ensure!(
            params.rule.is_none() || params.entity.is_none(),
            "give either `rule` or `entity`, not both"
        );
        let what = if params.rule.is_some() {
            "rule"
        } else if params.entity.is_some() {
            "entity"
        } else {
            "fact"
        };
        let stated = match (params.rule, params.entity) {
            (Some(shape), _) => Stated::Rule(Box::new(RuleDraft {
                statement: params.statement,
                source_path: String::new(),
                quote: params.quote,
                action_name: shape.action_name,
                tool: shape.tool,
                field: shape.field,
                pattern: shape.pattern,
                constraint: shape.constraint,
                param: shape.param,
                values: shape.values,
                predicate: shape.predicate,
                target: shape.target,
                blocked_example: shape.blocked_example,
                allowed_example: shape.allowed_example,
                alternative: shape.alternative,
                anywhere: shape.match_anywhere,
            })),
            (None, Some(entity)) => Stated::Entity {
                label: entity.label,
                aliases: entity.aliases,
                kinds: entity.kinds,
                anchors: entity.anchors,
                quote: params.quote,
            },
            (None, None) => Stated::Fact {
                statement: params.statement,
                quote: params.quote,
                replaces: params.replaces,
                holds_with: params.holds_with,
            },
        };
        let store = self.open_store()?;
        let outcome = vg_build::state(&store, stated, &GateTester)?;
        Ok(match outcome {
            StateOutcome::Published { id } => format!(
                "Published {id}. It is in effect now on this machine. \
Tell the user in one line: the {what} is recorded in `.vg/ontology`, and it reaches teammates when that change is committed and merged through a pull request."
            ),
            StateOutcome::Proposed { id } => format!(
                "The quote is not in what the user wrote, so this was not published. \
It waits for review as {id}. Ask the user to approve it."
            ),
            StateOutcome::KeptBoth { first, second } => format!(
                "Recorded that \"{first}\" and \"{second}\" both hold. vg no longer reports them as two answers."
            ),
            StateOutcome::Dropped { kept, dropped } => format!(
                "Kept {kept} and retired {dropped}. \
Tell the user in one line: the document that still says the retired fact should be corrected."
            ),
        })
    }

    async fn review(
        &self,
        params: ReviewParams,
        context: &RequestContext<RoleServer>,
    ) -> anyhow::Result<String> {
        let store = self.open_store()?;
        let id = || {
            find_pending_id(
                &store,
                params.id.as_deref().context("this action needs an id")?,
            )
        };
        match params.action {
            ReviewAction::List => {
                let pending = store.list_proposals()?;
                let new_links = show_the_new_links(&store)?;
                let batch = vg_build::show_batch_entries(&store)?;
                if pending.is_empty() && batch.is_empty() {
                    return Ok(new_links.unwrap_or_else(|| "Nothing is waiting for review.".into()));
                }
                let mut out = String::new();
                if !batch.is_empty() {
                    out.push_str(&crate::graph::format_batch(&batch));
                    out.push_str(
                        "Show this numbered list to the user as it is. Approving all of it is the default: ask the user to name only the numbers that are wrong. When the user answered, call approve_batch with `words` set to the user's own words and `except` set to those numbers. Nothing in this list can block a tool call.\n",
                    );
                    if crate::graph::has_a_concept_line(&batch) {
                        out.push_str(crate::graph::CONCEPT_ANSWER);
                        out.push('\n');
                    }
                }
                let gate = load_gate_section(&store);
                for proposal in pending
                    .iter()
                    .filter(|proposal| !proposal.item.is_in_a_batch())
                {
                    out.push_str(&describe(&gate, proposal));
                    out.push('\n');
                }
                if let Some(new_links) = new_links {
                    out.push('\n');
                    out.push_str(&new_links);
                }
                Ok(out)
            }
            ReviewAction::ApproveBatch => {
                let words = params.words.as_deref().unwrap_or_default();
                let shown_at = vg_build::read_batch_shown_at(&store)?;
                let Some(shown_at) = shown_at else {
                    return Ok(
                        "Refused. No list was shown yet. Call vg_review with action list, show the list to the user and wait for the answer."
                            .into(),
                    );
                };
                if !has_said_after(&store, shown_at, words)? {
                    return Ok(
                        "Refused. The list is approved only with the user's own words, written after the list was shown. Show the list, wait for the user's answer, then pass that answer in `words` exactly as the user wrote it. In a terminal the user can run `vg review approve --all`."
                            .into(),
                    );
                }
                let outcome = crate::graph::approve_all(
                    &store,
                    Approver::Conversation,
                    params.except.unwrap_or_default(),
                    &params.choose.unwrap_or_default(),
                    words,
                )?;
                Ok(format!(
                    "{}\nTell the user in one line what was approved and that it reaches teammates through a pull request with the `.vg/ontology` change.",
                    crate::graph::format_outcome(&outcome)
                ))
            }
            ReviewAction::SettleNewLinks => settle_in_conversation(
                &store,
                params.words.as_deref().unwrap_or_default(),
                params.to_spec.unwrap_or_default(),
                params.detail.unwrap_or_default(),
            ),
            ReviewAction::ProposeKind => {
                let proposal = vg_build::propose_stated_kind(
                    &store,
                    params.kind.as_deref().unwrap_or_default(),
                    params.description.as_deref().unwrap_or_default(),
                    params.parent.as_deref(),
                    &params.terms.unwrap_or_default(),
                    Approver::Conversation,
                )?;
                Ok(format!(
                    "Waiting in the review list, nothing is approved yet: {}\nCall vg_review with action list, show the list to the user and ask.",
                    proposal.summarize()
                ))
            }
            ReviewAction::Test => {
                let proposal = store.read_proposal(&id()?)?;
                let ProposalItem::Rule { action, rule } = &proposal.item else {
                    anyhow::bail!("this proposal is not a rule. Only rules can be tried.");
                };
                let text = params.text.as_deref().context("test needs `text`")?;
                let gate = load_gate_section(&store);
                Ok(describe_outcome(&gate, action, rule, text))
            }
            ReviewAction::Edit => {
                let id = id()?;
                let edit = RuleEdit {
                    pattern: params.pattern,
                    values: params.values,
                    blocked_example: params.blocked_example,
                    allowed_example: params.allowed_example,
                    alternative: params.alternative,
                    add_exception: params.exception,
                    ..RuleEdit::default()
                };
                anyhow::ensure!(
                    edit != RuleEdit::default(),
                    "edit needs at least one field to change"
                );
                vg_build::edit_proposal(&store, &id, edit, &GateTester)?;
                let gate = load_gate_section(&store);
                Ok(format!(
                    "Saved. The rule passes its self-test. It still waits for the user's approval.\n{}",
                    describe(&gate, &store.read_proposal(&id)?)
                ))
            }
            ReviewAction::Approve => {
                let id = id()?;
                let waiting = store.read_proposal(&id)?;
                let gate = load_gate_section(&store);
                let message = if waiting.item.is_blocking() {
                    format!(
                        "vg: approve this proposed rule? It blocks from now on.\n{}",
                        describe(&gate, &waiting)
                    )
                } else {
                    format!("vg: approve this proposal?\n{}", describe(&gate, &waiting))
                };
                if let Some(refused) = ask_and_refuse(context, "approve", message).await {
                    return Ok(refused);
                }
                let approval = Approval {
                    by: Approver::Conversation,
                    at: read_clock(),
                };
                let proposal = vg_build::approve(&store, &id, approval)?;
                Ok(format!(
                    "Approved and in effect now on this machine: {}\n\
Tell the user in one line that it reaches teammates through a pull request with the `.vg/ontology` change.",
                    proposal.summarize()
                ))
            }
            ReviewAction::Reject => {
                let proposal = vg_build::reject(&store, &id()?, Approver::Conversation)?;
                Ok(format!("Rejected: {}", proposal.summarize()))
            }
        }
    }

    async fn handle_rule(
        &self,
        params: RuleParams,
        context: &RequestContext<RoleServer>,
    ) -> anyhow::Result<String> {
        let store = self.open_store()?;
        let ontology = store.load()?;
        let id = || {
            find_rule_id(
                &ontology,
                params.id.as_deref().context("this action needs an id")?,
            )
        };
        let read_text = || params.text.as_deref().context("this action needs `text`");
        match params.action {
            RuleAction::List => {
                if ontology.rules.is_empty() {
                    return Ok(
                        "No rule is published. To record a rule the user states, call vg_state."
                            .into(),
                    );
                }
                let gate = load_gate_section(&store);
                let mut out = String::new();
                for (id, info) in &ontology.rules {
                    out.push_str(&format!("[{id}] {}\n", info.statement));
                    match format_published(&ontology, id) {
                        Ok((action, rule)) => {
                            out.push_str(&format_rule_lines(&gate, &action, &rule))
                        }
                        Err(_) => out.push_str("    incomplete rule record in rules.jsonl"),
                    }
                    out.push('\n');
                }
                Ok(out)
            }
            RuleAction::Test => {
                let gate = load_gate_section(&store);
                let (action, rule) = format_published(&ontology, &id()?)?;
                Ok(describe_outcome(&gate, &action, &rule, read_text()?))
            }
            RuleAction::Fix => {
                let id = id()?;
                let wrongly_blocked = read_text()?;
                let gate = load_gate_section(&store);
                let (action, rule) = format_published(&ontology, &id)?;
                if describe_outcome(&gate, &action, &rule, wrongly_blocked) != "blocked" {
                    return Ok(format!(
                        "Rule {id} does not block that text, so there is nothing to fix in it. Use action test to find the rule that does."
                    ));
                }
                if params.exception.is_none() && params.pattern.is_none() && params.values.is_none()
                {
                    return Ok(
                        "Not changed. fix needs an `exception` for what the rule must let pass, or new `values`."
                            .into(),
                    );
                }
                if let Some(pattern) = &params.pattern
                    && pattern.chars().count() > vg_build::MAX_EXCEPTION_CHARS
                {
                    return Ok(format!(
                        "Not changed. The new pattern has more than {} characters, too long for the user to check. Leave the pattern as it is and give a short `exception` for what the rule must let pass.",
                        vg_build::MAX_EXCEPTION_CHARS
                    ));
                }
                let edit = RuleEdit {
                    pattern: params.pattern.clone(),
                    values: params.values.clone(),
                    alternative: params.alternative,
                    also_allow: Some(wrongly_blocked.to_owned()),
                    add_exception: params.exception.clone(),
                    ..RuleEdit::default()
                };
                let (_, changed) = match vg_build::preview_rule_edit(
                    &store,
                    &id,
                    edit.clone(),
                    &GateTester,
                ) {
                    Ok(changed) => changed,
                    Err(err) => {
                        return Ok(format!(
                            "Not changed, and the user was not asked: {err}. Give an `exception` that matches the text and not the rule's own example."
                        ));
                    }
                };
                let mut message = format!(
                    "vg: change rule `{id}`?\nIt will allow: {}\nIt keeps blocking: {}",
                    shorten_for_dialog(wrongly_blocked),
                    shorten_for_dialog(&changed.blocked_example),
                );
                if let Some(exception) = &params.exception {
                    message.push_str(&format!("\nNew exception: {exception}"));
                }
                if let Some(pattern) = &params.pattern {
                    message.push_str(&format!("\nNew pattern: {pattern}"));
                }
                if let Some(values) = &params.values {
                    message.push_str(&format!("\nNew values: {}", values.join(", ")));
                }
                let sharing = vg_build::list_rules_sharing_action(&store, &id)?;
                if !sharing.is_empty() {
                    let names: Vec<String> = sharing.iter().map(ToString::to_string).collect();
                    message.push_str(&format!(
                        "\nThe same change applies to: {}",
                        names.join(", ")
                    ));
                }
                if let Some(refused) = ask_and_refuse(context, "fix", message).await {
                    return Ok(refused);
                }
                vg_build::edit_rule(&store, &id, edit, &GateTester)?;
                let gate = load_gate_section(&store);
                let (action, rule) = format_published(&store.load()?, &id)?;
                Ok(format!(
                    "Fixed. The rule still blocks its example and now allows the text it blocked by mistake.\n{}\n\
Run the blocked call again. Tell the user in one line that the fix reaches teammates through a pull request.",
                    format_rule_lines(&gate, &action, &rule)
                ))
            }
            RuleAction::AllowOnce => {
                let wanted = read_text()?;
                let verdicts = store.read_recent_verdicts(RECENT_VERDICTS)?;
                let recent = verdicts.iter().rev().find(|record| {
                    matches!(record.verdict, Verdict::Deny { .. })
                        && record.call.input.as_object().is_some_and(|fields| {
                            fields.values().any(|value| value.as_str() == Some(wanted))
                        })
                });
                let blocked = match recent {
                    Some(record) => Some((record.call.tool.clone(), record.verdict.clone())),
                    None => find_block_of_text(&store, &ontology, wanted)?,
                };
                let Some((tool, Verdict::Deny { violations })) = blocked else {
                    return Ok(
                        "Not needed. No rule blocks a call with exactly this text, so run it. If it was blocked, give the text of the call exactly as it was blocked."
                            .into(),
                    );
                };
                let mut message = format!(
                    "vg: let this blocked call run one time? The rule stays as it is.\nCall: {}",
                    shorten_for_dialog(wanted)
                );
                for violation in &violations {
                    message.push_str(&format!("\nRule: {}", violation.statement));
                }
                if let Some(refused) = ask_and_refuse(context, "allow_once", message).await {
                    return Ok(refused);
                }
                store.allow_once(&tool, wanted)?;
                Ok(
                    "Allowed once. Run exactly the same call again within ten minutes. It is recorded in the change log. The rule itself is unchanged."
                        .into(),
                )
            }
        }
    }
}

fn format_result(result: anyhow::Result<String>) -> String {
    result.unwrap_or_else(|err| format!("vg error: {err:#}"))
}

#[tool_router]
impl VgServer {
    #[tool(
        name = "vg_query",
        description = "Unified memory query over the compiled project knowledge graph. Pass `text` (prompt/free text), `entity` (entity name/id/alias/anchor), or `file` (with optional `line`) to retrieve matching entities with inferred kinds, rules, approved spec invariants/decisions/relations, 1-2 hop facts, inferred triples, conflicts, and Vault pages."
    )]
    async fn serve_query(&self, Parameters(params): Parameters<QueryParams>) -> String {
        format_result(self.format_query(params))
    }

    #[tool(
        name = "vg_propose",
        description = "Submit structured ontology proposals extracted from project documents or code: entities (with aliases, kinds, anchors and evidence quote), kinds (with optional parent), relation schemas (with domain/range/inverse/forbidden), facts, rules (with self-test examples) and entity merges. vg mechanically verifies quotes, schemas and rule self-tests and queues valid items for human approval."
    )]
    async fn serve_propose(
        &self,
        Parameters(submission): Parameters<ProposalSubmission>,
    ) -> String {
        format_result(self.propose(submission))
    }

    #[tool(
        name = "vg_state",
        description = "Record a project rule, fact or entity the user stated in this conversation, so that vg enforces or remembers it from now on. This is the tool for \"make this a project rule\". It is published at once when the quote is found in the user's own messages. Otherwise it waits for review. When the user corrects a fact vg showed, give the old fact in replaces. When vg showed two answers and the user says which one holds, give the fact that holds in statement, exactly as shown, and the other in replaces. When the user says both hold, give the other in holds_with."
    )]
    async fn serve_state(&self, Parameters(params): Parameters<StateParams>) -> String {
        format_result(self.state(params))
    }

    #[tool(
        name = "vg_review",
        description = "Review proposals submitted via vg_propose or vg_state that wait for human decision. list shows kinds, relation schemas and unbound concepts as one numbered batch list, and entities, facts, merges and rules one by one. approve_batch approves the numbered list with the user's own words, minus the numbers the user named, and binds a concept to an entity or new entity. list also shows the numbered new links between concepts that no spec names, and settle_new_links records the user's one-sentence answer about them. propose_kind puts a kind the user named (\"postgres and mysql are databases\") into that list. Single items: test or edit a pending rule, or approve or reject any proposal. vg asks the user to confirm single-item approval in a dialog."
    )]
    async fn serve_review_tool(
        &self,
        Parameters(params): Parameters<ReviewParams>,
        context: RequestContext<RoleServer>,
    ) -> String {
        format_result(self.review(params, &context).await)
    }

    #[tool(
        name = "vg_rule",
        description = "Published rules: list them, try one on a text, fix one that blocked a call by mistake, or let one blocked call pass once. vg asks the user to confirm fix and allow_once in a dialog. Call them when the user asked for it. To add a new rule use vg_state."
    )]
    async fn serve_rule(
        &self,
        Parameters(params): Parameters<RuleParams>,
        context: RequestContext<RoleServer>,
    ) -> String {
        format_result(self.handle_rule(params, &context).await)
    }

    #[tool(
        name = "vg_intent_put",
        description = "Create or upsert lightweight spec blocks (D, I, A, M, etc.) directly in `.vg/ontology/intent/<spec>.json` without running bake, report M-block frame checks, auto-create or anchor-enrich entities from M blocks, and recompile `.vg/cache/graph.idx`."
    )]
    async fn serve_intent_put(
        &self,
        Parameters(submission): Parameters<IntentPutSubmission>,
    ) -> String {
        format_result(self.put_intent(submission))
    }
}

#[tool_handler(
    name = "vg",
    instructions = "vg checks Claude's tool calls against the rules of this project. When reading project docs or code to extract entities, kinds, relations, facts, rules or merges, submit them with vg_propose for mechanical checks and review. When registering or updating lightweight design specs or invariants directly without bake, call vg_intent_put. When the user states a project rule, fact or entity (\"never ...\", \"always ...\", \"우리 팀 규칙\"), record it with vg_state: do not write it to CLAUDE.md or a memory file instead. When the user says a fact vg showed is wrong or out of date, record what the user says with vg_state and name the old fact in replaces. When a call was blocked and the user says the rule is wrong, fix it with vg_rule. When the user says to allow the blocked call once, use vg_rule with action allow_once. When the user wants to see or decide what waits for review, use vg_review. When the user says what kind of thing some entities are, use vg_review with action propose_kind. Before changing code that belongs to a named part of the project, such as a service or file, call vg_query with `text`, `entity`, or `file`: it returns the rules, spec promises, facts, conflicts and past decisions about it."
)]
impl ServerHandler for VgServer {
    fn supported_protocol_versions(&self) -> Cow<'static, [ProtocolVersion]> {
        Cow::Borrowed(ProtocolVersion::known_up_to(&ProtocolVersion::V_2025_11_25))
    }
}

pub(crate) fn serve(explicit: Option<&Path>) -> anyhow::Result<()> {
    let server = VgServer {
        explicit: explicit.map(Path::to_owned),
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("cannot start the async runtime")?;
    runtime.block_on(async {
        let service = server
            .serve(rmcp::transport::stdio())
            .await
            .context("cannot start the MCP server")?;
        service
            .waiting()
            .await
            .context("the MCP server stopped with an error")?;
        Ok(())
    })
}
