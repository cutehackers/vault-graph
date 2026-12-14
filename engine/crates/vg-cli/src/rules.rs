use std::path::Path;

use anyhow::Context as _;
use vg_build::{RuleEdit, RuleTester as _};
use vg_model::{
    ActionDefinition, Approval, Approver, Constraint, GateSection, Proposal, ProposalId,
    ProposalItem, Published, Rule, RuleId,
};
use vg_store::{Ontology, Store, read_clock};

use crate::tester::{GateTester, load_gate_section};
use crate::{EditArgs, ReviewAction, RulesAction, project};

fn format_constraint(constraint: &Constraint) -> String {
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
        Constraint::ParamIsKind { param, kinds } => {
            let names: Vec<&str> = kinds.iter().map(vg_model::KindId::read_text).collect();
            format!(
                "forbidden when `{param}` is an entity of kind: {}",
                names.join(", ")
            )
        }
        Constraint::ParamHasRelation {
            param,
            predicate,
            target,
        } => {
            format!("forbidden when `{param}` has relation `{predicate}` to `{target}`")
        }
    }
}

pub(crate) fn describe_outcome(
    gate: &GateSection,
    action: &ActionDefinition,
    rule: &Rule,
    text: &str,
) -> String {
    match GateTester.is_blocking(gate, action, rule, text) {
        Ok(true) => "blocked".into(),
        Ok(false) => "allowed".into(),
        Err(err) => format!("cannot be tried: {err}"),
    }
}

pub(crate) fn format_rule_lines(
    gate: &GateSection,
    action: &ActionDefinition,
    rule: &Rule,
) -> String {
    let place = if action.tool == "Bash" && action.field == "command" && !action.anywhere {
        " where a command starts"
    } else {
        ""
    };
    let mut out = format!(
        "    quote: \"{}\" ({})\n    matches: {} calls whose `{}` matches /{}/{place}\n    constraint: {}",
        rule.evidence.quote,
        rule.evidence.source.label(),
        action.tool,
        action.field,
        action.pattern,
        format_constraint(&rule.constraint),
    );
    for exception in &action.exceptions {
        out.push_str(&format!("\n    except: /{exception}/"));
    }
    for (name, example) in [
        ("must block", &rule.blocked_example),
        ("must allow", &rule.allowed_example),
    ] {
        if example.trim().is_empty() {
            out.push_str(&format!("\n    {name}: (no example)"));
        } else {
            out.push_str(&format!(
                "\n    {name}: `{example}` -> {} now",
                describe_outcome(gate, action, rule, example)
            ));
        }
    }
    for example in &rule.also_allowed {
        out.push_str(&format!(
            "\n    must allow: `{example}` -> {} now",
            describe_outcome(gate, action, rule, example)
        ));
    }
    if !rule.alternative.is_empty() {
        out.push_str(&format!("\n    instead: {}", rule.alternative));
    }
    out
}

pub(crate) fn describe(gate: &GateSection, proposal: &Proposal) -> String {
    match &proposal.item {
        ProposalItem::Rule { action, rule } => format!(
            "[{}] {}\n{}",
            proposal.id,
            proposal.summarize(),
            format_rule_lines(gate, action, rule)
        ),
        ProposalItem::Entity { entity } => format!(
            "[{}] {}\n    quote: \"{}\" ({})",
            proposal.id,
            proposal.summarize(),
            entity.evidence.quote,
            entity.evidence.source.label(),
        ),
        ProposalItem::Fact { fact } => format!(
            "[{}] {}\n    quote: \"{}\" ({})",
            proposal.id,
            proposal.summarize(),
            fact.evidence.quote,
            fact.evidence.source.label(),
        ),
        _ => format!("[{}] {}", proposal.id, proposal.summarize()),
    }
}

fn pick<I: Clone + std::fmt::Display>(
    text: &str,
    ids: &[I],
    what: &str,
    list_command: &str,
) -> anyhow::Result<I> {
    let wanted = vg_model::Slug::make(text)?;
    let wanted = wanted.read_text();
    if let Some(exact) = ids.iter().find(|id| id.to_string() == wanted) {
        return Ok(exact.clone());
    }
    let starts: Vec<&I> = ids
        .iter()
        .filter(|id| id.to_string().starts_with(wanted))
        .collect();
    match starts.as_slice() {
        [one] => Ok((*one).clone()),
        [] => anyhow::bail!(
            "no {what} has an id that starts with `{text}`. Run `{list_command}` to see the ids."
        ),
        many => anyhow::bail!(
            "`{text}` is the start of {} ids. Type more of the one you mean:\n  {}",
            many.len(),
            many.iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n  ")
        ),
    }
}

pub(crate) fn find_pending_id(store: &Store, text: &str) -> anyhow::Result<ProposalId> {
    let ids: Vec<ProposalId> = store.list_proposals()?.into_iter().map(|p| p.id).collect();
    pick(text, &ids, "pending proposal", "vg review")
}

pub(crate) fn find_rule_id(ontology: &Ontology, text: &str) -> anyhow::Result<RuleId> {
    let ids: Vec<RuleId> = ontology.rules.keys().cloned().collect();
    pick(text, &ids, "published rule", "vg rules")
}

fn read_edit(args: EditArgs) -> anyhow::Result<RuleEdit> {
    let edit = RuleEdit {
        pattern: args.pattern,
        values: args.values,
        blocked_example: args.blocked_example,
        allowed_example: args.allowed_example,
        also_allow: args.also_allow,
        alternative: args.alternative,
        anywhere: args.anywhere,
        add_exception: args.add_exception,
        remove_exception: args.remove_exception,
    };
    anyhow::ensure!(
        edit != RuleEdit::default(),
        "nothing to change. Give --pattern, --values, --blocked-example, --allowed-example, --also-allow, --alternative, --anywhere, --add-exception or --remove-exception."
    );
    Ok(edit)
}

fn format_approve_command(except: &[usize], choose: &[String]) -> String {
    let mut words = String::from("vg review approve --all");
    if !except.is_empty() {
        let numbers: Vec<String> = except.iter().map(usize::to_string).collect();
        words.push_str(&format!(" --except {}", numbers.join(",")));
    }
    if !choose.is_empty() {
        words.push_str(&format!(" --choose {}", choose.join(",")));
    }
    words
}

pub(crate) fn review(explicit: Option<&Path>, action: ReviewAction) -> anyhow::Result<()> {
    let store = project::open_existing(explicit)?;
    match action {
        ReviewAction::List => {
            let pending = store.list_proposals()?;
            let batch = vg_build::show_batch_entries(&store)?;
            if pending.is_empty() && batch.is_empty() {
                println!("Nothing is waiting for review.");
                return Ok(());
            }
            if !batch.is_empty() {
                print!("{}", crate::graph::format_batch(&batch));
                println!(
                    "Approve all:    vg review approve --all\n\
Leave some out: vg review approve --all --except 3      (they are rejected)\n\
Pick a kind:    vg review approve --all --choose 4=service"
                );
                if crate::graph::has_a_concept_line(&batch) {
                    println!(
                        "Bind a concept: vg review approve --all --choose 5=entity:<entity>   (another spelling of an entity)\n\
New entity:     vg review approve --all --choose 5=new:<kind>    (a new entity of that kind)\n\
Take it back:   vg review unbind <concept>"
                    );
                }
                println!();
            }
            let single: Vec<&Proposal> = pending
                .iter()
                .filter(|proposal| !proposal.item.is_in_a_batch())
                .collect();
            let gate = load_gate_section(&store);
            for proposal in &single {
                println!("{}\n", describe(&gate, proposal));
            }
            if !single.is_empty() {
                println!(
                    "An id can be shortened to its start, for example `vg review approve npm`.\n\
Try a command:  vg review test <id> '<text>'\n\
Fix a rule:     vg review edit <id> --pattern '<regex>'\n\
Decide:         vg review approve <id>   or   vg review reject <id>"
                );
            }
        }
        ReviewAction::Approve {
            id,
            all,
            except,
            choose,
        } => {
            if all {
                let words = format_approve_command(&except, &choose);
                let outcome =
                    crate::graph::approve_all(&store, Approver::Terminal, except, &choose, &words)?;
                println!("{}", crate::graph::format_outcome(&outcome));
                return Ok(());
            }
            let id = id.context("give a proposal id, or --all for the whole list")?;
            let approval = Approval {
                by: Approver::Terminal,
                at: read_clock(),
            };
            let proposal = vg_build::approve(&store, &find_pending_id(&store, &id)?, approval)?;
            println!("Approved and in effect now: {}", proposal.summarize());
        }
        ReviewAction::Unbind { concept } => {
            let made = vg_build::unbind(&store, &concept, Approver::Terminal)?;
            println!(
                "Unbound: the concept {} matches no entity again. The judgment is undone.",
                made.target
            );
        }
        ReviewAction::Open { port, no_browser } => {
            return crate::viewer::serve_review(explicit, port, no_browser);
        }
        ReviewAction::Reject { id } => {
            let proposal =
                vg_build::reject(&store, &find_pending_id(&store, &id)?, Approver::Terminal)?;
            println!("Rejected: {}", proposal.summarize());
        }
        ReviewAction::Test { id, text } => {
            let proposal = store.read_proposal(&find_pending_id(&store, &id)?)?;
            let ProposalItem::Rule { action, rule } = &proposal.item else {
                anyhow::bail!("{id} is not a rule. Only rules can be tried.");
            };
            let gate = load_gate_section(&store);
            println!("{}", describe_outcome(&gate, action, rule, &text));
        }
        ReviewAction::Edit { id, edit } => {
            let id = find_pending_id(&store, &id)?;
            vg_build::edit_proposal(&store, &id, read_edit(edit)?, &GateTester)?;
            let gate = load_gate_section(&store);
            println!(
                "Saved. The rule passes its self-test.\n{}",
                describe(&gate, &store.read_proposal(&id)?)
            );
        }
    }
    Ok(())
}

pub(crate) fn format_published(
    ontology: &Ontology,
    id: &RuleId,
) -> anyhow::Result<(ActionDefinition, Rule)> {
    let info = ontology
        .rules
        .get(id)
        .with_context(|| format!("no published rule {id}. Run `vg rules` to see the ids."))?;
    let rule = info.rule.clone();
    let action = ontology
        .actions
        .iter()
        .map(Published::get)
        .find(|action| action.id == rule.action)
        .cloned()
        .with_context(|| format!("the action of {id} is missing from rules.jsonl"))?;
    Ok((action, rule))
}

pub(crate) fn run_rules(explicit: Option<&Path>, action: RulesAction) -> anyhow::Result<()> {
    let store = project::open_existing(explicit)?;
    match action {
        RulesAction::List => {
            let ontology = store.load()?;
            let gate = load_gate_section(&store);
            if ontology.rules.is_empty() {
                println!("No rule is published.");
            }
            for (id, info) in &ontology.rules {
                println!("[{id}] {}", info.statement);
                match format_published(&ontology, id) {
                    Ok((action, rule)) => {
                        println!("{}\n", format_rule_lines(&gate, &action, &rule))
                    }
                    Err(_) => println!("    incomplete rule record in rules.jsonl\n"),
                }
            }
        }
        RulesAction::Test { id, text } => {
            let ontology = store.load()?;
            let gate = load_gate_section(&store);
            let (action, rule) = format_published(&ontology, &find_rule_id(&ontology, &id)?)?;
            println!("{}", describe_outcome(&gate, &action, &rule, &text));
        }
        RulesAction::Edit { id, edit } => {
            let id = find_rule_id(&store.load()?, &id)?;
            vg_build::edit_rule(&store, &id, read_edit(edit)?, &GateTester)?;
            let gate = load_gate_section(&store);
            let (action, rule) = format_published(&store.load()?, &id)?;
            println!(
                "Saved. The rule passes its self-test and is in effect now.\n{}",
                format_rule_lines(&gate, &action, &rule)
            );
        }
        RulesAction::Retire { id } => {
            let id = find_rule_id(&store.load()?, &id)?;
            vg_build::retire_rule(&store, &id)?;
            println!("Retired {id}. It blocks nothing from now on.");
        }
    }
    Ok(())
}
