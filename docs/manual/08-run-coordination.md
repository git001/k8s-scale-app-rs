# Run coordination

Each run acts once, also if it is started twice: by a retry, by a repeated HTTPS request, or by
several vigil pods with the same schedule. This is always on.

## How it works

Each run has a key, `<job>:<occurrence>`. The occurrence depends on what starts the run:

| Started by | Occurrence |
|--------------------------------|------------------------------------------------|
| a schedule | the time of the schedule; a Job that is created by hand before the next time has the same one |
| a trigger over HTTPS | a time window of 30 seconds |
| `--run-key` | the given value |

![Where the occurrence in the run key comes from](../images/run-key.svg)

Before it acts, the tool claims the
[Lease](https://kubernetes.io/docs/concepts/architecture/leases/) of the job. Afterwards it records the
key there. A run whose key is recorded ends with exit code 0 and changes nothing.

```bash
kubectl get lease -n my-app-dev scale-my-app-k8s-scale-app-rs-runlock -o yaml
```

The annotation `k8s-scale-app-rs.git001.github.io/done-keys` lists the finished runs, the newest
first. The log of a run has its key and the decision, for example `decision=claimed` or
`decision=skipped-done`.

## When something goes wrong

| Case | What happens |
|--------------------------------|------------------------------------------------|
| The API server refuses the action | Exit code 70. A retry acts. |
| No answer, or an error 5xx | Exit code 70. The next run looks at the workload: if the restart arrived there, it is recorded and not repeated. |
| The pod is killed during a run | Until `dedupe.claimTtlSeconds` (5 minutes) have passed, other runs of the job end with exit code 75. The next one then looks at the workload. |
| Another run of the job is active | The tool waits up to 30 seconds, then exit code 75. |
| The Lease is missing | Exit code 77, nothing changes. `helm upgrade` creates it again. |

## Rollouts

A `restart` ends with exit code 75 while a rollout of the workload is in progress. Once the rollout has
ended or failed, a restart is possible, even if pods are not ready. Kubernetes does not report a failed
rollout for a StatefulSet: if its new pod does not become ready, every restart ends with exit code 75
until the pod is repaired. `rolloutCheck: false` turns the check off.

In vigil mode, a run with exit code 75 is not repeated: an HTTPS caller gets `error` and can try
again, a scheduled run waits for its next time.

## Run a job again

A Job that is created by hand belongs to the last time of the schedule, so it does nothing if that
run was successful. To act anyway, set `K8S_SCALE_FORCE`:

```bash
kubectl create job again --from=cronjob/scale-my-app-k8s-scale-app-rs \
  --dry-run=client -o yaml \
  | kubectl set env --local -f - K8S_SCALE_FORCE=true -o yaml \
  | kubectl create -f -
```

## Limits

- Different jobs do not know each other. If two of them restart the same workload at the same
  moment, it can restart twice.
- Two HTTPS requests a few seconds apart can fall into two windows, and then both act.
