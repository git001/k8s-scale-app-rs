# Deploy with Helm

The chart is published as an OCI artifact. Without further settings it creates a CronJob that runs
one action:

```bash
helm install scale-my-app oci://ghcr.io/git001/charts/k8s-scale-app-rs \
  --namespace my-app-dev \
  -f my-values.yaml
```

A minimal `my-values.yaml`, which scales `my-app` to 0 every weekday at 19:00:

```yaml
schedule: "0 19 * * 1-5"
mode: scale
target:
  name: my-app
  replicas: 0
serviceAccount:
  create: true
```

The schedule is in UTC unless you set `timeZone`.

## Important values

[chart/values.yaml](../../chart/values.yaml) contains all values with comments.

| Value | Description |
|-----------------------------|---------------------------------------------------|
| `schedule` | Cron schedule of the CronJob. `@every` and steps without a range, such as `5/15`, are rejected |
| `timeZone` | Time zone of the schedule, default `UTC` |
| `suspend` | `true` pauses the CronJob |
| `mode` | `scale` (default) or `restart` |
| `target.name` | Name of the workload. Required. Older name: `target.deployment` |
| `target.kind` | `deployment` (default) or `statefulset` |
| `target.replicas` | Replica count, only used with `mode: scale` |
| `target.dryRun` | Server-side dry run |
| `rolloutCheck` | `true` (default): no restart while a rollout of the target is in progress |
| `dedupe.*` | Settings of the [run coordination](08-run-coordination.md#run-coordination) |
| `serviceAccount.name` | ServiceAccount of the pod, default `deploy` |
| `serviceAccount.create` | Create the ServiceAccount. Default `false`: it has to exist already |
| `rbac.create` | Create the Role and RoleBinding, see [RBAC](07-rbac.md#rbac) |
| `extraCA.enabled` | Mount an additional CA chain, see [Extra CA chain](06-extra-ca.md#extra-ca-chain) |
| `image.tag` | Image tag. Empty: the version of the chart |
| `resources` | Requests and limits of the pod, see [Resources](01-overview.md#resources) |
| `vigil.enabled` | Run jobs in one pod with vigil instead of the CronJob, see [Trigger over HTTPS with vigil](04-vigil.md#trigger-over-https-with-vigil) |

## Wrong values are rejected

[chart/values.schema.json](../../chart/values.schema.json) rejects unknown keys and wrong values, for
example:

```
at '/target': additional properties 'nmae' not allowed
```

`helm --skip-schema-validation` turns this off.

## One values file per stage

`chart/values.yaml` is always loaded first, and each `-f` file overrides single keys. The repository
has an example for each stage:
[values-dev.yaml](../../chart/values-dev.yaml),
[values-preprod.yaml](../../chart/values-preprod.yaml) and
[values-prod.yaml](../../chart/values-prod.yaml). From a clone:

```bash
helm install scale-dev chart --namespace my-app-dev -f chart/values-dev.yaml
```
