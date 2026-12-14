use clap::error::ErrorKind;
use clap::{CommandFactory, Parser};

use super::Cli;
use crate::log;

/// Parses the command line and refuses unknown `K8S_SCALE_*` variables. They
/// come first, because `K8S_SCALE_REPLICA` is the cause of a missing `--replicas`.
/// `--help` and `--version` still work.
pub fn parse_cli() -> Cli {
    let parsed = Cli::try_parse();
    if !parsed.as_ref().is_err_and(|e| !e.use_stderr()) {
        reject_unknown_env();
    }
    parsed.unwrap_or_else(|error| exit(&error))
}

/// Like `clap::Error::exit`, but a usage error goes to the log.
fn exit(error: &clap::Error) -> ! {
    if error.use_stderr() {
        let message = error.to_string();
        log::error(message.trim_start_matches("error: "));
        std::process::exit(error.exit_code());
    }
    error.exit()
}

fn reject_unknown_env() {
    let mut command = Cli::command();
    let mut known: Vec<String> = command
        .get_subcommands()
        .flat_map(|subcommand| subcommand.get_arguments())
        .filter_map(|arg| arg.get_env())
        .map(|env| env.to_string_lossy().into_owned())
        .collect();
    known.sort();
    known.dedup();

    let names = std::env::vars_os().map(|(name, _)| name.to_string_lossy().into_owned());
    let unknown = unknown_env_vars(names, &known);
    if !unknown.is_empty() {
        let message = format!(
            "unknown environment variable: {}\n\nKnown: {}",
            unknown.join(", "),
            known.join(", ")
        );
        exit(&command.error(ErrorKind::UnknownArgument, message));
    }
}

/// The `K8S_SCALE_*` names that are not in `known`. A typo must not pass:
/// `K8S_SCALE_DRY_RUNN=true` would turn a dry run into a real change.
fn unknown_env_vars(names: impl Iterator<Item = String>, known: &[String]) -> Vec<String> {
    let mut unknown: Vec<String> = names
        .filter(|name| name.starts_with("K8S_SCALE_"))
        .filter(|name| !known.contains(name) && !is_service_link(name))
        .collect();
    unknown.sort();
    unknown
}

/// Kubernetes sets `<SERVICE>_SERVICE_HOST`, `<SERVICE>_PORT_8443_TCP` and so on
/// for each Service in the namespace, so a Service named `k8s-scale-app-rs`
/// produces such names. No variable of this tool contains `_PORT`.
fn is_service_link(name: &str) -> bool {
    name.ends_with("_SERVICE_HOST")
        || name.contains("_SERVICE_PORT")
        || name.ends_with("_PORT")
        || name.contains("_PORT_")
}
