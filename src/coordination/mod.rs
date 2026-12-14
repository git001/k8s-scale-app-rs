//! One run: claim the Lease, act, record the outcome.

mod action;

use std::time::Duration;

use anyhow::anyhow;
use k8s_openapi::api::coordination::v1::Lease;
use tracing::{info, warn};

use crate::failure::{EXIT_API, EXIT_BUSY, Failure};
use crate::lease::{Decision, Outcome, RunLock, warn_not_recorded};
use crate::workload::{Kind, Workload};
pub use action::Action;

/// Limit of a whole run, below the default run timeout of a vigil job (2
/// minutes). The limits of the single steps add up to this at worst.
const RUN_TIMEOUT: Duration = Duration::from_secs(115);

pub struct Run<'a> {
    pub lock: RunLock,
    pub workload: Workload,
    pub action: Action,
    pub key: String,
    pub key_source: &'static str,
    pub job: &'a str,
    pub kind: Kind,
    pub name: &'a str,
    pub namespace: &'a str,
    pub dry_run: bool,
    pub force: bool,
}

impl Run<'_> {
    pub async fn execute(&self) -> Result<(), Failure> {
        match tokio::time::timeout(RUN_TIMEOUT, self.coordinate()).await {
            Ok(result) => result,
            Err(_) => Err(Failure::new(
                EXIT_API,
                anyhow!(
                    "the run did not end within {} seconds",
                    RUN_TIMEOUT.as_secs()
                ),
            )),
        }
    }

    async fn coordinate(&self) -> Result<(), Failure> {
        if self.dry_run {
            // A dry run must not use up the key of the real one.
            self.lock.check(&self.key).await?;
            self.log_decision("dry-run");
            return self.act().await.map_err(|error| self.action_failed(error));
        }
        if self.force {
            warn!(key = %self.key, "--force: finished runs and claims are ignored");
        }

        let lease = match self.lock.claim(&self.key, self.was_applied()).await? {
            Decision::Act(lease, decision) => {
                self.log_decision(decision);
                *lease
            }
            Decision::Skip(decision) => {
                self.log_decision(decision);
                return Ok(());
            }
            Decision::Busy => {
                self.warn_decision("busy");
                return Err(Failure::new(
                    EXIT_BUSY,
                    anyhow!("another run of the job {} holds the claim", self.job),
                ));
            }
        };

        if matches!(
            self.action,
            Action::Restart {
                check_rollout: true
            }
        ) {
            self.refuse_overlapping_rollout(&lease).await?;
        }

        match self.act().await {
            Ok(()) => {
                // The action is done, so a retry would be wrong.
                self.record(lease, Outcome::Done).await;
                Ok(())
            }
            Err(error) => {
                let outcome = if error.maybe_applied() {
                    Outcome::Ambiguous
                } else {
                    Outcome::NotApplied
                };
                self.record(lease, outcome).await;
                Err(self.action_failed(error))
            }
        }
    }

    /// Whether the run with this key reached the target. Repeating a `scale` is
    /// harmless, so only `restart` has to look.
    fn was_applied(&self) -> impl AsyncFn(&str) -> Result<bool, Failure> {
        async |key: &str| {
            if !matches!(self.action, Action::Restart { .. }) {
                return Ok(false);
            }
            match self.workload.restart_key(&self.lock.key_annotation()).await {
                Ok(applied) => Ok(applied.as_deref() == Some(key)),
                Err(error) => Err(Failure::api(
                    error,
                    format!("failed to read {}", self.target()),
                )),
            }
        }
    }

    async fn refuse_overlapping_rollout(&self, lease: &Lease) -> Result<(), Failure> {
        let failure = match self.workload.rollout_in_progress().await {
            Ok(false) => return Ok(()),
            Ok(true) => {
                self.warn_decision("rollout-in-progress");
                Failure::new(
                    EXIT_BUSY,
                    anyhow!("a rollout of {} is in progress", self.target()),
                )
            }
            Err(error) => Failure::api(error, format!("failed to read {}", self.target())),
        };
        self.record(lease.clone(), Outcome::NotApplied).await;
        Err(failure)
    }

    async fn record(&self, lease: Lease, outcome: Outcome) {
        if let Err(failure) = self.lock.record(lease, &self.key, outcome).await {
            warn_not_recorded(&failure, outcome);
        }
    }

    fn log_decision(&self, decision: &str) {
        info!(job = %self.job, key = %self.key, key_source = %self.key_source,
              decision = %decision, holder = %self.lock.holder(), "run");
    }

    fn warn_decision(&self, decision: &str) {
        warn!(job = %self.job, key = %self.key, key_source = %self.key_source,
              decision = %decision, holder = %self.lock.holder(), "run");
    }
}

#[cfg(test)]
mod tests;
