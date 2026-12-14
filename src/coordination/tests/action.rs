//! What comes of the action, and the rollout check.

use serde_json::json;

use super::stub::{Api, Patch};
use super::*;
use crate::failure::EXIT_LEASE;

#[tokio::test(start_paused = true)]
async fn after_a_refused_action_the_retry_runs() {
    let api = shared(Api {
        patch: Patch::Refuse(422),
        ..Api::default()
    });
    assert_eq!(run(&api, &RESTART).await, EXIT_API);
    assert_eq!(api.lock().unwrap().lease_annotation("current-key"), None);
    assert_eq!(api.lock().unwrap().done(), [""; 0]);

    api.lock().unwrap().patch = Patch::Apply;
    assert_eq!(run(&api, &RESTART).await, 0);
    assert_eq!(api.lock().unwrap().patches, 2);
}

#[tokio::test(start_paused = true)]
async fn after_a_timeout_the_next_run_looks_at_the_target() {
    for (applied, patches) in [(true, 1), (false, 2)] {
        let api = shared(Api {
            patch: Patch::Silent(applied),
            ..Api::default()
        });
        assert_eq!(run(&api, &RESTART).await, EXIT_API);
        let state = api.lock().unwrap().lease_annotation("current-state");
        assert_eq!(state.as_deref(), Some("ambiguous"));

        api.lock().unwrap().patch = Patch::Apply;
        assert_eq!(run(&api, &RESTART).await, 0);
        let api = api.lock().unwrap();
        assert_eq!(api.patches, patches, "applied: {applied}");
        assert_eq!(api.done(), [KEY]);
    }
}

#[tokio::test(start_paused = true)]
async fn a_server_error_is_ambiguous() {
    let api = Api {
        patch: Patch::Refuse(503),
        ..Api::default()
    };
    let (code, api) = restart(api).await;
    assert_eq!(code, EXIT_API);
    assert_eq!(
        api.lease_annotation("current-state").as_deref(),
        Some("ambiguous")
    );
}

#[tokio::test(start_paused = true)]
async fn force_acts_despite_the_lease_and_records_the_key() {
    let mut api = Api::with_claim("job:other", "running", 1);
    api.set_done(&[KEY]);
    let setup = Setup {
        force: true,
        ..RESTART
    };
    let (code, api) = run_once(api, &setup).await;
    assert_eq!((code, api.patches), (0, 1));
    assert_eq!(api.done(), [KEY]);
}

#[tokio::test(start_paused = true)]
async fn a_rollout_in_progress_stops_a_restart() {
    let rolling = || {
        let mut api = Api::default();
        api.workload["status"]["updatedReplicas"] = json!(0);
        api
    };
    let (code, api) = restart(rolling()).await;
    assert_eq!((code, api.patches), (EXIT_BUSY, 0));
    assert_eq!(api.lease_annotation("current-key"), None);
    assert_eq!(api.done(), [""; 0]);

    for action in [
        Action::Restart {
            check_rollout: false,
        },
        Action::Scale { replicas: 3 },
    ] {
        let setup = Setup { action, ..RESTART };
        let (code, api) = run_once(rolling(), &setup).await;
        assert_eq!((code, api.patches), (0, 1), "{action:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn an_action_that_cannot_be_recorded_is_a_success() {
    let api = Api {
        replaces_left: 1,
        ..Api::default()
    };
    let (code, api) = restart(api).await;
    assert_eq!((code, api.patches), (0, 1));
    assert_eq!(
        api.lease_annotation("current-state").as_deref(),
        Some("running")
    );
}

#[tokio::test(start_paused = true)]
async fn a_dry_run_does_not_use_up_the_key() {
    let setup = Setup {
        dry_run: true,
        ..RESTART
    };
    let (code, api) = run_once(Api::default(), &setup).await;
    assert_eq!((code, api.patches, api.replaced.len()), (0, 1, 0));
    let api = Api {
        lease_status: Some(404),
        ..Api::default()
    };
    assert_eq!(run_once(api, &setup).await.0, EXIT_LEASE);
}

#[tokio::test(start_paused = true)]
async fn scale_takes_over_without_looking_at_the_target() {
    let mut api = Api::with_claim(KEY, "ambiguous", 1);
    api.set_applied(KEY);
    let setup = Setup {
        action: Action::Scale { replicas: 3 },
        ..RESTART
    };
    let (code, api) = run_once(api, &setup).await;
    assert_eq!((code, api.patches), (0, 1));
}

#[tokio::test(start_paused = true)]
async fn a_restart_waits_for_the_controller_to_see_the_last_change() {
    for (reads, expected) in [(3, (0, 1)), (u32::MAX, (EXIT_BUSY, 0))] {
        let api = Api {
            observed_after: reads,
            ..Api::default()
        };
        let (code, api) = restart(api).await;
        assert_eq!((code, api.patches), expected, "after {reads} reads");
    }
}
