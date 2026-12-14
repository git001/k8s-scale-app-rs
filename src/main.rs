mod cli;
mod client;
mod coordination;
mod failure;
mod lease;
mod log;
mod run_key;
mod workload;

use std::process::ExitCode;

use mimalloc::MiMalloc;

use cli::{Command, ScaleArgs, parse_cli};
use client::build_client;
use coordination::{Action, Run};
use failure::{EXIT_CONFIG, Failure};
use lease::RunLock;
use run_key::run_key;
use workload::Workload;

#[global_allocator]
static GLOBAL: MiMalloc = MiMalloc;

const FIELD_MANAGER: &str = "k8s-scale-app-rs";

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(failure) => {
            eprintln!("Error: {:?}", failure.error);
            ExitCode::from(failure.code)
        }
    }
}

async fn run() -> Result<(), Failure> {
    log::init();

    // rustls 0.23 requires a process-wide crypto provider to be installed
    // before any TLS handshake. kube does not do that, so install aws-lc-rs.
    rustls::crypto::aws_lc_rs::default_provider()
        .install_default()
        .map_err(|_| anyhow::anyhow!("failed to install the rustls aws-lc-rs crypto provider"))?;

    let cli = parse_cli();
    let (common, action) = match cli.command {
        Command::Scale(ScaleArgs { common, replicas }) => {
            if replicas < 0 {
                return Err(Failure::new(
                    EXIT_CONFIG,
                    anyhow::anyhow!("--replicas must be >= 0, got {replicas}"),
                ));
            }
            (common, Action::Scale { replicas })
        }
        Command::Restart(args) => (
            args.common,
            Action::Restart {
                check_rollout: !args.allow_overlapping_rollout,
            },
        ),
    };

    let coordination = &common.coordination;
    let source = coordination.source();
    let key = run_key(&coordination.job, &source, jiff::Timestamp::now())
        .map_err(|error| Failure::new(EXIT_CONFIG, error))?;

    let client = build_client(common.extra_ca_bundle.as_deref()).await?;
    let lock = RunLock::new(
        client.clone(),
        &common.namespace,
        &coordination.pod_name,
        coordination.settings(),
    );
    let name = common.workload_name();
    let workload = Workload::new(client, &common.namespace, common.kind, name, common.dry_run);
    Run {
        lock,
        workload,
        action,
        key,
        key_source: source.as_str(),
        job: &coordination.job,
        kind: common.kind,
        name,
        namespace: &common.namespace,
        dry_run: common.dry_run,
        force: coordination.force,
    }
    .execute()
    .await
}
