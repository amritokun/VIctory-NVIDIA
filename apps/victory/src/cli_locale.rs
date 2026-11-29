use std::ffi::OsString;

use clap::error::{ContextKind, ErrorKind};
use clap::{Command, CommandFactory, FromArgMatches};
use victory_core::i18n::{Args, LANGUAGE_SETTING, current, english, tr, try_format};

pub fn parse<T: CommandFactory + FromArgMatches>(args: Vec<OsString>) -> T {
    let explicit = args.windows(2).filter_map(|pair| {
        (pair[0] == "--set").then(|| pair[1].to_str()).flatten()
            .and_then(|arg| arg.split_once('='))
            .filter(|(key, _)| key.trim() == LANGUAGE_SETTING)
            .map(|(_, value)| value.trim())
    }).last().or_else(|| args.iter().filter_map(|arg| {
        arg.to_str()?.strip_prefix("--set=")?.split_once('=')
            .filter(|(key, _)| key.trim() == LANGUAGE_SETTING).map(|(_, value)| value.trim())
    }).last());
    victory_core::init_ui_language(explicit, false);
    let command = localize(T::command(), "cli");
    let result = command.try_get_matches_from(args).and_then(|matches| T::from_arg_matches(&matches));
    match result {
        Ok(parsed) => parsed,
        Err(error) => exit_parse_error(error),
    }
}

fn message(id: &str) -> Option<String> {
    try_format(current(), id, &Args::new())
}

fn localize(command: Command, domain: &str) -> Command {
    let usage = tr!("cli-usage");
    let mut command = command
        .help_template(format!("{{about-with-newline}}\n{usage} {{usage}}\n\n{{all-args}}"))
        .subcommand_help_heading(tr!("cli-commands"))
        .mut_args(|arg| {
            let id = format!("{domain}-arg-{}", arg.get_id().as_str().replace('_', "-"));
            let heading = if arg.is_positional() { tr!("cli-arguments") } else { tr!("cli-options") };
            if let Some(help) = message(&id) {
                arg.help(help.clone()).long_help(help).help_heading(heading)
            } else {
                arg.help_heading(heading)
            }
        })
        .mut_subcommands(|child| {
            let domain = format!("{domain}-{}", child.get_name());
            localize(child, &domain)
        });
    if let Some(about) = message(&format!("{domain}-about")) {
        command = command.about(about.clone()).long_about(about);
    }
    command
}

fn exit_parse_error(error: clap::Error) -> ! {
    if current() == english() || matches!(error.kind(), ErrorKind::DisplayHelp | ErrorKind::DisplayVersion) {
        error.exit();
    }
    let key = match error.kind() {
        ErrorKind::InvalidValue | ErrorKind::ValueValidation => "cli-error-value",
        ErrorKind::UnknownArgument => "cli-error-unknown-argument",
        ErrorKind::InvalidSubcommand => "cli-error-subcommand",
        ErrorKind::MissingRequiredArgument => "cli-error-missing",
        ErrorKind::MissingSubcommand => "cli-error-missing-command",
        ErrorKind::ArgumentConflict => "cli-error-conflict",
        ErrorKind::TooManyValues | ErrorKind::TooFewValues | ErrorKind::WrongNumberOfValues => "cli-error-count",
        ErrorKind::InvalidUtf8 => "cli-error-encoding",
        _ => "cli-error-parse",
    };
    let detail = error.get(ContextKind::InvalidArg)
        .or_else(|| error.get(ContextKind::InvalidSubcommand))
        .or_else(|| error.get(ContextKind::InvalidValue))
        .map(ToString::to_string).unwrap_or_default();
    eprintln!("{}", tr!(key, "detail" => detail));
    if let Some(usage) = error.get(ContextKind::Usage) {
        let usage = usage.to_string();
        eprintln!("{} {}", tr!("cli-usage"), usage.trim_start_matches("Usage:").trim_start());
    }
    eprintln!("{}", tr!("cli-error-help"));
    std::process::exit(error.exit_code());
}
