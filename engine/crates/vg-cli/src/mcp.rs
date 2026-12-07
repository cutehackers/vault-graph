use std::path::{Path, PathBuf};

use anyhow::Context as _;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::{ServerHandler, ServiceExt as _, schemars, tool, tool_handler, tool_router};
use serde::Deserialize;
use vg_build::{RuleEdit, StateOutcome, Stated};
use vg_model::{Approval, Approver, ConstraintKind, ProposalItem, RuleDraft, Verdict};
use vg_store::{Store, now};
use vg_verify::lookup;

use crate::consent;
use crate::project;
use crate::rules::{describe, outcome, pending_id, published, rule_id, rule_lines};
use crate::tester::GateTester;

/// How many of the newest verdicts are searched for a blocked call.
const RECENT_VERDICTS: usize = 50;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct LookupParams {
    /// Text to search for terms of the project ontology.
    text: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct RuleShape {
    /// Short name of the action the rule is about, for example `git force push`.
    action_name: String,
    /// Claude Code tool that performs the action, for example `Bash`.
    tool: String,
    /// Input field of the tool that holds the text to match, for example `command`.
    field: String,
    /// Regular expression (Rust regex syntax) that recognizes the tool call. For Bash it is matched where a command starts, so begin it with the command name, for example `git\s+push`. Use named groups for parameters.
    pattern: String,
    /// The kind of constraint.
    constraint: ConstraintKind,
    /// Parameter the constraint is about: a named group of `pattern`. Empty for `never`.
    #[serde(default)]
    param: String,
    /// Values of the parameter. Empty for `never`.
    #[serde(default)]
    values: Vec<String>,
    /// One realistic content of `field` that the rule must block. The engine tries the rule on it and refuses a rule that does not block it.
    blocked_example: String,
    /// A similar content of `field` that must stay allowed. May be empty.
    #[serde(default)]
    allowed_example: String,
    /// What to do instead of the forbidden action, as one sentence. Claude reads it when the rule blocks a call. Empty when the user named nothing.
    #[serde(default)]
    alternative: String,
    /// Leave this false for a command. The pattern then matches only where a command starts (also after `&&`, `;`, `|`, `sudo` or `VAR=x`), so `echo`, `grep` or a commit message that only mentions the text is not blocked. Set true only when the forbidden text is an argument inside another command, such as SQL given to `psql -c`.
    #[serde(default)]
    match_anywhere: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct StateParams {
    /// The fact or rule as one sentence.
    statement: String,
    /// The user's exact words that state it, copied from the user's message.
    quote: String,
    /// Give this only for a rule that should block tool calls. Leave it out for a fact.
    #[serde(default)]
    rule: Option<RuleShape>,
}

#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
enum ReviewAction {
    List,
    Test,
    Edit,
    Approve,
    Reject,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct ReviewParams {
    /// list: show what waits. test: try a pending rule on `text`. edit: change a pending rule. approve, reject: decide.
    action: ReviewAction,
    /// Proposal id, or the start of it. Needed for everything but list.
    #[serde(default)]
    id: Option<String>,
    /// For test: the content of the tool's input field to try, for example a shell command.
    #[serde(default)]
    text: Option<String>,
    /// For edit: new regular expression.
    #[serde(default)]
    pattern: Option<String>,
    /// For edit: new values of the constraint.
    #[serde(default)]
    values: Option<Vec<String>>,
    /// For edit: new text the rule must block.
    #[serde(default)]
    blocked_example: Option<String>,
    /// For edit: new text the rule must let pass.
    #[serde(default)]
    allowed_example: Option<String>,
    /// For edit: new sentence that says what to do instead.
    #[serde(default)]
    alternative: Option<String>,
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
    /// list: show the published rules. test: try a rule on `text`. fix: narrow a rule that blocked `text` by mistake. allow_once: let the blocked call `text` pass one time.
    action: RuleAction,
    /// Rule id, or the start of it. Needed for test and fix.
    #[serde(default)]
    id: Option<String>,
    /// test: the text to try. fix: the exact text that was blocked by mistake. allow_once: the exact text of the blocked call.
    #[serde(default)]
    text: Option<String>,
    /// For fix: the narrower regular expression.
    #[serde(default)]
    pattern: Option<String>,
    /// For fix: new values of the constraint.
    #[serde(default)]
    values: Option<Vec<String>>,
    /// For fix: new sentence that says what to do instead.
    #[serde(default)]
    alternative: Option<String>,
}

#[derive(Debug, Clone)]
struct VgServer {
    explicit: Option<PathBuf>,
}

/// True when the user confirmed exactly this request in the permission
/// prompt the PreToolUse hook opened. Uses the confirmation up.
fn confirmed(
    store: &Store,
    action: &str,
    id: Option<&str>,
    text: Option<&str>,
    pattern: Option<&str>,
    values: Option<&[String]>,
) -> anyhow::Result<bool> {
    let input = serde_json::json!({ "id": id, "text": text, "pattern": pattern, "values": values });
    Ok(store.take_consent(&consent::key(action, &input))?)
}

/// The refusal when no permission prompt was shown for the call.
fn not_confirmed(action: &str) -> String {
    format!(
        "Refused. The user confirms this in a Claude Code permission prompt that the vg hook opens, and no prompt was shown for this call. \
The hooks of this project are not active in this session. Ask the user to {}.",
        consent::in_a_terminal(action)
    )
}

impl VgServer {
    fn store(&self) -> anyhow::Result<Store> {
        project::open_existing(self.explicit.as_deref())
    }

    fn lookup_text(&self, text: &str) -> anyhow::Result<String> {
        let found = lookup(&self.store()?.load()?, text);
        if found.is_empty() {
            return Ok("The project ontology has nothing about this text.".into());
        }
        let mut out = String::new();
        for concept in &found.concepts {
            out.push_str(&format!(
                "concept: {} (also: {})\n",
                concept.label,
                concept.aliases.join(", ")
            ));
        }
        for rule in &found.rules {
            out.push_str(&format!("rule: {}\n", rule.statement));
            if let Some(evidence) = &rule.evidence {
                out.push_str(&format!(
                    "  evidence: \"{}\" ({})\n",
                    evidence.quote,
                    evidence.source.label()
                ));
            }
            if let Some(alternative) = &rule.alternative {
                out.push_str(&format!("  instead: {alternative}\n"));
            }
        }
        for fact in &found.facts {
            out.push_str(&format!("fact: {}\n", fact.statement));
        }
        Ok(out)
    }

    fn state(&self, params: StateParams) -> anyhow::Result<String> {
        let is_rule = params.rule.is_some();
        let stated = match params.rule {
            None => Stated::Fact {
                statement: params.statement,
                quote: params.quote,
            },
            Some(shape) => Stated::Rule(Box::new(RuleDraft {
                statement: params.statement,
                quote: params.quote,
                action_name: shape.action_name,
                tool: shape.tool,
                field: shape.field,
                pattern: shape.pattern,
                constraint: shape.constraint,
                param: shape.param,
                values: shape.values,
                blocked_example: shape.blocked_example,
                allowed_example: shape.allowed_example,
                alternative: shape.alternative,
                anywhere: shape.match_anywhere,
            })),
        };
        Ok(
            match vg_build::state(&self.store()?, stated, &GateTester)? {
                StateOutcome::Published { id } => {
                    let what = if is_rule { "rule" } else { "fact" };
                    format!(
                        "Published {id}. It is in effect now on this machine. \
Tell the user in one line: the {what} is recorded in `.vg/ontology`, and it reaches teammates when that change is committed and merged through a pull request."
                    )
                }
                StateOutcome::Proposed { id } => format!(
                    "The quote is not in what the user wrote, so this was not published. \
It waits for review as {id}. Ask the user to approve it."
                ),
            },
        )
    }

    fn review(&self, params: ReviewParams) -> anyhow::Result<String> {
        let store = self.store()?;
        let id = || {
            pending_id(
                &store,
                params.id.as_deref().context("this action needs an id")?,
            )
        };
        match params.action {
            ReviewAction::List => {
                let pending = store.proposals()?;
                if pending.is_empty() {
                    return Ok("Nothing is waiting for review.".into());
                }
                Ok(pending.iter().map(describe).collect::<Vec<_>>().join("\n"))
            }
            ReviewAction::Test => {
                let proposal = store.proposal(&id()?)?;
                let ProposalItem::Rule { action, rule } = &proposal.item else {
                    anyhow::bail!("this proposal is a fact. Only rules can be tried.");
                };
                let text = params.text.as_deref().context("test needs `text`")?;
                Ok(outcome(action, rule, text))
            }
            ReviewAction::Edit => {
                let id = id()?;
                let edit = RuleEdit {
                    pattern: params.pattern,
                    values: params.values,
                    blocked_example: params.blocked_example,
                    allowed_example: params.allowed_example,
                    alternative: params.alternative,
                    ..RuleEdit::default()
                };
                anyhow::ensure!(
                    edit != RuleEdit::default(),
                    "edit needs at least one field to change"
                );
                vg_build::edit_proposal(&store, &id, edit, &GateTester)?;
                Ok(format!(
                    "Saved. The rule passes its self-test. It still waits for the user's approval.\n{}",
                    describe(&store.proposal(&id)?)
                ))
            }
            ReviewAction::Approve => {
                if !confirmed(
                    &store,
                    "approve",
                    params.id.as_deref(),
                    params.text.as_deref(),
                    params.pattern.as_deref(),
                    params.values.as_deref(),
                )? {
                    return Ok(not_confirmed("approve"));
                }
                let approval = Approval {
                    by: Approver::Conversation,
                    at: now(),
                };
                let proposal = vg_build::approve(&store, &id()?, approval)?;
                Ok(format!(
                    "Approved and in effect now on this machine: {}\n\
Tell the user in one line that it reaches teammates through a pull request with the `.vg/ontology` change.",
                    proposal.summary()
                ))
            }
            ReviewAction::Reject => {
                let proposal = vg_build::reject(&store, &id()?)?;
                Ok(format!("Rejected: {}", proposal.summary()))
            }
        }
    }

    fn rule(&self, params: RuleParams) -> anyhow::Result<String> {
        let store = self.store()?;
        let ontology = store.load()?;
        let id = || {
            rule_id(
                &ontology,
                params.id.as_deref().context("this action needs an id")?,
            )
        };
        let text = || params.text.as_deref().context("this action needs `text`");
        match params.action {
            RuleAction::List => {
                if ontology.rules.is_empty() {
                    return Ok(
                        "No rule is published. To record a rule the user states, call vg_state."
                            .into(),
                    );
                }
                let mut out = String::new();
                for (id, info) in &ontology.rules {
                    out.push_str(&format!("[{id}] {}\n", info.statement));
                    match published(&ontology, id) {
                        Ok((action, rule)) => out.push_str(&rule_lines(&action, &rule)),
                        Err(_) => out.push_str("    hand-written shape in rules.ttl"),
                    }
                    out.push('\n');
                }
                Ok(out)
            }
            RuleAction::Test => {
                let (action, rule) = published(&ontology, &id()?)?;
                Ok(outcome(&action, &rule, text()?))
            }
            RuleAction::Fix => {
                if !confirmed(
                    &store,
                    "fix",
                    params.id.as_deref(),
                    params.text.as_deref(),
                    params.pattern.as_deref(),
                    params.values.as_deref(),
                )? {
                    return Ok(not_confirmed("fix"));
                }
                let id = id()?;
                let wrongly_blocked = text()?;
                let (action, rule) = published(&ontology, &id)?;
                if outcome(&action, &rule, wrongly_blocked) != "blocked" {
                    return Ok(format!(
                        "Rule {id} does not block that text, so there is nothing to fix in it. Use action test to find the rule that does."
                    ));
                }
                anyhow::ensure!(
                    params.pattern.is_some() || params.values.is_some(),
                    "fix needs a narrower `pattern` or new `values`"
                );
                let edit = RuleEdit {
                    pattern: params.pattern,
                    values: params.values,
                    alternative: params.alternative,
                    also_allow: Some(wrongly_blocked.to_owned()),
                    ..RuleEdit::default()
                };
                // The edit is saved only when the rule still blocks its own
                // example and now lets the wrongly blocked text pass.
                vg_build::edit_rule(&store, &id, edit, &GateTester)?;
                let (action, rule) = published(&store.load()?, &id)?;
                Ok(format!(
                    "Fixed. The rule still blocks its example and now allows the text it blocked by mistake.\n{}\n\
Run the blocked call again. Tell the user in one line that the fix reaches teammates through a pull request.",
                    rule_lines(&action, &rule)
                ))
            }
            RuleAction::AllowOnce => {
                if !confirmed(
                    &store,
                    "allow_once",
                    params.id.as_deref(),
                    params.text.as_deref(),
                    params.pattern.as_deref(),
                    params.values.as_deref(),
                )? {
                    return Ok(not_confirmed("allow_once"));
                }
                let wanted = text()?;
                let verdicts = store.verdicts()?;
                let blocked = verdicts.iter().rev().take(RECENT_VERDICTS).find(|record| {
                    matches!(record.verdict, Verdict::Deny { .. })
                        && record.call.input.as_object().is_some_and(|fields| {
                            fields.values().any(|value| value.as_str() == Some(wanted))
                        })
                });
                let Some(blocked) = blocked else {
                    return Ok(
                        "Refused. No recently blocked call has exactly this text. Give the text of the call exactly as it was blocked."
                            .into(),
                    );
                };
                store.allow_once(&blocked.call.tool, wanted)?;
                Ok(
                    "Allowed once. Run exactly the same call again within ten minutes. It is recorded in the change log. The rule itself is unchanged."
                        .into(),
                )
            }
        }
    }
}

fn text(result: anyhow::Result<String>) -> String {
    result.unwrap_or_else(|err| format!("vg error: {err:#}"))
}

#[tool_router]
impl VgServer {
    #[tool(
        name = "vg_lookup",
        description = "Find the terms of the project ontology in a text. Returns the concepts, the rules that mention them and the facts."
    )]
    async fn vg_lookup(&self, Parameters(params): Parameters<LookupParams>) -> String {
        text(self.lookup_text(&params.text))
    }

    #[tool(
        name = "vg_state",
        description = "Record a project rule or fact the user stated in this conversation, so that vg enforces it from now on. This is the tool for \"make this a project rule\". It is published at once when the quote is found in the user's own messages. Otherwise it waits for review."
    )]
    async fn vg_state(&self, Parameters(params): Parameters<StateParams>) -> String {
        text(self.state(params))
    }

    #[tool(
        name = "vg_review",
        description = "Rules a model proposed and the user has not decided on: list them, try one on a text, edit one, approve or reject. Claude Code asks the user to confirm an approval."
    )]
    async fn vg_review(&self, Parameters(params): Parameters<ReviewParams>) -> String {
        text(self.review(params))
    }

    #[tool(
        name = "vg_rule",
        description = "Published rules: list them, try one on a text, fix one that blocked a call by mistake, or let one blocked call pass once. Claude Code asks the user to confirm fix and allow_once. Call them when the user asked for it. To add a new rule use vg_state."
    )]
    async fn vg_rule(&self, Parameters(params): Parameters<RuleParams>) -> String {
        text(self.rule(params))
    }
}

// Claude Code shows these instructions even while the tools themselves are
// not loaded yet, so they say which tool belongs to which moment.
#[tool_handler(
    name = "vg",
    instructions = "vg checks Claude's tool calls against the rules of this project. When the user states a project rule or fact (\"never ...\", \"always ...\", \"우리 팀 규칙\"), record it with vg_state: do not write it to CLAUDE.md or a memory file instead. When a call was blocked and the user says the rule is wrong, fix it with vg_rule. When the user says to allow the blocked call once, use vg_rule with action allow_once. When the user wants to see or decide rules waiting for review, use vg_review."
)]
impl ServerHandler for VgServer {}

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
