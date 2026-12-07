mod commands;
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
    version = concat!(env!("CARGO_PKG_VERSION"), " (vault-graph engine)"),
    about = "Checks Claude's work against the ontology of the project"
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
        about = "Create the ontology folder and connect this project to Claude Code: hooks in `.claude/settings.json` and the MCP server in `.mcp.json`. Settings that are already there are kept"
    )]
    Setup {
        #[arg(long)]
        #[arg(
            help = "Write the full path of this binary into the settings instead of `vg`. The settings then work on this machine only"
        )]
        absolute: bool,
    },
    #[command(about = "Say in plain sentences which rules a branch adds, changes or retires")]
    Diff {
        #[arg(long)]
        #[arg(
            help = "Git revision to compare with. Default: where this branch left the main branch"
        )]
        base: Option<String>,
    },
    #[command(
        about = "Check the ontology the way CI does: it loads, every rule passes its own test, and nothing is left over from a merge. Fails when not"
    )]
    Verify {
        #[arg(long)]
        #[arg(help = "Git revision to compare with for the summary of changed rules")]
        base: Option<String>,
    },
    #[command(hide = true)]
    #[command(about = "Install this binary as `vg`. The install script runs this")]
    Install {
        #[arg(long)]
        #[arg(help = "Folder to install into. Default: `~/.local/bin`")]
        bin_dir: Option<PathBuf>,
    },
    #[command(
        about = "Check the installation, the project settings and the model server, and say how to fix what is wrong"
    )]
    Doctor,
    #[command(
        about = "Build the ontology from documents. A folder means every .md, .markdown and .txt file in it. Documents that did not change are skipped"
    )]
    Build {
        #[arg(required = true)]
        #[arg(help = "Documents or folders to read")]
        paths: Vec<PathBuf>,
        #[arg(long)]
        #[arg(help = "Build again even when the document did not change")]
        force: bool,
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
    #[command(about = "Check one tool call and print the verdict")]
    Check {
        #[arg(long)]
        #[arg(help = "Tool name, for example Bash")]
        tool: String,
        #[arg(long)]
        #[arg(help = "Tool input as JSON")]
        input: String,
    },
    #[command(about = "Manage the model server")]
    Models {
        #[command(subcommand)]
        action: ModelsAction,
    },
    #[command(about = "Claude Code hooks. They read JSON from standard input")]
    Hook {
        #[command(subcommand)]
        hook: HookKind,
    },
    #[command(about = "Run the MCP server on standard input and output")]
    Mcp,
}

#[derive(Subcommand)]
enum ReviewAction {
    #[command(about = "List pending proposals")]
    List,
    #[command(about = "Approve a pending proposal")]
    Approve {
        #[arg(help = "Proposal id")]
        id: String,
    },
    #[command(about = "Reject a pending proposal")]
    Reject {
        #[arg(help = "Proposal id")]
        id: String,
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
}

#[derive(Subcommand)]
enum ModelsAction {
    #[command(about = "Start the model server with the configured model folder as `HF_HUB_CACHE`")]
    Start,
}

#[derive(Subcommand, Clone, Copy)]
enum HookKind {
    #[command(about = "SessionStart")]
    SessionStart,
    #[command(about = "UserPromptSubmit")]
    Prompt,
    #[command(about = "PreToolUse")]
    PreTool,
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
        Command::Hook { hook } => {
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
