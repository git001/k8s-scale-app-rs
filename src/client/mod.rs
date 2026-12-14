//! The Kubernetes client, with optional extra CA certificates.

use std::path::Path;

use anyhow::{Context, Result, bail};
use kube::{Client, Config};
use tracing::info;

pub async fn build_client(extra_ca_bundle: Option<&Path>) -> Result<Client> {
    let mut config = Config::infer()
        .await
        .context("failed to infer Kubernetes config (in-cluster or KUBECONFIG)")?;

    if let Some(path) = extra_ca_bundle {
        let pem_bytes = std::fs::read(path)
            .with_context(|| format!("failed to read CA bundle {}", path.display()))?;
        let extra_certs = parse_pem_certificates(&pem_bytes)
            .with_context(|| format!("failed to parse PEM in {}", path.display()))?;
        if extra_certs.is_empty() {
            bail!(
                "CA bundle {} contains no CERTIFICATE entries",
                path.display()
            );
        }
        info!(
            path = %path.display(),
            count = extra_certs.len(),
            "merging extra CA certificates into trust store"
        );
        merge_extra_certs(&mut config, extra_certs);
    }

    Client::try_from(config).context("failed to build Kubernetes client")
}

/// Adds the extra CA certificates to those of the config, which stay trusted.
fn merge_extra_certs(config: &mut Config, extra_certs: Vec<Vec<u8>>) {
    match config.root_cert.as_mut() {
        Some(existing) => existing.extend(extra_certs),
        None => config.root_cert = Some(extra_certs),
    }
}

fn parse_pem_certificates(data: &[u8]) -> Result<Vec<Vec<u8>>> {
    let parsed = pem::parse_many(data).context("PEM parse error")?;
    Ok(parsed
        .into_iter()
        .filter(|p| p.tag() == "CERTIFICATE")
        .map(|p| p.into_contents())
        .collect())
}

#[cfg(test)]
mod tests;
