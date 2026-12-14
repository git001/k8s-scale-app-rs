//! What a run does to the workload.

use tracing::info;

use super::Run;
use crate::failure::{CallError, Failure};

#[derive(Clone, Copy, Debug)]
pub enum Action {
    Scale { replicas: i32 },
    Restart { check_rollout: bool },
}

impl Run<'_> {
    pub(super) async fn act(&self) -> Result<(), CallError> {
        match self.action {
            Action::Scale { replicas } => {
                let actual = self.workload.scale(replicas).await?.unwrap_or(replicas);
                info!(
                    kind = %self.kind.as_str(),
                    name = %self.name,
                    namespace = %self.namespace,
                    replicas = actual,
                    dry_run = self.dry_run,
                    "scale request completed"
                );
            }
            Action::Restart { .. } => {
                let now = jiff::Timestamp::now().to_string();
                self.workload
                    .restart(&now, &self.lock.key_annotation(), &self.key)
                    .await?;
                info!(
                    kind = %self.kind.as_str(),
                    name = %self.name,
                    namespace = %self.namespace,
                    restarted_at = %now,
                    dry_run = self.dry_run,
                    "restart request completed"
                );
            }
        }
        Ok(())
    }

    pub(super) fn action_failed(&self, error: CallError) -> Failure {
        let context = match self.action {
            Action::Scale { .. } => {
                format!("failed to patch scale for {}/{}", self.namespace, self.name)
            }
            Action::Restart { .. } => format!("failed to patch {}", self.target()),
        };
        Failure::api(error, context)
    }

    pub(super) fn target(&self) -> String {
        format!("{} {}/{}", self.kind.as_str(), self.namespace, self.name)
    }
}
