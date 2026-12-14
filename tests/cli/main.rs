//! CLI tests that do not require access to a Kubernetes cluster.
//!
//! These exercise the argument parser, validation branches, and help output
//! so they run in any environment (CI, offline, sandbox).

mod args;
mod coordination;
mod env;
mod help;
mod log;

use std::process::{Command, Output};

const BIN: &str = env!("CARGO_BIN_EXE_k8s-scale-app-rs");

/// A Command without the K8S_SCALE_* variables of the parent process.
fn bare_cmd() -> Command {
    let mut cmd = Command::new(BIN);
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().starts_with("K8S_SCALE_") {
            cmd.env_remove(key);
        }
    }
    cmd
}

/// The same with complete settings for the run coordination.
fn clean_cmd() -> Command {
    let mut cmd = bare_cmd();
    cmd.env("K8S_SCALE_LEASE", "lock")
        .env("K8S_SCALE_JOB", "job")
        .env("K8S_SCALE_TRIGGER", "api");
    cmd
}

/// Expects exit code 2 and returns stderr.
fn usage_error(out: &Output) -> String {
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert_eq!(out.status.code(), Some(2), "{stderr}");
    stderr
}
