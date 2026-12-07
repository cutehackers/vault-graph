use std::path::{Path, PathBuf};

use anyhow::Context as _;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::{ServiceExt as _, schemars, tool, tool_router};
use serde::Deserialize;
use vg_build::{StateOutcome, Stated};
use vg_model::{Approval, Approver, ConstraintKind, ProposalId, RuleDraft};
use vg_store::{Store, now};
use vg_verify::lookup;

use crate::project;
use crate::rules::{describe, pending_id};
use crate::tester::GateTester;

/// Words in the user's latest prompt that count as an approval.
/// See docs/decisions/0021-approval-in-conversation.md.
const APPROVAL_WORDS: [&str; 2] = ["승인", "approve"];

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
    /// Regular expression (Rust regex syntax) that recognizes the tool call. Use named groups for parameters.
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
    Approve,
    Reject,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct ReviewParams {
    /// What to do.
    action: ReviewAction,
    /// Proposal id. Needed for approve and reject.
    #[serde(default)]
    id: Option<String>,
}

#[derive(Debug, Clone)]
struct VgServer {
    explicit: Option<PathBuf>,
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
        }
        for fact in &found.facts {
            out.push_str(&format!("fact: {}\n", fact.statement));
        }
        Ok(out)
    }

    fn state(&self, params: StateParams) -> anyhow::Result<String> {
        let stated = match params.rule {
            None => Stated::Fact {
                statement: params.statement,
                quote: params.quote,
            },
            Some(shape) => Stated::Rule(RuleDraft {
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
            }),
        };
        Ok(
            match vg_build::state(&self.store()?, stated, &GateTester)? {
                StateOutcome::Published { id } => format!("Published {id}. It is in effect now."),
                StateOutcome::Proposed { id } => format!(
                    "The quote is not in what the user wrote, so this was not published. \
It waits for review as {id}. Ask the user to approve it."
                ),
            },
        )
    }

    fn review(&self, params: &ReviewParams) -> anyhow::Result<String> {
        let store = self.store()?;
        let id = || -> anyhow::Result<ProposalId> {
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
            ReviewAction::Approve => {
                let latest = store
                    .latest_prompt()?
                    .map(|record| record.prompt.to_lowercase());
                let approved = latest
                    .is_some_and(|prompt| APPROVAL_WORDS.iter().any(|word| prompt.contains(word)));
                if !approved {
                    return Ok(
                        "Refused. The user's latest message does not approve. Ask the user, or \
tell them to run `vg review approve <id>` in a terminal."
                            .into(),
                    );
                }
                let approval = Approval {
                    by: Approver::Conversation,
                    at: now(),
                };
                let proposal = vg_build::approve(&store, &id()?, approval)?;
                Ok(format!(
                    "Approved and in effect now: {}",
                    proposal.summary()
                ))
            }
            ReviewAction::Reject => {
                let proposal = vg_build::reject(&store, &id()?)?;
                Ok(format!("Rejected: {}", proposal.summary()))
            }
        }
    }
}

fn text(result: anyhow::Result<String>) -> String {
    result.unwrap_or_else(|err| format!("vg error: {err:#}"))
}

#[tool_router(server_handler)]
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
        description = "Record a fact or a rule the user stated in this conversation. It is published at once when the quote is found in the user's own messages. Otherwise it waits for review."
    )]
    async fn vg_state(&self, Parameters(params): Parameters<StateParams>) -> String {
        text(self.state(params))
    }

    #[tool(
        name = "vg_review",
        description = "List the proposals that wait for the user's approval, or approve or reject one. Approve only after the user said so in their latest message."
    )]
    async fn vg_review(&self, Parameters(params): Parameters<ReviewParams>) -> String {
        text(self.review(&params))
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
