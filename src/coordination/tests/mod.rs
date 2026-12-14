mod action;
mod claim;
mod stub;

use std::sync::{Arc, Mutex};

use http::{Request, Response};
use kube::Client;
use kube::client::Body;
use tower::service_fn;

use super::*;
use crate::lease::Settings;
use stub::Api;

const PREFIX: &str = "test.example";
const KEY: &str = "job:now";

struct Setup {
    action: Action,
    key: &'static str,
    force: bool,
    dry_run: bool,
    history_size: usize,
}

const RESTART: Setup = Setup {
    action: Action::Restart {
        check_rollout: true,
    },
    key: KEY,
    force: false,
    dry_run: false,
    history_size: 32,
};

/// Runs once against the stub. Returns the exit code.
async fn run(api: &Arc<Mutex<Api>>, setup: &Setup) -> u8 {
    let state = api.clone();
    let service = service_fn(move |request: Request<Body>| {
        let state = state.clone();
        async move {
            let (parts, body) = request.into_parts();
            let body = body.collect_bytes().await.unwrap();
            let answer = state
                .lock()
                .unwrap()
                .handle(&parts.method, &parts.uri.to_string(), &body);
            let Some((status, body)) = answer else {
                return std::future::pending().await;
            };
            Ok::<_, std::convert::Infallible>(
                Response::builder()
                    .status(status)
                    .body(Body::from(serde_json::to_vec(&body).unwrap()))
                    .unwrap(),
            )
        }
    });
    let client = Client::new(service, "demo");
    let lock = RunLock::new(
        client.clone(),
        "demo",
        "pod",
        Settings {
            name: "lock".into(),
            annotation_prefix: PREFIX.into(),
            claim_ttl_seconds: 300,
            history_size: setup.history_size,
            force: setup.force,
        },
    );
    let run = Run {
        lock,
        workload: Workload::new(client, "demo", Kind::Deployment, "web", setup.dry_run),
        action: setup.action,
        key: setup.key.into(),
        key_source: "run-key",
        job: "job",
        kind: Kind::Deployment,
        name: "web",
        namespace: "demo",
        dry_run: setup.dry_run,
        force: setup.force,
    };
    run.execute()
        .await
        .map_or_else(|failure| failure.code, |()| 0)
}

fn shared(api: Api) -> Arc<Mutex<Api>> {
    Arc::new(Mutex::new(api))
}

/// One restart against `api`: the exit code and the state afterwards.
async fn restart(api: Api) -> (u8, Api) {
    run_once(api, &RESTART).await
}

async fn run_once(api: Api, setup: &Setup) -> (u8, Api) {
    let api = shared(api);
    let code = run(&api, setup).await;
    let state = std::mem::take(&mut *api.lock().unwrap());
    (code, state)
}
