//! Layer 6: the `vg` binary.
//!
//! Terminal commands, three Claude Code hooks and the MCP server. This crate
//! takes input and calls the layers below. It holds no verdict logic.

mod commands;
mod consent;
mod gitflow;
mod hooks;
mod install;
mod mcp;
mod project;
mod rules;
mod setup;
mod tester;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "vg",
    // `cargo xtask install` reads this text to tell the engine from the older Python `vg`.
    version = concat!(env!("CARGO_PKG_VERSION"), " (vault-graph engine)"),
    about = "Checks Claude's work against the ontology of the project"
)]
struct Cli {
    /// Project folder. Default: the nearest folder above the current one that has `.vg`.
    #[arg(long, global = true)]
    project: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Create `.vg/ontology` and the configuration file.
    Init,
    /// Create the ontology folder and connect this project to Claude Code:
    /// hooks in `.claude/settings.json` and the MCP server in `.mcp.json`.
    /// Settings that are already there are kept.
    Setup {
        /// Write the full path of this binary into the settings instead of
        /// `vg`. The settings then work on this machine only.
        #[arg(long)]
        absolute: bool,
    },
    /// Say in plain sentences which rules a branch adds, changes or retires.
    Diff {
        /// Git revision to compare with. Default: where this branch left the main branch.
        #[arg(long)]
        base: Option<String>,
    },
    /// Check the ontology the way CI does: it loads, every rule passes its
    /// own test, and nothing is left over from a merge. Fails when not.
    Verify {
        /// Git revision to compare with for the summary of changed rules.
        #[arg(long)]
        base: Option<String>,
    },
    /// Install this binary as `vg`. The install script runs this.
    #[command(hide = true)]
    Install {
        /// Folder to install into. Default: `~/.local/bin`.
        #[arg(long)]
        bin_dir: Option<PathBuf>,
    },
    /// Check the installation, the project settings and the model server,
    /// and say how to fix what is wrong.
    Doctor,
    /// Build the ontology from documents. A folder means every .md, .markdown
    /// and .txt file in it. Documents that did not change are skipped.
    Build {
        /// Documents or folders to read.
        #[arg(required = true)]
        paths: Vec<PathBuf>,
        /// Build again even when the document did not change.
        #[arg(long)]
        force: bool,
    },
    /// Show the review queue, try, fix, approve or reject what waits in it.
    Review {
        #[command(subcommand)]
        action: Option<ReviewAction>,
    },
    /// Show, try, fix or retire the published rules.
    Rules {
        #[command(subcommand)]
        action: Option<RulesAction>,
    },
    /// Check one tool call and print the verdict.
    Check {
        /// Tool name, for example Bash.
        #[arg(long)]
        tool: String,
        /// Tool input as JSON.
        #[arg(long)]
        input: String,
    },
    /// Manage the model server.
    Models {
        #[command(subcommand)]
        action: ModelsAction,
    },
    /// Claude Code hooks. They read JSON from standard input.
    Hook {
        #[command(subcommand)]
        hook: HookKind,
    },
    /// Run the MCP server on standard input and output.
    Mcp,
}

#[derive(Subcommand)]
enum ReviewAction {
    /// List pending proposals.
    List,
    /// Approve a pending proposal.
    Approve {
        /// Proposal id.
        id: String,
    },
    /// Reject a pending proposal.
    Reject {
        /// Proposal id.
        id: String,
    },
    /// Try a pending rule on a text and print `blocked` or `allowed`.
    Test {
        /// Proposal id.
        id: String,
        /// Content of the tool's input field, for example a shell command.
        text: String,
    },
    /// Change a pending rule. The change is saved only when the rule still
    /// passes its self-test.
    Edit {
        /// Proposal id.
        id: String,
        #[command(flatten)]
        edit: EditArgs,
    },
}

#[derive(Subcommand)]
enum RulesAction {
    /// List the published rules.
    List,
    /// Try a published rule on a text and print `blocked` or `allowed`.
    Test {
        /// Rule id.
        id: String,
        /// Content of the tool's input field, for example a shell command.
        text: String,
    },
    /// Change a published rule. The change is saved only when the rule still
    /// passes its self-test.
    Edit {
        /// Rule id.
        id: String,
        #[command(flatten)]
        edit: EditArgs,
    },
    /// Remove a published rule. It blocks nothing from then on.
    Retire {
        /// Rule id.
        id: String,
    },
}

/// What to change in a rule. Options left out stay as they are.
#[derive(clap::Args)]
struct EditArgs {
    /// New regular expression that recognizes the tool call.
    #[arg(long)]
    pattern: Option<String>,
    /// New values of the constraint, separated by commas.
    #[arg(long, value_delimiter = ',')]
    values: Option<Vec<String>>,
    /// New text the rule must block.
    #[arg(long)]
    blocked_example: Option<String>,
    /// New text the rule must let pass. Give an empty text to remove it.
    #[arg(long)]
    allowed_example: Option<String>,
    /// One more text the rule must let pass, for example a command it blocked by mistake.
    #[arg(long)]
    also_allow: Option<String>,
    /// New sentence that tells Claude what to do instead.
    #[arg(long)]
    alternative: Option<String>,
    /// `true`: match the pattern anywhere in the text. `false`: only where a command starts.
    #[arg(long)]
    anywhere: Option<bool>,
}

#[derive(Subcommand)]
enum ModelsAction {
    /// Start the model server with the configured model folder as `HF_HUB_CACHE`.
    Start,
}

#[derive(Subcommand, Clone, Copy)]
enum HookKind {
    /// SessionStart.
    SessionStart,
    /// UserPromptSubmit.
    Prompt,
    /// PreToolUse.
    PreTool,
    /// Stop.
    Stop,
}

/// `vg rules | head` closes the pipe early. Rust then panics in `println!`.
/// Ending quietly is what a command-line tool is expected to do.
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
            // Printing can only fail when the terminal is gone.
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
        Command::Hook { hook } => {
            // A hook never blocks Claude Code because of an internal error.
            hooks::run(hook, cli.project.as_deref());
            return ExitCode::SUCCESS;
        }
        Command::Init => commands::init(cli.project.as_deref()),
        Command::Setup { absolute } => setup::setup(cli.project.as_deref(), absolute),
        Command::Diff { base } => gitflow::diff(cli.project.as_deref(), base.as_deref()),
        Command::Verify { base } => gitflow::verify(cli.project.as_deref(), base.as_deref()),
        Command::Install { bin_dir } => install::install(bin_dir),
        Command::Doctor => setup::doctor(cli.project.as_deref()),
        Command::Build { paths, force } => commands::build(cli.project.as_deref(), &paths, force),
        Command::Review { action } => {
            rules::review(cli.project.as_deref(), action.unwrap_or(ReviewAction::List))
        }
        Command::Rules { action } => {
            rules::rules(cli.project.as_deref(), action.unwrap_or(RulesAction::List))
        }
        Command::Check { tool, input } => commands::check(cli.project.as_deref(), tool, &input),
        Command::Models {
            action: ModelsAction::Start,
        } => commands::models_start(cli.project.as_deref()),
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
