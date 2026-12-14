//! The Deployment or StatefulSet that a run acts on.

use std::time::Duration;

use clap::ValueEnum;
use k8s_openapi::api::apps::v1::{Deployment, StatefulSet};
use k8s_openapi::api::autoscaling::v1::Scale;
use kube::Client;
use kube::api::{Api, ApiResource, DynamicObject, Patch, PatchParams};
use serde_json::{Value, json};

use crate::FIELD_MANAGER;
use crate::failure::{CallError, call};

const RESTART_ANNOTATION: &str = "kubectl.kubernetes.io/restartedAt";

/// How often and how long to wait for the controller of the workload.
const OBSERVE_ATTEMPTS: u32 = 10;
const OBSERVE_DELAY: Duration = Duration::from_millis(500);

/// The kinds of workload the CLI can act on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Kind {
    Deployment,
    #[value(name = "statefulset")]
    StatefulSet,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Deployment => "deployment",
            Kind::StatefulSet => "statefulset",
        }
    }
}

pub struct Workload {
    api: Api<DynamicObject>,
    kind: Kind,
    name: String,
    params: PatchParams,
}

impl Workload {
    pub fn new(client: Client, namespace: &str, kind: Kind, name: &str, dry_run: bool) -> Self {
        let resource = match kind {
            Kind::Deployment => ApiResource::erase::<Deployment>(&()),
            Kind::StatefulSet => ApiResource::erase::<StatefulSet>(&()),
        };
        Workload {
            api: Api::namespaced_with(client, namespace, &resource),
            kind,
            name: name.to_owned(),
            params: PatchParams {
                dry_run,
                field_manager: Some(FIELD_MANAGER.to_owned()),
                ..Default::default()
            },
        }
    }

    /// Returns the replica count from the answer, if it has one.
    pub async fn scale(&self, replicas: i32) -> Result<Option<i32>, CallError> {
        let patch = Patch::Merge(json!({ "spec": { "replicas": replicas } }));
        let scale: Scale = call(self.api.patch_scale(&self.name, &self.params, &patch)).await?;
        Ok(scale.spec.and_then(|spec| spec.replicas))
    }

    /// Writes the run key together with `restartedAt`, so that a later run can
    /// tell whether this one was applied.
    pub async fn restart(
        &self,
        restarted_at: &str,
        key_annotation: &str,
        key: &str,
    ) -> Result<(), CallError> {
        let patch = Patch::Merge(json!({
            "spec": { "template": { "metadata": { "annotations": {
                RESTART_ANNOTATION: restarted_at,
                key_annotation: key,
            } } } }
        }));
        call(self.api.patch(&self.name, &self.params, &patch))
            .await
            .map(|_| ())
    }

    /// The run key of the last restart by this tool.
    pub async fn restart_key(&self, key_annotation: &str) -> Result<Option<String>, CallError> {
        match call(self.api.get(&self.name)).await {
            Ok(object) => Ok(object.data["spec"]["template"]["metadata"]["annotations"]
                [key_annotation]
                .as_str()
                .map(str::to_owned)),
            // Nothing was applied to a workload that does not exist.
            Err(error) if error.status() == Some(404) => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Whether Kubernetes is replacing pods. A workload whose rollout has ended
    /// may restart even if its pods are not ready: a restart can be the remedy.
    pub async fn rollout_in_progress(&self) -> Result<bool, CallError> {
        for _ in 0..OBSERVE_ATTEMPTS {
            let object = call(self.api.get(&self.name)).await?;
            let (spec, status) = (&object.data["spec"], &object.data["status"]);
            let generation = object.metadata.generation.unwrap_or(0);
            if status["observedGeneration"].as_i64().unwrap_or(0) == generation {
                return Ok(match self.kind {
                    Kind::Deployment => deployment_rolls(spec, status),
                    Kind::StatefulSet => statefulset_rolls(spec, status),
                });
            }
            // The controller has not seen the last change, e.g. a scale just now.
            tokio::time::sleep(OBSERVE_DELAY).await;
        }
        Ok(true)
    }
}

fn deployment_rolls(spec: &Value, status: &Value) -> bool {
    let count = |name: &str| status[name].as_i64().unwrap_or(0);
    let updated = count("updatedReplicas");
    let old_pods = count("replicas") > updated;

    let conditions = status["conditions"].as_array();
    let progressing = conditions.and_then(|c| c.iter().find(|c| c["type"] == "Progressing"));
    if let Some(condition) = progressing {
        // The rollout has failed, e.g. ProgressDeadlineExceeded.
        if condition["status"] == "False" {
            return false;
        }
        // The controller has seen the rollout complete.
        if condition["reason"] == "NewReplicaSetAvailable" && !old_pods {
            return false;
        }
    }
    // The rules of "kubectl rollout status".
    updated < spec["replicas"].as_i64().unwrap_or(1)
        || old_pods
        || count("availableReplicas") < updated
}

fn statefulset_rolls(spec: &Value, status: &Value) -> bool {
    let strategy = &spec["updateStrategy"];
    if strategy["type"] == "OnDelete" {
        // Kubernetes replaces no pods by itself.
        return false;
    }
    match strategy["rollingUpdate"]["partition"].as_i64().unwrap_or(0) {
        // The controller sets both to the same value when the rollout is complete.
        0 => status["currentRevision"] != status["updateRevision"],
        // With a partition, they stay different.
        partition => {
            let expected = spec["replicas"].as_i64().unwrap_or(1) - partition;
            status["updatedReplicas"].as_i64().unwrap_or(0) < expected
        }
    }
}

#[cfg(test)]
mod tests;
