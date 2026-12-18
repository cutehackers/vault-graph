mod code_reader;
mod commands;
mod git_blobs;
mod gitflow;
mod graph;
mod hooks;
mod install;
mod intent;
mod links;
mod mcp;
mod new_links;
mod project;
mod rules;
mod setup;
mod share;
mod sharing;
mod tester;
mod trace;
mod trace_git;
mod trace_status;
mod viewer;
mod why;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "vg",
    version = concat!(env!("CARGO_PKG_VERSION"), " (vault-graph engine)"),
    about = "Checks coding agents against your project's rules, knowledge graph, and specs"
)]
struct Cli {
    #[arg(long, global = true)]
    #[arg(
        help = "Project folder. Default: the nearest folder above the current one that has `.vg`"
    )]
    project: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    #[command(about = "Create `.vg/ontology` and the configuration file")]
    Init,
    #[command(
        about = "Create the ontology folder and connect this project to Claude Code: hooks in `.claude/settings.json` and the MCP server in `.mcp.json`. With --codex or --cursor that tool is connected as well. Settings that are already there are kept"
    )]
    Setup {
        #[arg(long)]
        #[arg(
            help = "Write the full path of this binary into the settings instead of `vg`. The settings then work on this machine only"
        )]
        absolute: bool,
        #[arg(long)]
        #[arg(help = "Connect this project to Claude Code (enabled by default)")]
        claude: bool,
        #[arg(long)]
        #[arg(
            help = "Also connect this project to Codex CLI: hooks in `.codex/hooks.json` and the MCP server in `.codex/config.toml`"
        )]
        codex: bool,
        #[arg(long)]
        #[arg(
            help = "Also connect this project to Cursor: hooks in `.cursor/hooks.json` and the MCP server in `.cursor/mcp.json`"
        )]
        cursor: bool,
        #[arg(long, value_name = "NAME")]
        #[arg(
            help = "Branch whose accepted commits vg records and links to spec items. Written to `.vg/config.toml` for the whole team. Default: the branch already set, else the first of origin/HEAD, origin/main, origin/master, main, master that exists"
        )]
        branch: Option<String>,
        #[arg(long)]
        #[arg(
            help = "Install a non-destructive pre-push git hook that runs `vg verify` before pushing"
        )]
        git_hooks: bool,
    },
    #[command(
        about = "Give vg to the team: hooks move to `.claude/settings.json`, the MCP server to `.mcp.json`, and `.vg/.gitignore` keeps only personal files out of git. The vg hooks in `.claude/settings.local.json` and the MCP server registered for this folder only are removed. Runs no git add or git commit"
    )]
    Share,
    #[command(
        about = "Say in plain sentences which rules and facts a branch adds, changes or removes"
    )]
    Diff {
        #[arg(long)]
        #[arg(
            help = "Git revision to compare with. Default: where this branch left the main branch"
        )]
        base: Option<String>,
    },
    #[command(
        about = "Verify the ontology, rules, and approved specs against the code (also used in CI)"
    )]
    Verify {
        #[arg(long)]
        #[arg(help = "Git revision to compare with for the summary of changed rules")]
        base: Option<String>,
        #[arg(long)]
        #[arg(
            help = "JUnit XML report of a test run. A failed test named after an invariant fails the check. vg runs no tests"
        )]
        test_report: Option<PathBuf>,
        #[arg(long)]
        #[arg(
            help = "SCIP index file (index.scip) for semantic method-call and trait-implementation checks. Default: auto-detects .vg/cache/index.scip or index.scip when present"
        )]
        scip: Option<PathBuf>,
        #[arg(long)]
        #[arg(
            help = "Print bound invariant tests (path#test_name) impacted by code changes since base, then exit"
        )]
        plan: bool,
        #[arg(
            long,
            value_name = "LEVEL",
            help = "Minimum proof strength required for Convergence (`heuristic`, `structural`, `semantic`, or `runtime`). Findings below this floor become Unchecked"
        )]
        min_proof: Option<String>,
        #[arg(
            long,
            help = "Run the deterministic, non-blocking spec boundary topology audit (untracked bridge hubs, undeclared concept coupling, fragmented concepts)"
        )]
        topology: bool,
        #[arg(
            long,
            help = "Bypass and do not update the persistent code-facts cache (.vg/cache/code-facts.idx)"
        )]
        no_code_cache: bool,
    },
    #[command(hide = true)]
    #[command(about = "Install this binary as `vg`. The install script runs this")]
    Install {
        #[arg(long)]
        #[arg(help = "Folder to install into. Default: `~/.local/bin`")]
        bin_dir: Option<PathBuf>,
    },
    #[command(
        about = "Check the installation and the project settings, and say how to fix what is wrong"
    )]
    Doctor,
    #[command(
        about = "Submit structured agent proposals (entities, kinds, relation schemas, facts, rules, merges) as JSON for mechanical checks and review"
    )]
    Propose {
        #[arg(help = "Proposal JSON file, or - for standard input")]
        input: String,
    },
    #[command(
        about = "Extract verifiable entities and relations from a document, an onto ontology.json, or a proposal draft into the review queue without changing the graph"
    )]
    Extract {
        #[arg(help = "Project-relative document path to extract from")]
        doc: Option<String>,
        #[arg(
            long,
            value_name = "FILE",
            help = "Convert an `onto` ontology.json file into proposals through the same pipeline"
        )]
        from_onto: Option<PathBuf>,
        #[arg(
            long,
            value_name = "FILE|-",
            help = "Run an agent ProposalSubmission JSON file (or `-` for standard input) through extraction scoping and conservative merge"
        )]
        from_proposals: Option<String>,
        #[arg(
            long,
            value_name = "URL",
            help = "Local OpenAI-compatible HTTP server base URL (default: $VG_EXTRACT_URL or http://127.0.0.1:8080/v1)"
        )]
        base_url: Option<String>,
        #[arg(
            long,
            value_name = "NAME",
            help = "Model name for the local OpenAI-compatible server (default: $VG_EXTRACT_MODEL or local)"
        )]
        model: Option<String>,
    },
    #[command(about = "Run the deterministic pre-reasoner and compile `.vg/cache/graph.idx`")]
    Compile,
    #[command(about = "Export the ontology and pre-reasoned triples to an interchange format")]
    Export {
        #[arg(long, help = "Write Turtle text with no external RDF dependencies")]
        turtle: bool,
    },
    #[command(about = "Show the review queue, try, fix, approve or reject what waits in it")]
    Review {
        #[command(subcommand)]
        action: Option<ReviewAction>,
    },
    #[command(about = "Show, try, fix or retire the published rules")]
    Rules {
        #[command(subcommand)]
        action: Option<RulesAction>,
    },
    #[command(
        about = "Write the knowledge graph as a standalone HTML file to inspect in a browser"
    )]
    View {
        #[arg(long, help = "Where to write the file. Default: .vg/cache/graph.html")]
        out: Option<PathBuf>,
        #[arg(long, help = "Open the file in the browser")]
        open: bool,
        #[arg(
            long,
            help = "Filter the graph initially to entities and facts from this source document"
        )]
        source: Option<String>,
    },
    #[command(
        about = "Show the published facts, the facts held back and the things two documents answer differently, mark a fact as replaced, or retire one"
    )]
    Facts {
        #[command(subcommand)]
        action: Option<FactsAction>,
    },
    #[command(about = "Show the kinds and relation schemas")]
    Frame {
        #[command(subcommand)]
        action: Option<FrameAction>,
    },
    #[command(
        about = "Link a Vault to this project and read its pages. vg never writes to a Vault"
    )]
    Vault {
        #[command(subcommand)]
        action: VaultAction,
    },
    #[command(
        about = "Check, import, or directly put spec blocks into the Intent layer and sync entities from M blocks"
    )]
    Intent {
        #[command(subcommand)]
        action: IntentAction,
    },
    #[command(
        about = "List the links between concepts that the branch adds and no spec has, numbered. Settle them as part of the spec or as an implementation detail, or reopen an answer. Blocks nothing"
    )]
    NewLinks {
        #[command(subcommand)]
        action: Option<NewLinksAction>,
    },
    #[command(
        about = "Record which spec items the commits of the record branch keep, with the line and commit that show it, in `.vg/ontology/trace/`"
    )]
    Trace {
        #[command(subcommand)]
        action: TraceCommand,
    },
    #[command(
        about = "Show the approved spec items tied to a file: invariants, decisions and design relations, each with who decided it, its spec file and the items it replaced. With a line it also shows the definition around the line and the commit that brought the line in, and puts the items closest to them first. Reads only and calls no model"
    )]
    Why {
        #[arg(help = "A file path, or `<file>:<line>`")]
        target: String,
    },
    #[command(about = "Check one tool call and print the verdict")]
    Check {
        #[arg(long)]
        #[arg(help = "Tool name, for example Bash")]
        tool: String,
        #[arg(long)]
        #[arg(help = "Tool input as JSON")]
        input: String,
    },
    #[command(about = "Claude Code hooks. They read JSON from standard input")]
    Hook {
        #[command(subcommand)]
        hook: HookKind,
        #[arg(long, global = true)]
        #[arg(
            help = "Read the input and write the answer in the hook format of Cursor. `vg setup --cursor` writes this flag"
        )]
        cursor: bool,
    },
    #[command(about = "Run the MCP server on standard input and output")]
    Mcp,
}

#[derive(Subcommand)]
enum ReviewAction {
    #[command(about = "List pending proposals")]
    List,
    #[command(
        about = "Approve a pending proposal, or with --all the whole list of kinds, relation schemas and concepts"
    )]
    Approve {
        #[arg(help = "Proposal id")]
        id: Option<String>,
        #[arg(
            long,
            help = "Approve every numbered entry of the list `vg review` showed"
        )]
        all: bool,
        #[arg(
            long,
            value_delimiter = ',',
            help = "With --all: numbers of the entries that are wrong. They are rejected"
        )]
        except: Vec<usize>,
        #[arg(
            long,
            value_delimiter = ',',
            help = "With --all: for a concept line, `<number>=entity:<entity>` (or `<number>=term:<entity>`) to add an alias, or `<number>=new:<kind>` for a new entity of that kind"
        )]
        choose: Vec<String>,
    },
    #[command(
        about = "Take back the binding of a concept: remove its alias from the entity, or the entity made for it"
    )]
    Unbind {
        #[arg(help = "Concept name as the concept map writes it")]
        concept: String,
    },
    #[command(about = "Reject a pending proposal")]
    Reject {
        #[arg(help = "Proposal id")]
        id: String,
    },
    #[command(
        about = "Open the graph in the browser to correct it: the frame, kinds of entities, names, merges, facts, and taking a correction back. Runs until you press Enter"
    )]
    Open {
        #[arg(long, default_value_t = 0, help = "Local port. 0 picks a free one")]
        port: u16,
        #[arg(long, help = "Print the address without opening the browser")]
        no_browser: bool,
    },
    #[command(about = "Try a pending rule on a text and print `blocked` or `allowed`")]
    Test {
        #[arg(help = "Proposal id")]
        id: String,
        #[arg(help = "Content of the tool's input field, for example a shell command")]
        text: String,
    },
    #[command(
        about = "Change a pending rule. The change is saved only when the rule still passes its self-test"
    )]
    Edit {
        #[arg(help = "Proposal id")]
        id: String,
        #[command(flatten)]
        edit: EditArgs,
    },
}

#[derive(Subcommand)]
enum NewLinksAction {
    #[command(
        about = "Answer for the numbers of the list `vg new-links` showed last. Numbers not named are left for later"
    )]
    Settle {
        #[arg(
            long,
            value_delimiter = ',',
            help = "Numbers that belong in the spec. Each waits until an imported spec has the pair. `vg new-links draft` prints their M block drafts. `rest` means every number not named"
        )]
        spec: Vec<String>,
        #[arg(
            long,
            value_delimiter = ',',
            help = "Numbers that are implementation details. They are not asked again. `rest` means every number not named"
        )]
        detail: Vec<String>,
    },
    #[command(
        about = "Print the M block drafts of the pairs that wait for a spec change, as a JSON array of SpecBlock for `bake spec amend`"
    )]
    Draft {
        #[arg(help = "Only this pair, as `<from> -> <to>`, in either direction")]
        pair: Option<String>,
    },
    #[command(about = "Take back the answer for a pair so that it is asked again")]
    Reopen {
        #[arg(help = "The pair as `<from> -> <to>`, in either direction")]
        pair: String,
    },
}

#[derive(Subcommand)]
enum IntentAction {
    #[command(
        about = "Report the design relations that do not fit the frame. Writes nothing. Ends with 0 when the JSON is read"
    )]
    Check {
        #[arg(help = "Spec export JSON file, or - for standard input")]
        input: String,
    },
    #[command(
        about = "Print the same report, write `.vg/ontology/intent/<spec-id>.json`, sync entities from M blocks, recompile `cache/graph.idx`, and print the written path"
    )]
    Import {
        #[arg(help = "Spec export JSON file, or - for standard input")]
        input: String,
    },
    #[command(
        about = "Create or upsert lightweight spec blocks via JSON (`<file|->`) or flags, sync entities from M blocks, and recompile `cache/graph.idx`"
    )]
    Put(Box<IntentPutArgs>),
}

#[derive(clap::Args)]
pub(crate) struct IntentPutArgs {
    #[arg(help = "Intent put JSON file (or SpecExport JSON), or - for standard input")]
    pub(crate) input: Option<String>,
    #[arg(long, help = "Spec id, for example `2026-12-09-refund`")]
    pub(crate) spec: Option<String>,
    #[arg(long, help = "Block kind letter: D, I, A, F, R, X, O, or M")]
    pub(crate) kind: Option<String>,
    #[arg(long, help = "Block id, for example `M1` or `I2`")]
    pub(crate) id: Option<String>,
    #[arg(long, help = "Block title (required unless M with --from/--rel/--to)")]
    pub(crate) title: Option<String>,
    #[arg(long, help = "Block body text")]
    pub(crate) text: Option<String>,
    #[arg(long, help = "Author or decider, for example `사람`")]
    pub(crate) by: Option<String>,
    #[arg(long, value_delimiter = ',', help = "Code places tied to this block")]
    pub(crate) at: Vec<String>,
    #[arg(long, value_delimiter = ',', help = "Block ids this block rests on")]
    pub(crate) basis: Vec<String>,
    #[arg(
        long,
        value_delimiter = ',',
        help = "Invariant or decision ids covered by an A block"
    )]
    pub(crate) covers: Vec<String>,
    #[arg(
        long,
        value_delimiter = ',',
        help = "Test file paths checked for an A block"
    )]
    pub(crate) check: Vec<String>,
    #[arg(long, help = "Evidence mapping test names for an A block")]
    pub(crate) evidence: Option<String>,
    #[arg(
        long,
        value_delimiter = ',',
        help = "Older block ids replaced by this block"
    )]
    pub(crate) replaces: Vec<String>,
    #[arg(
        long = "verify",
        value_name = "RULE",
        help = "Structural verification rule for an I block (`ast_forbid: ...`, `ast_require: ...`, `forbid_link: A -> B`, `require_link: A -> B`)"
    )]
    pub(crate) verify: Vec<String>,
    #[arg(long, help = "Source concept or file for an M block")]
    pub(crate) from: Option<String>,
    #[arg(long, help = "Relation predicate for an M block")]
    pub(crate) rel: Option<String>,
    #[arg(long, help = "Target concept or file for an M block")]
    pub(crate) to: Option<String>,
    #[arg(long, help = "Optional spec file path")]
    pub(crate) file: Option<String>,
}

#[derive(Subcommand)]
enum TraceCommand {
    #[command(flatten)]
    Record(TraceAction),
    #[command(
        about = "Show the state of the last trace record: running, done or failed, the last commit recorded, how many commits it recorded, and the error when it failed"
    )]
    Status,
    #[command(
        about = "Show the trace links of a file or of a spec item, each with its state: Alive, Drift, Past or Unchecked. For a spec item it also shows the links of the items it replaced, with the line and commit recorded then. Reads only"
    )]
    Show {
        #[arg(help = "A file path, or a spec item as `<spec-id>:<block-id>`")]
        target: String,
    },
    #[command(
        about = "List, for each concept of the concept map, the code places whose recorded line is still in the code: concept, place, spec item, recorded line. Reads only"
    )]
    Places {
        #[arg(long)]
        #[arg(help = "Print the same places as a JSON array")]
        json: bool,
    },
}

#[derive(Subcommand)]
enum TraceAction {
    #[command(
        about = "Check each new first-parent commit of the record branch, oldest first, and write the spec items it converges on with their line and commit. Prints the commits recorded, the links changed and the converged places without an evidence line. Fails when there is no record branch, the clone is shallow, or another recorder runs"
    )]
    Record {
        #[arg(long)]
        #[arg(
            help = "Print nothing and leave the result in `.vg/cache/trace-status`. The session-start hook runs this"
        )]
        background: bool,
    },
}

#[derive(Subcommand)]
enum FactsAction {
    #[command(about = "List the published facts with their quotes")]
    List,
    #[command(
        about = "List the facts held back, with the reason: the frame or the sentence does not support them"
    )]
    Held,
    #[command(about = "List the things two documents answer differently")]
    Conflicts,
    #[command(about = "Record that two facts listed by `vg facts conflicts` both hold")]
    KeepBoth {
        #[arg(help = "Fact id")]
        first: String,
        #[arg(help = "Fact id")]
        second: String,
    },
    #[command(
        about = "Record that one fact replaces another. The old fact stays in the file and no longer reaches Claude"
    )]
    Replace {
        #[arg(help = "The outdated fact: its id or its sentence, as `vg facts` shows it")]
        old: String,
        #[arg(
            long = "with",
            help = "The fact that holds now: its id or its sentence"
        )]
        new: String,
    },
    #[command(about = "Remove a fact so it is no longer used or proposed again")]
    Retire {
        #[arg(help = "Fact id")]
        id: String,
    },
}

#[derive(Subcommand)]
enum FrameAction {
    #[command(about = "List kinds and relation schemas")]
    Show,
}

#[derive(Subcommand)]
enum VaultAction {
    #[command(about = "Link a Vault folder and read its pages")]
    Add {
        #[arg(help = "Vault folder")]
        path: PathBuf,
    },
    #[command(about = "Unlink a Vault folder")]
    Remove {
        #[arg(help = "Vault folder")]
        path: PathBuf,
    },
    #[command(about = "List the linked Vault folders")]
    List,
    #[command(about = "Read the pages that changed")]
    Sync,
}

#[derive(Subcommand)]
enum RulesAction {
    #[command(about = "List the published rules")]
    List,
    #[command(about = "Try a published rule on a text and print `blocked` or `allowed`")]
    Test {
        #[arg(help = "Rule id")]
        id: String,
        #[arg(help = "Content of the tool's input field, for example a shell command")]
        text: String,
    },
    #[command(
        about = "Change a published rule. The change is saved only when the rule still passes its self-test"
    )]
    Edit {
        #[arg(help = "Rule id")]
        id: String,
        #[command(flatten)]
        edit: EditArgs,
    },
    #[command(about = "Remove a published rule. It blocks nothing from then on")]
    Retire {
        #[arg(help = "Rule id")]
        id: String,
    },
}

#[derive(clap::Args)]
struct EditArgs {
    #[arg(long)]
    #[arg(help = "New regular expression that recognizes the tool call")]
    pattern: Option<String>,
    #[arg(long, value_delimiter = ',')]
    #[arg(help = "New values of the constraint, separated by commas")]
    values: Option<Vec<String>>,
    #[arg(long)]
    #[arg(help = "New text the rule must block")]
    blocked_example: Option<String>,
    #[arg(long)]
    #[arg(help = "New text the rule must let pass. Give an empty text to remove it")]
    allowed_example: Option<String>,
    #[arg(long)]
    #[arg(
        help = "One more text the rule must let pass, for example a command it blocked by mistake"
    )]
    also_allow: Option<String>,
    #[arg(long)]
    #[arg(help = "New sentence that tells Claude what to do instead")]
    alternative: Option<String>,
    #[arg(long)]
    #[arg(
        help = "`true`: match the pattern anywhere in the text. `false`: only where a command starts"
    )]
    anywhere: Option<bool>,
    #[arg(long)]
    #[arg(
        help = "Regular expression for calls the rule must let pass, for example `npm\\s+publish\\s+--dry-run`. It is added to the rule's exceptions"
    )]
    add_exception: Option<String>,
    #[arg(long)]
    #[arg(help = "An exception of the rule to remove, exactly as `vg rules` shows it")]
    remove_exception: Option<String>,
}

#[derive(Subcommand, Clone, Copy)]
enum HookKind {
    #[command(about = "SessionStart")]
    SessionStart,
    #[command(about = "UserPromptSubmit")]
    Prompt,
    #[command(about = "PreToolUse")]
    PreTool,
    #[command(about = "After a tool call. Only Cursor is set up to call it")]
    PostTool,
    #[command(about = "Stop")]
    Stop,
}

fn end_quietly_on_a_closed_pipe() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let closed = info
            .payload()
            .downcast_ref::<String>()
            .is_some_and(|message| message.contains("failed printing to stdout"));
        if closed {
            std::process::exit(141);
        }
        default(info);
    }));
}

fn main() -> ExitCode {
    end_quietly_on_a_closed_pipe();
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(err) => {
            let _ = err.print();
            if err.kind() == clap::error::ErrorKind::InvalidSubcommand {
                eprintln!(
                    "\nThe commands of the Python vault-graph tool (search, recall, serve, ...) are now `vg-py`."
                );
            }
            return if err.use_stderr() {
                ExitCode::from(2)
            } else {
                ExitCode::SUCCESS
            };
        }
    };
    let result = match cli.command {
        Command::Hook { hook, cursor } => {
            hooks::run(hook, cursor, cli.project.as_deref());
            return ExitCode::SUCCESS;
        }
        Command::Init => commands::init(cli.project.as_deref()),
        Command::Setup {
            absolute,
            claude: _,
            codex,
            cursor,
            branch,
            git_hooks,
        } => setup::set_up(
            cli.project.as_deref(),
            absolute,
            codex,
            cursor,
            branch.as_deref(),
            git_hooks,
        ),
        Command::Share => share::share(cli.project.as_deref()),
        Command::Diff { base } => gitflow::diff(cli.project.as_deref(), base.as_deref()),
        Command::Verify {
            base,
            test_report,
            scip,
            plan,
            min_proof,
            topology,
            no_code_cache,
        } => gitflow::verify(
            cli.project.as_deref(),
            gitflow::VerifyCommand {
                base: base.as_deref(),
                test_report: test_report.as_deref(),
                scip_path: scip.as_deref(),
                plan,
                min_proof: min_proof.as_deref(),
                topology,
                no_code_cache,
            },
        ),
        Command::Install { bin_dir } => install::install(bin_dir),
        Command::Doctor => setup::run_doctor(cli.project.as_deref()),
        Command::Propose { input } => commands::propose(cli.project.as_deref(), &input),
        Command::Extract {
            doc,
            from_onto,
            from_proposals,
            base_url,
            model,
        } => commands::extract(
            cli.project.as_deref(),
            doc.as_deref(),
            from_onto.as_deref(),
            from_proposals.as_deref(),
            base_url,
            model,
        ),
        Command::Compile => commands::compile(cli.project.as_deref()),
        Command::Export { turtle } => commands::export(cli.project.as_deref(), turtle),
        Command::Review { action } => {
            rules::review(cli.project.as_deref(), action.unwrap_or(ReviewAction::List))
        }
        Command::Rules { action } => {
            rules::run_rules(cli.project.as_deref(), action.unwrap_or(RulesAction::List))
        }
        Command::View { out, open, source } => {
            viewer::write_page(cli.project.as_deref(), out, open, source)
        }
        Command::Facts { action } => {
            graph::run_facts(cli.project.as_deref(), action.unwrap_or(FactsAction::List))
        }
        Command::Frame { action } => {
            graph::run_frame(cli.project.as_deref(), action.unwrap_or(FrameAction::Show))
        }
        Command::Vault { action } => graph::run_vault(cli.project.as_deref(), action),
        Command::Intent { action } => intent::run_intent(cli.project.as_deref(), action),
        Command::NewLinks { action } => new_links::run_new_links(cli.project.as_deref(), action),
        Command::Trace {
            action: TraceCommand::Record(action),
        } => trace::run_trace(cli.project.as_deref(), action),
        Command::Trace {
            action: TraceCommand::Status,
        } => setup::show_trace_status(cli.project.as_deref()),
        Command::Trace {
            action: TraceCommand::Show { target },
        } => trace::show_trace(cli.project.as_deref(), &target),
        Command::Trace {
            action: TraceCommand::Places { json },
        } => trace::show_trace_places(cli.project.as_deref(), json),
        Command::Why { target } => why::show_why(cli.project.as_deref(), &target),
        Command::Check { tool, input } => commands::check(cli.project.as_deref(), tool, &input),
        Command::Mcp => mcp::serve(cli.project.as_deref()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("vg: {err:#}");
            ExitCode::FAILURE
        }
    }
}
