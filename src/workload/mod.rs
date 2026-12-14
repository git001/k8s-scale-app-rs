//! The Deployment or StatefulSet that a run acts on.

use clap::ValueEnum;
use k8s_openapi::api::apps::v1::{Deployment, StatefulSet};
use k8s_openapi::api::autoscaling::v1::Scale;
use kube::Client;
use kube::api::{Api, ApiResource, DynamicObject, Patch, PatchParams};
use serde_json::{Value, json};

use crate::FIELD_MANAGER;
use crate::failure::{CallError, call};

const RESTART_ANNOTATION: &str = "kubectl.kubernetes.io/restartedAt";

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

    pub async fn rollout_in_progress(&self) -> Result<bool, CallError> {
        let object = call(self.api.get(&self.name)).await?;
        Ok(rollout_in_progress(
            self.kind,
            object.metadata.generation.unwrap_or(0),
            &object.data,
        ))
    }
}

/// The rules of `kubectl rollout status`, plus the ready replicas.
fn rollout_in_progress(kind: Kind, generation: i64, object: &Value) -> bool {
    let spec = &object["spec"];
    let count = |name: &str| object["status"][name].as_i64().unwrap_or(0);
    let replicas = spec["replicas"].as_i64().unwrap_or(1);

    if generation != count("observedGeneration") {
        return true;
    }
    if count("readyReplicas") < replicas || count("availableReplicas") < replicas {
        return true;
    }
    match kind {
        // Without the second part, a surge counts as finished: the old pod is
        // still ready while the new one starts.
        Kind::Deployment => {
            count("updatedReplicas") < replicas || count("replicas") > count("updatedReplicas")
        }
        Kind::StatefulSet => {
            let strategy = &spec["updateStrategy"];
            if strategy["type"] == "OnDelete" {
                // Kubernetes replaces no pods by itself.
                return false;
            }
            let partition = strategy["rollingUpdate"]["partition"].as_i64().unwrap_or(0);
            count("updatedReplicas") < replicas - partition
        }
    }
}

#[cfg(test)]
mod tests;
