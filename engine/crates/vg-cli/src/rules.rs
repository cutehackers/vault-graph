//! The review queue and the published rules, as a person sees them.

use std::path::Path;

use anyhow::Context as _;
use vg_build::{RuleEdit, RuleTester as _};
use vg_model::{
    ActionDef, Approval, Approver, Constraint, Proposal, ProposalId, ProposalItem, Published, Rule,
    RuleId,
};
use vg_store::{Ontology, now};

use crate::tester::GateTester;
use crate::{EditArgs, ReviewAction, RulesAction, project};

fn constraint_text(constraint: &Constraint) -> String {
    match constraint {
        Constraint::Never => "always forbidden".into(),
        Constraint::ParamNotIn { param, values } => {
            format!("forbidden when `{param}` is one of: {}", values.join(", "))
        }
        Constraint::ParamIn { param, values } => {
            format!(
                "allowed only when `{param}` is one of: {}",
                values.join(", ")
            )
        }
    }
}

/// Tries the rule on a text and says the outcome in one word.
fn outcome(action: &ActionDef, rule: &Rule, text: &str) -> String {
    match GateTester.blocks(action, rule, text) {
        Ok(true) => "blocked".into(),
        Ok(false) => "allowed".into(),
        Err(err) => format!("cannot be tried: {err}"),
    }
}

/// The lines that show what a rule does: its quote, what it matches, and its
/// examples, each tried right now.
fn rule_lines(action: &ActionDef, rule: &Rule) -> String {
    let mut out = format!(
        "    quote: \"{}\" ({})\n    matches: {} calls whose `{}` matches /{}/\n    constraint: {}",
        rule.evidence.quote,
        rule.evidence.source.label(),
        action.tool,
        action.field,
        action.pattern,
        constraint_text(&rule.constraint),
    );
    for (name, example) in [
        ("must block", &rule.blocked_example),
        ("must allow", &rule.allowed_example),
    ] {
        if example.trim().is_empty() {
            out.push_str(&format!("\n    {name}: (no example)"));
        } else {
            out.push_str(&format!(
                "\n    {name}: `{example}` -> {} now",
                outcome(action, rule, example)
            ));
        }
    }
    out
}

/// One block of text that describes a pending proposal to a person.
pub(crate) fn describe(proposal: &Proposal) -> String {
    match &proposal.item {
        ProposalItem::Rule { action, rule } => format!(
            "[{}] {}\n{}",
            proposal.id,
            proposal.summary(),
            rule_lines(action, rule)
        ),
        ProposalItem::Fact { fact } => format!(
            "[{}] {}\n    quote: \"{}\" ({})",
            proposal.id,
            proposal.summary(),
            fact.evidence.quote,
            fact.evidence.source.label(),
        ),
    }
}

fn edit_of(args: EditArgs) -> anyhow::Result<RuleEdit> {
    let edit = RuleEdit {
        pattern: args.pattern,
        values: args.values,
        blocked_example: args.blocked_example,
        allowed_example: args.allowed_example,
    };
    anyhow::ensure!(
        edit != RuleEdit::default(),
        "nothing to change. Give --pattern, --values, --blocked-example or --allowed-example."
    );
    Ok(edit)
}

pub(crate) fn review(explicit: Option<&Path>, action: ReviewAction) -> anyhow::Result<()> {
    let store = project::open_existing(explicit)?;
    match action {
        ReviewAction::List => {
            let pending = store.proposals()?;
            if pending.is_empty() {
                println!("Nothing is waiting for review.");
                return Ok(());
            }
            for proposal in &pending {
                println!("{}\n", describe(proposal));
            }
            println!(
                "Try a command:  vg review test <id> '<text>'\n\
Fix a rule:     vg review edit <id> --pattern '<regex>'\n\
Decide:         vg review approve <id>   or   vg review reject <id>"
            );
        }
        ReviewAction::Approve { id } => {
            let approval = Approval {
                by: Approver::Terminal,
                at: now(),
            };
            let proposal = vg_build::approve(&store, &ProposalId::new(&id)?, approval)?;
            println!("Approved {}. It is in effect now.", proposal.summary());
        }
        ReviewAction::Reject { id } => {
            let proposal = vg_build::reject(&store, &ProposalId::new(&id)?)?;
            println!("Rejected {}", proposal.summary());
        }
        ReviewAction::Test { id, text } => {
            let proposal = store.proposal(&ProposalId::new(&id)?)?;
            let ProposalItem::Rule { action, rule } = &proposal.item else {
                anyhow::bail!("{id} is a fact. Only rules can be tried.");
            };
            println!("{}", outcome(action, rule, &text));
        }
        ReviewAction::Edit { id, edit } => {
            let id = ProposalId::new(&id)?;
            vg_build::edit_proposal(&store, &id, edit_of(edit)?, &GateTester)?;
            println!(
                "Saved. The rule passes its self-test.\n{}",
                describe(&store.proposal(&id)?)
            );
        }
    }
    Ok(())
}

/// The rule and action of a published rule the engine wrote.
fn published(ontology: &Ontology, id: &RuleId) -> anyhow::Result<(ActionDef, Rule)> {
    let info = ontology
        .rules
        .get(id)
        .with_context(|| format!("no published rule {id}. Run `vg rules` to see the ids."))?;
    let rule = info.rule.clone().with_context(|| {
        format!("{id} is a hand-written shape. Try it with `vg check`, change it in rules.ttl.")
    })?;
    let action = ontology
        .actions
        .iter()
        .map(Published::get)
        .find(|action| action.id == rule.action)
        .cloned()
        .with_context(|| format!("the action of {id} is missing from actions.ttl"))?;
    Ok((action, rule))
}

pub(crate) fn rules(explicit: Option<&Path>, action: RulesAction) -> anyhow::Result<()> {
    let store = project::open_existing(explicit)?;
    match action {
        RulesAction::List => {
            let ontology = store.load()?;
            if ontology.rules.is_empty() {
                println!("No rule is published.");
            }
            for (id, info) in &ontology.rules {
                println!("[{id}] {}", info.statement);
                match published(&ontology, id) {
                    Ok((action, rule)) => println!("{}\n", rule_lines(&action, &rule)),
                    Err(_) => println!("    hand-written shape in rules.ttl\n"),
                }
            }
        }
        RulesAction::Test { id, text } => {
            let (action, rule) = published(&store.load()?, &RuleId::new(&id)?)?;
            println!("{}", outcome(&action, &rule, &text));
        }
        RulesAction::Edit { id, edit } => {
            let id = RuleId::new(&id)?;
            vg_build::edit_rule(&store, &id, edit_of(edit)?, &GateTester)?;
            let (action, rule) = published(&store.load()?, &id)?;
            println!(
                "Saved. The rule passes its self-test and is in effect now.\n{}",
                rule_lines(&action, &rule)
            );
        }
        RulesAction::Retire { id } => {
            vg_build::retire_rule(&store, &RuleId::new(&id)?)?;
            println!("Retired {id}. It blocks nothing from now on.");
        }
    }
    Ok(())
}
