# Command line

```
k8s-scale-app-rs scale   --namespace <NS> --name <NAME> --replicas <N> \
                         --lease <LEASE> --job <JOB> --trigger <TRIGGER>
k8s-scale-app-rs restart --namespace <NS> --name <NAME> \
                         --lease <LEASE> --job <JOB> --trigger <TRIGGER>
```

`scale` patches the `scale` subresource. `restart` sets the annotation
`kubectl.kubernetes.io/restartedAt` in the pod template, and Kubernetes then replaces the pods
according to the update strategy of the workload. The tool does not wait for the rollout.

## Options

Every option can be set as a flag or as an environment variable. The flag wins.

| Flag | Variable | Description |
|---------------------|------------------------------|-----------------------------------------|
| `--name` | `K8S_SCALE_NAME` | Name of the workload. Required. |
| `--deployment` | `K8S_SCALE_DEPLOYMENT` | Same as `--name`, for existing configurations. Use one of the two. |
| `--kind` | `K8S_SCALE_KIND` | `deployment` (default) or `statefulset`. |
| `--namespace` | `K8S_SCALE_NAMESPACE` | Namespace of the workload. Required; the chart and the Kustomize base set it. |
| `--replicas` | `K8S_SCALE_REPLICAS` | Replica count, 0 or more. Required for `scale`; `restart` ignores the variable. |
| `--dry-run` | `K8S_SCALE_DRY_RUN` | Server-side dry run: the API server checks the request, but changes nothing. |
| `--extra-ca-bundle` | `K8S_SCALE_EXTRA_CA_BUNDLE` | PEM file with additional CAs, see [Extra CA chain](06-extra-ca.md#extra-ca-chain). |

These settings make each run act once, see
[Run coordination](08-run-coordination.md#run-coordination). The chart and the Kustomize base set them.

| Flag | Variable | Description |
|---------------------|------------------------------|-----------------------------------------|
| `--lease` | `K8S_SCALE_LEASE` | Name of the Lease of the job. Required; it has to exist. |
| `--job` | `K8S_SCALE_JOB` | Name of the job. Required. |
| `--trigger` | `K8S_SCALE_TRIGGER` | `schedule` or `api`. Required without `--run-key`. |
| `--schedule` | `K8S_SCALE_SCHEDULE` | Cron pattern, required with `--trigger schedule`. |
| `--schedule-tz` | `K8S_SCALE_SCHEDULE_TZ` | Time zone of the schedule, default `UTC`. |
| `--run-key` | `K8S_SCALE_RUN_KEY` | Your own name for the run, instead of the one from the trigger. |
| `--force` | `K8S_SCALE_FORCE` | Act even if the run already happened or another one is active. |
| `--pod-name` | `POD_NAME` | Part of the holder name in the Lease. |

Rarely needed:

- `--allow-overlapping-rollout`, `K8S_SCALE_ALLOW_OVERLAPPING_ROLLOUT`: `restart` acts even while a
  rollout is in progress.
- `--dedupe-annotation-prefix`, `K8S_SCALE_DEDUPE_ANNOTATION_PREFIX`: prefix of the annotations,
  default `k8s-scale-app-rs.git001.github.io`.
- `--dedupe-claim-ttl-seconds`, `K8S_SCALE_DEDUPE_CLAIM_TTL_SECONDS`: when the claim of a killed run
  can be taken over, default 300, at least 120.
- `--dedupe-history-size`, `K8S_SCALE_DEDUPE_HISTORY_SIZE`: number of finished runs that the Lease
  remembers, default 32.
- `--dedupe-http-window-seconds`, `K8S_SCALE_DEDUPE_HTTP_WINDOW_SECONDS`: time window for `--trigger
  api`, default 30, at least 5.

`RUST_LOG` sets the log level, for example `info` (default) or `debug`. All messages are lines with a
timestamp on stderr; errors appear at any log level.

## Unknown settings

Unknown flags and unknown `K8S_SCALE_*` variables stop the tool with exit code 2, so a typo cannot
go unnoticed: `K8S_SCALE_DRY_RUNN=true` would otherwise turn a dry run into a real change. The
variables that Kubernetes sets for a Service, such as `K8S_SCALE_APP_RS_SERVICE_HOST`, are allowed.

## Exit codes

| Code | Meaning |
|-----|------------------------------------------|
| 0 | The API server accepted the request, or this run already happened. |
| 1 | No usable kubeconfig or CA file. Nothing was sent. |
| 2 | Wrong usage: a missing, invalid or unknown setting. |
| 70 | The action failed, for example no permission, no such workload, or no answer. |
| 75 | Busy: another run of the job is active, or a rollout is in progress. |
| 77 | The Lease does not exist, or the access to it is not permitted. |

## Run it by hand

Outside a cluster the tool uses the current kubeconfig context:

```bash
export KUBECONFIG=~/.kube/config
kubectl create -f - <<'EOF'
apiVersion: coordination.k8s.io/v1
kind: Lease
metadata:
  name: by-hand
  namespace: my-app-dev
EOF
k8s-scale-app-rs scale --namespace my-app-dev --name my-app --replicas 3 \
  --lease by-hand --job by-hand --trigger api --dry-run
```

Creating the Lease is needed only once.
