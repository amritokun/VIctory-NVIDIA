//! Repository maintenance. Run with `cargo xtask <command>`.

mod policy;
mod i18n;

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};
use clap::{CommandFactory, FromArgMatches, Parser, Subcommand};
use victory_i18n::tr;

#[derive(Parser)]
#[command(name = "xtask")]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Validate the message catalogs or generate their script projection.
    I18n {
        #[command(subcommand)]
        action: I18nAction,
    },
    /// Enforce the asset policy: the repository holds only small text files
    /// we wrote. Checks tracked and untracked-but-not-ignored files.
    Policy {
        /// Check only what is staged for commit (used by the pre-commit hook).
        #[arg(long)]
        staged: bool,
    },
    /// Point git at .githooks/ so every commit runs the policy check.
    InstallHooks,
}

#[derive(Subcommand)]
enum I18nAction {
    Check,
    Generate,
}

fn main() -> Result<()> {
    victory_i18n::init(None, None);
    let root = workspace_root();
    let parsed = help(Cli::command()).try_get_matches().and_then(|matches| Cli::from_arg_matches(&matches));
    let cli = parsed.unwrap_or_else(|error| {
        if victory_i18n::current() != victory_i18n::english()
            && !matches!(error.kind(), clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion)
        {
            eprintln!("{}", tr!("xtask-invalid-arguments", "invocation" => "cargo xtask --help"));
        }
        error.exit()
    });
    match cli.command {
        Cmd::I18n { action } => i18n::run(&root, matches!(action, I18nAction::Generate)),
        Cmd::Policy { staged } => policy::run(&root, staged),
        Cmd::InstallHooks => {
            let status = Command::new("git")
                .args(["config", "core.hooksPath", ".githooks"])
                .current_dir(&root)
                .status()
                .with_context(|| tr!("xtask-running-git"))?;
            anyhow::ensure!(
                status.success(),
                "{}", tr!("xtask-git-config-failed")
            );
            println!("{}", tr!("xtask-hooks-installed"));
            Ok(())
        }
    }
}

fn help(command: clap::Command) -> clap::Command {
    let id = format!("xtask-help-{}", command.get_name());
    command
        .about(tr!(&id))
        .help_template(format!("{{about-with-newline}}\n{} {{usage}}\n\n{{all-args}}", tr!("cli-usage")))
        .subcommand_help_heading(tr!("cli-commands"))
        .mut_args(|arg| {
            let arg = if arg.get_id() == "staged" { arg.help(tr!("xtask-help-staged")) } else { arg };
            arg.help_heading(tr!("cli-options"))
        })
        .mut_subcommands(help)
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask lives in the workspace")
        .into()
}
