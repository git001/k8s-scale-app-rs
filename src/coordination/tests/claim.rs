//! Who may act: finished keys, claims of other runs, conflicts.

use serde_json::json;

use super::stub::{Api, annotation};
use super::*;
use crate::failure::EXIT_LEASE;

#[tokio::test(start_paused = true)]
async fn a_run_acts_once_and_records_its_key() {
    let api = shared(Api::default());
    assert_eq!(run(&api, &RESTART).await, 0);
    assert_eq!(run(&api, &RESTART).await, 0);
    let api = api.lock().unwrap();
    assert_eq!(api.patches, 1);
    assert_eq!(api.done(), [KEY]);
    assert_eq!(api.lease_annotation("current-key"), None);
    assert_eq!(api.lease.as_ref().unwrap()["spec"], json!({}));
    // The claim was there while the run acted.
    assert_eq!(
        api.replaced[0]["metadata"]["annotations"][annotation("current-state")],
        "running"
    );
    assert_eq!(api.replaced[0]["spec"]["leaseDurationSeconds"], 300);
}

#[tokio::test(start_paused = true)]
async fn a_finished_key_is_skipped_without_a_write() {
    let mut api = Api::default();
    api.set_done(&["job:later", KEY]);
    let (code, api) = restart(api).await;
    assert_eq!((code, api.patches, api.replaced.len()), (0, 0, 0));
}

#[tokio::test(start_paused = true)]
async fn a_duplicate_waits_for_the_run_that_holds_the_claim() {
    let mut api = Api::with_claim(KEY, "running", 1);
    api.finish_before_read = Some(3);
    let (code, api) = restart(api).await;
    assert_eq!((code, api.patches), (0, 0));

    // It does not finish: exit 0 would report a success nobody has seen.
    let start = tokio::time::Instant::now();
    let (code, api) = restart(Api::with_claim(KEY, "running", 1)).await;
    assert_eq!((code, api.patches), (EXIT_BUSY, 0));
    assert_eq!(start.elapsed().as_secs(), 30);
}

#[tokio::test(start_paused = true)]
async fn another_key_waits_and_then_acts() {
    let mut api = Api::with_claim("job:before", "running", 1);
    api.finish_before_read = Some(3);
    let (code, api) = restart(api).await;
    assert_eq!((code, api.patches), (0, 1));
    assert_eq!(api.done(), [KEY, "job:before"]);

    let (code, api) = restart(Api::with_claim("job:before", "running", 1)).await;
    assert_eq!((code, api.patches), (EXIT_BUSY, 0));
}

#[tokio::test(start_paused = true)]
async fn a_claim_left_behind_is_verified_at_the_target() {
    for (state, age) in [("running", 301), ("ambiguous", 1)] {
        // The run reached the target: record it, do not repeat it.
        let mut api = Api::with_claim(KEY, state, age);
        api.set_applied(KEY);
        let (code, api) = restart(api).await;
        assert_eq!((code, api.patches), (0, 0), "{state}");
        assert_eq!(api.done(), [KEY], "{state}");
        assert_eq!(api.lease_annotation("current-key"), None, "{state}");

        // It did not: take over.
        let (code, api) = restart(Api::with_claim(KEY, state, age)).await;
        assert_eq!((code, api.patches), (0, 1), "{state}");
        assert_eq!(api.done(), [KEY], "{state}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_takeover_records_the_old_key_with_the_new_claim() {
    let mut api = Api::with_claim("job:before", "ambiguous", 1);
    api.set_applied("job:before");
    let api = shared(api);
    assert_eq!(run(&api, &RESTART).await, 0);
    {
        let api = api.lock().unwrap();
        let first = &api.replaced[0]["metadata"]["annotations"];
        assert_eq!(first[annotation("done-keys")], r#"["job:before"]"#);
        assert_eq!(first[annotation("current-key")], KEY);
    }
    // A late retry of the old run.
    let late = Setup {
        key: "job:before",
        ..RESTART
    };
    assert_eq!(run(&api, &late).await, 0);
    assert_eq!(api.lock().unwrap().patches, 1);
}

#[tokio::test(start_paused = true)]
async fn a_conflict_is_retried() {
    let api = Api {
        conflicts: 1,
        ..Api::default()
    };
    let (code, api) = restart(api).await;
    assert_eq!((code, api.patches), (0, 1));

    let api = Api {
        conflicts: u32::MAX,
        ..Api::default()
    };
    let (code, api) = restart(api).await;
    assert_eq!((code, api.patches), (EXIT_BUSY, 0));
}

#[tokio::test(start_paused = true)]
async fn the_history_drops_the_oldest_keys() {
    let mut api = Api::default();
    api.set_done(&["c", "b", "a"]);
    let setup = Setup {
        history_size: 3,
        ..RESTART
    };
    let (_, api) = run_once(api, &setup).await;
    assert_eq!(api.done(), [KEY, "c", "b"]);
}

#[tokio::test(start_paused = true)]
async fn without_the_lease_nothing_happens() {
    for (status, expected) in [(404, EXIT_LEASE), (403, EXIT_LEASE), (500, EXIT_API)] {
        let api = Api {
            lease_status: Some(status),
            ..Api::default()
        };
        let (code, api) = restart(api).await;
        assert_eq!((code, api.patches), (expected, 0), "{status}");
    }
    // A list of keys that somebody has damaged.
    let mut api = Api::default();
    api.lease.as_mut().unwrap()["metadata"]["annotations"] =
        json!({ annotation("done-keys"): "job:now" });
    let (code, api) = restart(api).await;
    assert_eq!((code, api.patches), (EXIT_API, 0));
}
