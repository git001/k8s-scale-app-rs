//! The end of a run: its outcome goes to the Lease.

use std::time::Duration;

use k8s_openapi::api::coordination::v1::Lease;
use tracing::warn;

use super::RunLock;
use super::backoff::Backoff;
use crate::failure::Failure;

/// How long a run tries to record its outcome.
const RECORD_WAIT: Duration = Duration::from_secs(15);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    Done,
    NotApplied,
    /// The API server may have applied the action.
    Ambiguous,
}

impl RunLock {
    /// Records what came of the action. `lease` is the one from the claim.
    pub async fn record(&self, lease: Lease, key: &str, outcome: Outcome) -> Result<(), Failure> {
        let mut backoff = Backoff::new(RECORD_WAIT);
        let mut lease = lease;
        loop {
            let error = match self.try_record(lease, key, outcome).await {
                Ok(()) => return Ok(()),
                Err(error) => error,
            };
            lease = loop {
                if !backoff.wait().await {
                    return Err(error);
                }
                if let Ok(lease) = self.get().await {
                    break lease;
                }
            };
        }
    }

    async fn try_record(
        &self,
        mut lease: Lease,
        key: &str,
        outcome: Outcome,
    ) -> Result<(), Failure> {
        // After a long action, another run may hold the claim.
        let ours = self.holds(&lease);
        if outcome == Outcome::Done {
            let mut done = self.done_keys(&lease)?;
            self.add_done(&mut done, key);
            self.set_done_keys(&mut lease, &done);
        } else if !ours {
            return Ok(());
        }
        if ours {
            match outcome {
                Outcome::Done | Outcome::NotApplied => self.clear_claim(&mut lease),
                Outcome::Ambiguous => self.mark_ambiguous(&mut lease),
            }
        }
        match self.replace(&lease, false).await {
            Ok(_) => Ok(()),
            Err(error) => Err(self.failure(error, "update")),
        }
    }
}

/// Logs that the outcome is not in the Lease. The claim stays, and the next run
/// after its end looks at the target.
pub fn warn_not_recorded(failure: &Failure, outcome: Outcome) {
    warn!(outcome = ?outcome, error = %format!("{:#}", failure.error), "cannot record the outcome in the Lease");
}
