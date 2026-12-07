//! Layer 6: the `vg` binary.
//!
//! Terminal commands, three Claude Code hooks and the MCP server. This crate
//! takes input and calls the layers below. It holds no verdict logic.

mod commands;
mod hooks;
mod mcp;
mod project;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "vg",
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
    /// Build the ontology from a document.
    Build {
        /// The document to read.
        document: PathBuf,
    },
    /// Show the review queue, approve or reject.
    Review {
        #[command(subcommand)]
        action: Option<ReviewAction>,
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
}

#[derive(Subcommand)]
enum ModelsAction {
    /// Start the model server with the configured model folder as `HF_HUB_CACHE`.
    Start,
}

#[derive(Subcommand, Clone, Copy)]
enum HookKind {
    /// UserPromptSubmit.
    Prompt,
    /// PreToolUse.
    PreTool,
    /// Stop.
    Stop,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Hook { hook } => {
            // A hook never blocks Claude Code because of an internal error.
            if let Err(err) = hooks::run(hook, cli.project.as_deref()) {
                eprintln!("vg hook: {err:#}");
            }
            return ExitCode::SUCCESS;
        }
        Command::Init => commands::init(cli.project.as_deref()),
        Command::Build { document } => commands::build(cli.project.as_deref(), &document),
        Command::Review { action } => {
            commands::review(cli.project.as_deref(), action.unwrap_or(ReviewAction::List))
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
