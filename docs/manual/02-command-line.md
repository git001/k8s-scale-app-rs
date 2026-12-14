# Command line

```
k8s-scale-app-rs scale   --name <NAME> [--kind <KIND>] --replicas <N> [--dry-run]
k8s-scale-app-rs restart --name <NAME> [--kind <KIND>]                [--dry-run]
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

`RUST_LOG` sets the log level, for example `info` (default) or `debug`.

## Unknown settings

Unknown flags and unknown `K8S_SCALE_*` variables stop the tool with exit code 2, so a typo cannot
go unnoticed: `K8S_SCALE_DRY_RUNN=true` would otherwise turn a dry run into a real change. The
variables that Kubernetes sets for a Service, such as `K8S_SCALE_APP_RS_SERVICE_HOST`, are allowed.

## Exit codes

| Code | Meaning |
|-----|------------------------------------------|
| 0 | The API server accepted the request. |
| 1 | The run failed, for example no access to the cluster, no permission, or no such workload. |
| 2 | Wrong usage: a missing, invalid or unknown setting. |

## Run it by hand

Outside a cluster the tool uses the current kubeconfig context:

```bash
KUBECONFIG=~/.kube/config k8s-scale-app-rs scale \
  --namespace my-app-dev --name my-app --replicas 3 --dry-run
```
