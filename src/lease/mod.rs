//! The Lease that lets each run key act once. It holds the claim of the current
//! run and the keys of the finished ones.
//!
//! The optimistic lock is `metadata.resourceVersion`: every change is a
//! `replace` of the object that was read, and a 409 means reading it again.

mod backoff;
mod content;
mod record;

use std::time::Duration;

use k8s_openapi::api::coordination::v1::Lease;
use kube::Client;
use kube::api::{Api, PostParams};

use crate::FIELD_MANAGER;
use crate::failure::{CallError, EXIT_LEASE, Failure, call};
use backoff::{Backoff, random};
pub use record::{Outcome, warn_not_recorded};

/// How long a run waits for the claim of another one.
const CLAIM_WAIT: Duration = Duration::from_secs(30);

pub struct Settings {
    pub name: String,
    pub annotation_prefix: String,
    pub claim_ttl_seconds: i32,
    pub history_size: usize,
    /// Ignore claims and finished keys.
    pub force: bool,
}

pub enum Decision {
    /// This run acts. The Lease is the one that holds its claim.
    Act(Box<Lease>, &'static str),
    /// Another run did the work.
    Skip(&'static str),
    Busy,
}

pub struct RunLock {
    api: Api<Lease>,
    settings: Settings,
    holder: String,
}

impl RunLock {
    pub fn new(client: Client, namespace: &str, pod_name: &str, settings: Settings) -> Self {
        RunLock {
            api: Api::namespaced(client, namespace),
            // Two jobs in one pod, or a retry, are different holders.
            holder: format!("{pod_name}/{:016x}", random()),
            settings,
        }
    }

    pub fn holder(&self) -> &str {
        &self.holder
    }

    /// Decides whether this run acts. `was_applied` looks at the target for the
    /// key of a claim that another run left behind.
    pub async fn claim(
        &self,
        key: &str,
        was_applied: impl AsyncFn(&str) -> Result<bool, Failure>,
    ) -> Result<Decision, Failure> {
        let mut backoff = Backoff::new(CLAIM_WAIT);
        loop {
            let mut lease = self.get().await?;
            let mut done = self.done_keys(&lease)?;
            if !self.settings.force && done.iter().any(|k| k == key) {
                return Ok(Decision::Skip("skipped-done"));
            }

            let mut decision = "claimed";
            let mut recorded = false;
            if let Some(claim) = self.current_claim(&lease) {
                if claim.ambiguous || claim.stale {
                    decision = if claim.ambiguous {
                        "took-over-ambiguous"
                    } else {
                        "took-over-stale"
                    };
                    if was_applied(&claim.key).await? {
                        self.add_done(&mut done, &claim.key);
                        recorded = claim.key == key && !self.settings.force;
                    }
                } else if !self.settings.force {
                    if backoff.wait().await {
                        continue;
                    }
                    return Ok(Decision::Busy);
                }
            }

            self.set_done_keys(&mut lease, &done);
            if recorded {
                self.clear_claim(&mut lease);
            } else {
                self.set_claim(&mut lease, key);
            }
            match self.replace(&lease, false).await {
                Ok(_) if recorded => return Ok(Decision::Skip("recorded-after-verify")),
                Ok(lease) => return Ok(Decision::Act(Box::new(lease), decision)),
                Err(error) if error.status() == Some(409) => {
                    if !backoff.wait().await {
                        return Ok(Decision::Busy);
                    }
                }
                Err(error) => return Err(self.failure(error, "update")),
            }
        }
    }

    /// Checks for a dry run that a real one could claim the Lease.
    pub async fn check(&self, key: &str) -> Result<(), Failure> {
        let mut lease = self.get().await?;
        self.set_claim(&mut lease, key);
        match self.replace(&lease, true).await {
            Err(error) if error.status() != Some(409) => Err(self.failure(error, "update")),
            _ => Ok(()),
        }
    }

    async fn get(&self) -> Result<Lease, Failure> {
        call(self.api.get(&self.settings.name))
            .await
            .map_err(|error| self.failure(error, "read"))
    }

    async fn replace(&self, lease: &Lease, dry_run: bool) -> Result<Lease, CallError> {
        let params = PostParams {
            dry_run,
            field_manager: Some(FIELD_MANAGER.to_owned()),
        };
        call(self.api.replace(&self.settings.name, &params, lease)).await
    }

    fn failure(&self, error: CallError, verb: &str) -> Failure {
        let name = &self.settings.name;
        match error.status() {
            Some(403 | 404) => Failure::new(
                EXIT_LEASE,
                anyhow::Error::new(error).context(format!(
                    "cannot {verb} the Lease {name}; the chart and the Kustomize base create it \
                     and its Role rule, for example with helm upgrade"
                )),
            ),
            _ => Failure::api(error, format!("failed to {verb} the Lease {name}")),
        }
    }
}
