//! What the Lease holds: the claim and the keys of the finished runs.

use std::collections::BTreeMap;

use anyhow::anyhow;
use jiff::{SignedDuration, Timestamp};
use k8s_openapi::api::coordination::v1::{Lease, LeaseSpec};
use k8s_openapi::apimachinery::pkg::apis::meta::v1::MicroTime;

use super::RunLock;
use crate::failure::{EXIT_API, Failure};

const RUNNING: &str = "running";
const AMBIGUOUS: &str = "ambiguous";

/// The claim of another run.
pub struct Claim {
    pub key: String,
    pub ambiguous: bool,
    pub stale: bool,
}

impl RunLock {
    /// The annotation that holds the key at the target.
    pub fn key_annotation(&self) -> String {
        self.annotation("run-key")
    }

    fn annotation(&self, name: &str) -> String {
        format!("{}/{name}", self.settings.annotation_prefix)
    }

    pub(super) fn holds(&self, lease: &Lease) -> bool {
        lease.spec.as_ref().and_then(|s| s.holder_identity.as_ref()) == Some(&self.holder)
    }

    pub(super) fn done_keys(&self, lease: &Lease) -> Result<Vec<String>, Failure> {
        let annotation = self.annotation("done-keys");
        match annotation_of(lease, &annotation) {
            None => Ok(Vec::new()),
            Some(value) => serde_json::from_str(value).map_err(|error| {
                Failure::new(
                    EXIT_API,
                    anyhow!(error).context(format!(
                        "the annotation {annotation} of the Lease {} is not a list of keys",
                        self.settings.name
                    )),
                )
            }),
        }
    }

    /// The newest key comes first, the oldest ones are dropped.
    pub(super) fn add_done(&self, done: &mut Vec<String>, key: &str) {
        done.retain(|k| k != key);
        done.insert(0, key.to_owned());
        done.truncate(self.settings.history_size);
    }

    pub(super) fn set_done_keys(&self, lease: &mut Lease, done: &[String]) {
        if !done.is_empty() {
            annotations(lease).insert(
                self.annotation("done-keys"),
                serde_json::to_string(done).expect("strings are valid JSON"),
            );
        }
    }

    pub(super) fn current_claim(&self, lease: &Lease) -> Option<Claim> {
        let key = annotation_of(lease, &self.annotation("current-key"))?.to_owned();
        let state = annotation_of(lease, &self.annotation("current-state"));
        let end = lease.spec.as_ref().and_then(|spec| {
            let duration = SignedDuration::from_secs(spec.lease_duration_seconds?.into());
            spec.renew_time.as_ref()?.0.checked_add(duration).ok()
        });
        Some(Claim {
            key,
            ambiguous: state == Some(AMBIGUOUS),
            // A claim without a time would otherwise block the job for ever.
            stale: end.is_none_or(|end| end <= Timestamp::now()),
        })
    }

    pub(super) fn set_claim(&self, lease: &mut Lease, key: &str) {
        let annotations = annotations(lease);
        annotations.insert(self.annotation("current-key"), key.to_owned());
        annotations.insert(self.annotation("current-state"), RUNNING.to_owned());
        let now = MicroTime(Timestamp::now());
        lease.spec = Some(LeaseSpec {
            holder_identity: Some(self.holder.clone()),
            acquire_time: Some(now.clone()),
            renew_time: Some(now),
            lease_duration_seconds: Some(self.settings.claim_ttl_seconds),
            ..Default::default()
        });
    }

    pub(super) fn clear_claim(&self, lease: &mut Lease) {
        let annotations = annotations(lease);
        annotations.remove(&self.annotation("current-key"));
        annotations.remove(&self.annotation("current-state"));
        lease.spec = Some(LeaseSpec::default());
    }

    pub(super) fn mark_ambiguous(&self, lease: &mut Lease) {
        annotations(lease).insert(self.annotation("current-state"), AMBIGUOUS.to_owned());
    }
}

fn annotations(lease: &mut Lease) -> &mut BTreeMap<String, String> {
    lease.metadata.annotations.get_or_insert_default()
}

fn annotation_of<'a>(lease: &'a Lease, name: &str) -> Option<&'a str> {
    lease
        .metadata
        .annotations
        .as_ref()?
        .get(name)
        .map(String::as_str)
}
