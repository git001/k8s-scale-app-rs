//! Logging. Every message has a timestamp and goes to stderr, errors too, so
//! that the order in the log of a pod is right.

use std::ffi::OsStr;
use std::io::IsTerminal;

use tracing::Level;
use tracing_subscriber::EnvFilter;

const TARGET: &str = env!("CARGO_CRATE_NAME");

pub fn init() {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_ansi(ansi_enabled(
            std::io::stderr().is_terminal(),
            std::env::var_os("NO_COLOR").as_deref(),
        ))
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();
    std::panic::set_hook(Box::new(|panic| error(&panic.to_string())));
}

/// Logs an error as one line, even if `RUST_LOG` would hide it.
pub fn error(message: &str) {
    let message = message.split_whitespace().collect::<Vec<_>>().join(" ");
    if tracing::enabled!(target: TARGET, Level::ERROR) {
        tracing::error!(target: TARGET, "{message}");
    } else {
        eprintln!("{} ERROR {message}", jiff::Timestamp::now());
    }
}

/// Colours only on a terminal: in a pod, the codes would end up in the logs.
/// A non-empty `NO_COLOR` turns them off there too.
fn ansi_enabled(is_terminal: bool, no_color: Option<&OsStr>) -> bool {
    is_terminal && no_color.is_none_or(OsStr::is_empty)
}

#[cfg(test)]
mod tests;
