use super::*;

fn object(replicas: i64, status: Value) -> Value {
    json!({ "spec": { "replicas": replicas }, "status": status })
}

fn status(replicas: i64, updated: i64, ready: i64) -> Value {
    json!({ "observedGeneration": 2, "replicas": replicas, "updatedReplicas": updated,
            "readyReplicas": ready, "availableReplicas": ready })
}

#[test]
fn a_finished_deployment() {
    let deployment = object(3, status(3, 3, 3));
    assert!(!rollout_in_progress(Kind::Deployment, 2, &deployment));
    // Scaled to 0: the status has no replica counts.
    let none = object(0, json!({ "observedGeneration": 2 }));
    assert!(!rollout_in_progress(Kind::Deployment, 2, &none));
}

#[test]
fn a_deployment_in_a_rollout() {
    let finished = object(3, status(3, 3, 3));
    assert!(
        rollout_in_progress(Kind::Deployment, 3, &finished),
        "the controller has not seen the new generation"
    );
    for (status, reason) in [
        (status(4, 2, 3), "not all pods are updated"),
        (status(3, 3, 2), "not all pods are ready"),
        (status(4, 3, 3), "an old pod is still there"),
    ] {
        let deployment = object(3, status);
        assert!(
            rollout_in_progress(Kind::Deployment, 2, &deployment),
            "{reason}"
        );
    }
}

#[test]
fn a_statefulset_follows_its_update_strategy() {
    let rolling = object(3, status(3, 1, 3));
    assert!(rollout_in_progress(Kind::StatefulSet, 2, &rolling));

    let mut partition = rolling.clone();
    partition["spec"]["updateStrategy"]["rollingUpdate"]["partition"] = json!(2);
    assert!(!rollout_in_progress(Kind::StatefulSet, 2, &partition));

    let mut on_delete = rolling;
    on_delete["spec"]["updateStrategy"]["type"] = json!("OnDelete");
    assert!(!rollout_in_progress(Kind::StatefulSet, 2, &on_delete));
}
