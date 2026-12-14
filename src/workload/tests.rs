use super::*;

fn object(replicas: i64, status: Value) -> Value {
    json!({ "spec": { "replicas": replicas }, "status": status })
}

/// A Deployment that should have 3 replicas.
fn deployment(replicas: i64, updated: i64, available: i64) -> Value {
    object(
        3,
        json!({ "replicas": replicas,
                "updatedReplicas": updated, "availableReplicas": available }),
    )
}

fn progressing(mut deployment: Value, status: &str, reason: &str) -> Value {
    deployment["status"]["conditions"] = json!([
        { "type": "Available", "status": "True", "reason": "MinimumReplicasAvailable" },
        { "type": "Progressing", "status": status, "reason": reason },
    ]);
    deployment
}

fn deployment_rolls(object: &Value) -> bool {
    super::deployment_rolls(&object["spec"], &object["status"])
}

#[test]
fn a_finished_deployment() {
    assert!(!deployment_rolls(&deployment(3, 3, 3)));
    // Scaled to 0: the status has no replica counts.
    let none = object(0, json!({}));
    assert!(!deployment_rolls(&none));
}

#[test]
fn a_deployment_in_a_rollout() {
    for (object, reason) in [
        (deployment(4, 2, 3), "not all pods are updated"),
        (deployment(3, 3, 2), "not all new pods are available"),
        (deployment(4, 3, 3), "an old pod is still there"),
    ] {
        assert!(deployment_rolls(&object), "{reason}");
        let object = progressing(object, "True", "ReplicaSetUpdated");
        assert!(deployment_rolls(&object), "{reason}");
    }
    // The condition can still be the one of the previous rollout.
    let object = progressing(deployment(4, 1, 3), "True", "NewReplicaSetAvailable");
    assert!(deployment_rolls(&object));
}

#[test]
fn a_deployment_with_broken_pods_after_its_rollout() {
    let crashing = progressing(deployment(3, 3, 1), "True", "NewReplicaSetAvailable");
    assert!(!deployment_rolls(&crashing));
    let failed = progressing(deployment(4, 1, 3), "False", "ProgressDeadlineExceeded");
    assert!(!deployment_rolls(&failed));
}

#[test]
fn a_statefulset_follows_its_update_strategy() {
    let rolls = |object: &Value| statefulset_rolls(&object["spec"], &object["status"]);
    let mut object = object(
        3,
        json!({ "updatedReplicas": 1, "readyReplicas": 2,
                "currentRevision": "a", "updateRevision": "b" }),
    );
    assert!(rolls(&object));

    object["spec"]["updateStrategy"]["rollingUpdate"]["partition"] = json!(2);
    assert!(!rolls(&object));
    object["spec"]["updateStrategy"]["rollingUpdate"]["partition"] = json!(1);
    assert!(rolls(&object));

    object["spec"]["updateStrategy"] = json!({ "type": "OnDelete" });
    assert!(!rolls(&object));

    // Complete, but a pod is not ready.
    object["spec"]["updateStrategy"] = json!({ "type": "RollingUpdate" });
    object["status"]["currentRevision"] = json!("b");
    assert!(!rolls(&object));
}
