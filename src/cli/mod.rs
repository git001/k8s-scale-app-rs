//! The command line. Every option is also an environment variable.

mod coordination;
mod env;

use std::path::PathBuf;

use clap::{ArgGroup, Args, Parser, Subcommand};

pub use coordination::CoordinationArgs;
pub use env::parse_cli;

use crate::workload::Kind;

#[derive(Parser, Debug)]
#[command(
    version,
    about = "Scale or restart a Kubernetes Deployment or StatefulSet via the Kubernetes API"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Set the workload's replica count to a fixed value.
    Scale(ScaleArgs),
    /// Trigger a rolling restart by patching the pod template's `restartedAt` annotation.
    Restart(RestartArgs),
}

#[derive(Args, Debug)]
#[command(group(
    ArgGroup::new("workload")
        .required(true)
        .multiple(false)
        .args(["name", "deployment"])
))]
pub struct CommonArgs {
    /// Name of the workload
    #[arg(long, env = "K8S_SCALE_NAME")]
    pub name: Option<String>,

    /// Same as --name, for existing configurations
    #[arg(long, env = "K8S_SCALE_DEPLOYMENT")]
    pub deployment: Option<String>,

    /// Kind of the workload
    #[arg(long, env = "K8S_SCALE_KIND", value_enum, default_value_t = Kind::Deployment)]
    pub kind: Kind,

    /// Namespace of the workload
    #[arg(long, env = "K8S_SCALE_NAMESPACE")]
    pub namespace: String,

    /// Submit as a server-side dry-run; no changes are persisted
    #[arg(long, env = "K8S_SCALE_DRY_RUN", default_value_t = false)]
    pub dry_run: bool,

    /// Path to a PEM bundle of additional CA certificates to trust,
    /// merged with the in-cluster / kubeconfig CA chain
    #[arg(long, env = "K8S_SCALE_EXTRA_CA_BUNDLE")]
    pub extra_ca_bundle: Option<PathBuf>,

    #[command(flatten)]
    pub coordination: CoordinationArgs,
}

impl CommonArgs {
    pub fn workload_name(&self) -> &str {
        self.name
            .as_deref()
            .or(self.deployment.as_deref())
            .expect("clap requires --name or --deployment")
    }
}

#[derive(Args, Debug)]
pub struct ScaleArgs {
    /// Desired replica count (>= 0)
    #[arg(long, env = "K8S_SCALE_REPLICAS")]
    pub replicas: i32,

    #[command(flatten)]
    pub common: CommonArgs,
}

#[derive(Args, Debug)]
pub struct RestartArgs {
    #[command(flatten)]
    pub common: CommonArgs,

    /// Restart even if a rollout of the workload is in progress
    #[arg(
        long,
        env = "K8S_SCALE_ALLOW_OVERLAPPING_ROLLOUT",
        default_value_t = false
    )]
    pub allow_overlapping_rollout: bool,
}

#[cfg(test)]
mod tests;
