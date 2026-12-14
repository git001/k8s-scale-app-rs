//! A stub of the API server with one Lease and one Deployment.

use http::Method;
use jiff::{SignedDuration, Timestamp};
use serde_json::{Value, json};

use super::PREFIX;

/// What the API does with the PATCH of the workload.
#[derive(Clone, Copy)]
pub enum Patch {
    Apply,
    /// Answers with this status and changes nothing.
    Refuse(u16),
    /// No answer. `true`: the change is applied nevertheless.
    Silent(bool),
}

/// A Lease and a Deployment behind a stub of the API server.
pub struct Api {
    pub lease: Option<Value>,
    pub workload: Value,
    pub patch: Patch,
    pub lease_status: Option<u16>,
    /// The next replaces that end in a conflict.
    pub conflicts: u32,
    /// Fail every replace after this many successful ones.
    pub replaces_left: u32,
    /// The holder finishes its run before this read of the Lease.
    pub finish_before_read: Option<u32>,
    /// The controller sees the workload's generation after this many reads.
    pub observed_after: u32,
    pub reads: u32,
    pub replaced: Vec<Value>,
    pub patches: u32,
}

impl Default for Api {
    fn default() -> Self {
        Api {
            lease: Some(
                json!({ "metadata": { "name": "lock", "resourceVersion": "1" }, "spec": {} }),
            ),
            workload: json!({
                "metadata": { "name": "web", "generation": 1 },
                "spec": { "replicas": 1, "template": { "metadata": {} } },
                "status": { "observedGeneration": 1, "replicas": 1, "updatedReplicas": 1,
                            "readyReplicas": 1, "availableReplicas": 1 }
            }),
            patch: Patch::Apply,
            lease_status: None,
            conflicts: 0,
            replaces_left: u32::MAX,
            finish_before_read: None,
            observed_after: 0,
            reads: 0,
            replaced: Vec::new(),
            patches: 0,
        }
    }
}

pub fn annotation(name: &str) -> String {
    format!("{PREFIX}/{name}")
}

pub fn failed(code: u16) -> (u16, Value) {
    let body = json!({ "kind": "Status", "status": "Failure", "message": "stub", "reason": "Stub", "code": code });
    (code, body)
}

impl Api {
    /// Another run holds the claim since `age` seconds.
    pub fn with_claim(key: &str, state: &str, age: i64) -> Self {
        let since = Timestamp::now() - SignedDuration::from_secs(age);
        let mut api = Api::default();
        let lease = api.lease.as_mut().unwrap();
        lease["metadata"]["annotations"] =
            json!({ annotation("current-key"): key, annotation("current-state"): state });
        lease["spec"] = json!({ "holderIdentity": "other", "leaseDurationSeconds": 300,
                                "acquireTime": since.to_string(), "renewTime": since.to_string() });
        api
    }

    pub fn lease_annotation(&self, name: &str) -> Option<String> {
        self.lease.as_ref()?["metadata"]["annotations"][annotation(name)]
            .as_str()
            .map(str::to_owned)
    }

    pub fn done(&self) -> Vec<String> {
        self.lease_annotation("done-keys")
            .map(|value| serde_json::from_str(&value).unwrap())
            .unwrap_or_default()
    }

    pub fn set_done(&mut self, keys: &[&str]) {
        self.lease.as_mut().unwrap()["metadata"]["annotations"][annotation("done-keys")] =
            json!(serde_json::to_string(keys).unwrap());
    }

    pub fn set_applied(&mut self, key: &str) {
        self.workload["spec"]["template"]["metadata"]["annotations"] =
            json!({ annotation("run-key"): key });
    }

    pub fn handle(&mut self, method: &Method, uri: &str, body: &[u8]) -> Option<(u16, Value)> {
        if uri.contains("/leases/") {
            return Some(self.handle_lease(method, uri, body));
        }
        if method == Method::GET {
            let mut workload = self.workload.clone();
            if self.observed_after > 0 {
                self.observed_after -= 1;
                workload["status"]["observedGeneration"] = json!(0);
            }
            return Some((200, workload));
        }
        assert_eq!(method, Method::PATCH);
        self.patches += 1;
        let apply = match self.patch {
            Patch::Refuse(code) => return Some(failed(code)),
            Patch::Apply => true,
            Patch::Silent(apply) => apply,
        };
        let patch: Value = serde_json::from_slice(body).unwrap();
        let key = &patch["spec"]["template"]["metadata"]["annotations"][annotation("run-key")];
        if let Some(key) = key.as_str()
            && apply
        {
            self.set_applied(key);
        }
        matches!(self.patch, Patch::Apply).then(|| (200, self.workload.clone()))
    }

    pub fn handle_lease(&mut self, method: &Method, uri: &str, body: &[u8]) -> (u16, Value) {
        if let Some(code) = self.lease_status {
            return failed(code);
        }
        if method == Method::GET {
            self.reads += 1;
            if self.finish_before_read == Some(self.reads) {
                let key = self.lease_annotation("current-key").unwrap();
                let lease = self.lease.as_mut().unwrap();
                lease["metadata"]["annotations"] = json!({});
                lease["spec"] = json!({});
                self.set_done(&[&key]);
            }
            return (200, self.lease.clone().unwrap());
        }
        assert_eq!(method, Method::PUT);
        let mut new: Value = serde_json::from_slice(body).unwrap();
        let version = self.lease.as_ref().unwrap()["metadata"]["resourceVersion"].clone();
        assert!(
            new["metadata"]["resourceVersion"].is_string(),
            "no optimistic lock"
        );
        if uri.contains("dryRun=All") {
            return (200, new);
        }
        if self.conflicts > 0 || new["metadata"]["resourceVersion"] != version {
            self.conflicts = self.conflicts.saturating_sub(1);
            return failed(409);
        }
        if self.replaces_left == 0 {
            return failed(500);
        }
        self.replaces_left -= 1;
        let next = version.as_str().unwrap().parse::<u64>().unwrap() + 1;
        new["metadata"]["resourceVersion"] = json!(next.to_string());
        self.lease = Some(new.clone());
        self.replaced.push(new.clone());
        (200, new)
    }
}
