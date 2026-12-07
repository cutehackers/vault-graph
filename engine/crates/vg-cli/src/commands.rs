use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::Context as _;
use vg_build::{
    BuildError, BuildReport, Builder, ChunkOptions, EmbeddingMerger, HttpChatModel, HttpEmbedder,
    content_hash,
};
use vg_model::ToolCall;
use vg_store::{Store, VerdictRecord, now};
use vg_verify::{Gate, ShaclChecker};

use crate::project;
use crate::tester::GateTester;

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

/// File endings `vg build` reads when it is given a folder.
const DOCUMENT_ENDINGS: [&str; 3] = ["md", "markdown", "txt"];
/// Folders `vg build` never enters.
const SKIPPED_FOLDERS: [&str; 3] = ["target", "node_modules", "vendor"];

/// Collects the documents under `path`: the file itself, or every document
/// file in the folder, in name order. Hidden folders are skipped.
fn collect(path: &Path, out: &mut Vec<PathBuf>) -> anyhow::Result<()> {
    if !path.is_dir() {
        out.push(path.to_owned());
        return Ok(());
    }
    let mut entries: Vec<PathBuf> = std::fs::read_dir(path)
        .with_context(|| format!("cannot read {}", path.display()))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .collect();
    entries.sort();
    for entry in entries {
        let name = entry
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if entry.is_dir() {
            if !name.starts_with('.') && !SKIPPED_FOLDERS.contains(&name) {
                collect(&entry, out)?;
            }
        } else if entry
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| DOCUMENT_ENDINGS.contains(&e))
        {
            out.push(entry);
        }
    }
    Ok(())
}

/// The name a document is recorded under: its path from the project folder.
fn document_name(project: &Path, document: &Path) -> String {
    let full = std::fs::canonicalize(document).unwrap_or_else(|_| document.to_owned());
    let base = std::fs::canonicalize(project).unwrap_or_else(|_| project.to_owned());
    full.strip_prefix(&base)
        .unwrap_or(&full)
        .display()
        .to_string()
}

fn print_report(report: &BuildReport) {
    println!("  chunks (model calls): {}", report.chunks);
    println!("  published concepts: {}", report.published_concepts.len());
    for name in &report.published_concepts {
        println!("    {name}");
    }
    println!("  published relations: {}", report.published_relations);
    println!(
        "  rules waiting for approval: {}",
        report.proposed_rules.len()
    );
    for statement in &report.proposed_rules {
        println!("    {statement}");
    }
    if !report.rejected.is_empty() {
        println!("  refused: {}", report.rejected.len());
        for rejected in &report.rejected {
            println!("    {}: {}", rejected.what, rejected.reason);
        }
    }
    println!("  derived by the reasoner: {}", report.derived);
    for problem in &report.problems {
        println!("    problem: {problem}");
    }
}

pub(crate) fn build(explicit: Option<&Path>, paths: &[PathBuf], force: bool) -> anyhow::Result<()> {
    let store = project::open_existing(explicit)?;
    let mut documents = Vec::new();
    for path in paths {
        anyhow::ensure!(path.exists(), "{} does not exist", path.display());
        collect(path, &mut documents)?;
    }
    anyhow::ensure!(
        !documents.is_empty(),
        "no document (.md, .markdown, .txt) was found"
    );

    let config = store.config()?;
    let timeout = Duration::from_secs(config.model.timeout_secs);
    let embedder = HttpEmbedder::new(&config.model.base_url, &config.model.embed_model, timeout);
    let chat = HttpChatModel::new(&config.model.base_url, &config.model.chat_model, timeout);
    let merger = EmbeddingMerger::new(&embedder).with_threshold(config.build.merge_threshold);
    let reasoner = vg_build::DefaultReasoner::default();
    let project_dir = store.root().parent().unwrap_or(store.root()).to_owned();

    let (mut proposed, mut failed, mut skipped) = (0, 0, 0);
    let total = documents.len();
    for (index, document) in documents.iter().enumerate() {
        let name = document_name(&project_dir, document);
        let text = match std::fs::read_to_string(document) {
            Ok(text) => text,
            Err(err) => {
                println!("[{}/{total}] {name}: cannot read: {err}", index + 1);
                failed += 1;
                continue;
            }
        };
        let hash = content_hash(&text);
        if !force && store.built_hashes()?.get(&name) == Some(&hash) {
            println!(
                "[{}/{total}] {name}: unchanged since the last build, skipped",
                index + 1
            );
            skipped += 1;
            continue;
        }
        println!("[{}/{total}] {name}", index + 1);
        let progress = |chunk: usize, chunks: usize| eprintln!("  model call {chunk}/{chunks}");
        let builder = Builder {
            store: &store,
            embedder: &embedder,
            chat: &chat,
            merger: &merger,
            tester: &GateTester,
            reasoner: &reasoner,
            progress: &progress,
            options: ChunkOptions {
                max_chars: config.build.chunk_max_chars,
                min_chars: config.build.chunk_min_chars,
                threshold: config.build.chunk_threshold,
            },
        };
        match builder.build_document(&name, &text) {
            Ok(report) => {
                print_report(&report);
                proposed += report.proposed_rules.len();
                store.remember_built(&name, &hash)?;
            }
            // Without the model server no document can be built, so stop here.
            Err(err @ BuildError::Server { .. }) => {
                anyhow::bail!(
                    "{err}\nThe model server did not answer. Start it in another terminal with \
`vg models start`, then check with `vg doctor`."
                );
            }
            Err(err) => {
                println!("  failed: {err}");
                failed += 1;
            }
        }
    }
    println!(
        "Done: {} built, {skipped} unchanged, {failed} failed.",
        total - skipped - failed
    );
    if proposed > 0 {
        println!("{proposed} rule(s) wait for approval. Run `vg review`.");
    }
    anyhow::ensure!(failed == 0, "{failed} document(s) could not be built");
    Ok(())
}

/// Checks a call and appends the verdict to the audit log.
pub(crate) fn check_and_log(
    store: &Store,
    session_id: Option<String>,
    call: ToolCall,
) -> anyhow::Result<vg_model::Verdict> {
    let verdict = Gate::new(ShaclChecker).check_project(store, &call)?;
    // The log is a record, not a condition. A verdict that cannot be written
    // down still stands: a full disk must not let a blocked call through.
    if let Err(err) = store.log_verdict(&VerdictRecord {
        at: now(),
        session_id,
        call: for_the_log(call, &verdict),
        verdict: verdict.clone(),
    }) {
        eprintln!("vg: the verdict was not logged: {err}");
    }
    Ok(verdict)
}

/// Longest text of one input field the log keeps for a call that passed.
const LOGGED_CHARS: usize = 400;

/// A call that passed is logged with long texts cut short, so a file written
/// by `Write` is not copied into the log. A blocked call is kept whole,
/// because `allow_once` has to find its exact text.
fn for_the_log(mut call: ToolCall, verdict: &vg_model::Verdict) -> ToolCall {
    if !verdict.is_allow() {
        return call;
    }
    if let Some(fields) = call.input.as_object_mut() {
        for value in fields.values_mut() {
            let long = match value {
                serde_json::Value::String(text) => text.chars().count() > LOGGED_CHARS,
                serde_json::Value::Array(_) | serde_json::Value::Object(_) => true,
                _ => false,
            };
            if long {
                let text = match &*value {
                    serde_json::Value::String(text) => text.clone(),
                    other => other.to_string(),
                };
                let mut short: String = text.chars().take(LOGGED_CHARS).collect();
                if short.len() < text.len() {
                    short.push('…');
                }
                *value = serde_json::Value::String(short);
            }
        }
    }
    call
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
