use std::path::Path;
use std::time::Duration;

use anyhow::Context as _;
use vg_build::{Builder, ChunkOptions, EmbeddingMerger, HttpChatModel, HttpEmbedder};
use vg_model::{Approval, Approver, ProposalId, ProposalItem, ToolCall};
use vg_store::{Store, VerdictRecord, now};
use vg_verify::{Gate, ShaclChecker};

use crate::{ReviewAction, project};

pub(crate) fn init(explicit: Option<&Path>) -> anyhow::Result<()> {
    let dir = match explicit {
        Some(dir) => dir.to_owned(),
        None => std::env::current_dir().context("cannot read the current folder")?,
    };
    let store = Store::open(&dir);
    store.init()?;
    println!("Created {}", store.root().display());
    Ok(())
}

pub(crate) fn build(explicit: Option<&Path>, document: &Path) -> anyhow::Result<()> {
    let store = project::open_existing(explicit)?;
    let text = std::fs::read_to_string(document)
        .with_context(|| format!("cannot read {}", document.display()))?;
    let config = store.config()?;
    let timeout = Duration::from_secs(config.model.timeout_secs);
    let embedder = HttpEmbedder::new(&config.model.base_url, &config.model.embed_model, timeout);
    let chat = HttpChatModel::new(&config.model.base_url, &config.model.chat_model, timeout);
    let merger = EmbeddingMerger::new(&embedder).with_threshold(config.build.merge_threshold);
    let builder = Builder {
        store: &store,
        embedder: &embedder,
        chat: &chat,
        merger: &merger,
        reasoner: &vg_reason_default(),
        options: ChunkOptions {
            max_chars: config.build.chunk_max_chars,
            min_chars: config.build.chunk_min_chars,
            threshold: config.build.chunk_threshold,
        },
    };
    let report = builder.build_document(&document.display().to_string(), &text)?;

    println!("Chunks (model calls): {}", report.chunks);
    println!("Published concepts: {}", report.published_concepts.len());
    for name in &report.published_concepts {
        println!("  {name}");
    }
    println!("Published relations: {}", report.published_relations);
    println!(
        "Rules waiting for approval: {}",
        report.proposed_rules.len()
    );
    for statement in &report.proposed_rules {
        println!("  {statement}");
    }
    if !report.rejected.is_empty() {
        println!("Refused by the filter: {}", report.rejected.len());
        for rejected in &report.rejected {
            println!("  {}: {}", rejected.what, rejected.reason);
        }
    }
    println!("Derived by the reasoner: {}", report.derived);
    for problem in &report.problems {
        println!("  problem: {problem}");
    }
    if !report.proposed_rules.is_empty() {
        println!("Run `vg review` to approve or reject the rules.");
    }
    Ok(())
}

fn vg_reason_default() -> vg_build::DefaultReasoner {
    vg_build::DefaultReasoner::default()
}

/// One block of text that describes a pending proposal to a person.
pub(crate) fn describe(proposal: &vg_model::Proposal) -> String {
    match &proposal.item {
        ProposalItem::Rule { action, rule } => format!(
            "[{}] {}\n    quote: \"{}\" ({})\n    blocks: {} calls whose `{}` matches /{}/ with {:?}",
            proposal.id,
            proposal.summary(),
            rule.evidence.quote,
            rule.evidence.source.label(),
            action.tool,
            action.field,
            action.pattern,
            rule.constraint,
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

pub(crate) fn review(explicit: Option<&Path>, action: ReviewAction) -> anyhow::Result<()> {
    let store = project::open_existing(explicit)?;
    match action {
        ReviewAction::List => {
            let pending = store.proposals()?;
            if pending.is_empty() {
                println!("Nothing is waiting for review.");
            }
            for proposal in &pending {
                println!("{}", describe(proposal));
            }
        }
        ReviewAction::Approve { id } => {
            let approval = Approval {
                by: Approver::Terminal,
                at: now(),
            };
            let proposal = vg_build::approve(&store, &ProposalId::new(&id)?, approval)?;
            println!("Approved {}", proposal.summary());
        }
        ReviewAction::Reject { id } => {
            let proposal = vg_build::reject(&store, &ProposalId::new(&id)?)?;
            println!("Rejected {}", proposal.summary());
        }
    }
    Ok(())
}

/// Checks a call and appends the verdict to the audit log.
pub(crate) fn check_and_log(
    store: &Store,
    session_id: Option<String>,
    call: ToolCall,
) -> anyhow::Result<vg_model::Verdict> {
    let verdict = Gate::new(ShaclChecker).check(&store.load()?, &call)?;
    store.log_verdict(&VerdictRecord {
        at: now(),
        session_id,
        call,
        verdict: verdict.clone(),
    })?;
    Ok(verdict)
}

pub(crate) fn check(explicit: Option<&Path>, tool: String, input: &str) -> anyhow::Result<()> {
    let store = project::open_existing(explicit)?;
    let input = serde_json::from_str(input).context("--input is not valid JSON")?;
    let verdict = check_and_log(&store, None, ToolCall { tool, input })?;
    match verdict.reason() {
        Some(reason) => println!("{reason}"),
        None => println!("allow"),
    }
    Ok(())
}

pub(crate) fn models_start(explicit: Option<&Path>) -> anyhow::Result<()> {
    let config = project::open(explicit, None)?.config()?;
    let dir = match config.models.dir.strip_prefix("~/") {
        Some(rest) => Path::new(&std::env::var_os("HOME").context("HOME is not set")?).join(rest),
        None => config.models.dir.clone().into(),
    };
    println!(
        "Starting {} with HF_HUB_CACHE={}",
        config.models.server_command,
        dir.display()
    );
    let status = std::process::Command::new(&config.models.server_command)
        .args(&config.models.server_args)
        .env("HF_HUB_CACHE", &dir)
        .status()
        .with_context(|| format!("cannot start {}", config.models.server_command))?;
    anyhow::ensure!(status.success(), "the model server exited with {status}");
    Ok(())
}
