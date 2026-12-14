# Deploy with Kustomize

Kustomize creates a CronJob, like the chart without vigil. The two ways do not depend on each other.

```bash
kubectl kustomize kustomize/overlays/dev   # show the manifests
kubectl apply -k kustomize/overlays/dev    # apply them
```

## Layout

```
kustomize/
├── base/                      CronJob, runs "scale", and its Lease
├── components/
│   ├── serviceaccount/        creates the ServiceAccount "deploy"
│   ├── rbac/                  Role and RoleBinding for Deployments
│   ├── rbac-statefulset/      the same for StatefulSets
│   └── extra-ca/              mounts an additional CA chain
└── overlays/
    ├── dev/
    ├── preprod/
    └── prod/
```

The base contains the CronJob and the Lease for the
[run coordination](08-run-coordination.md#run-coordination). An overlay adds the components that it needs, and patches the
schedule and the environment. The base sets the image to the release that the manifests belong to; an
overlay can set another tag with `images`.

| Overlay | Components |
|---------|------------|
| dev | `serviceaccount`, `rbac` |
| preprod | `rbac` |
| prod | `rbac` |

Without the component `serviceaccount`, the ServiceAccount `deploy` has to exist already.

The overlays are examples. Before the first use, set the namespace, the schedule and the target:
`my-app` and the replica counts are placeholders.

An own overlay needs the `replacements` of the examples. They copy the schedule and the time zone
of the CronJob into the environment of the tool; without them, every run ends with exit code 2. A
`namePrefix` or `nameSuffix` does not change the name of the Lease in the environment and in the
Role, so do not use them.

## Restart instead of scale

Patch `args` in the overlay. The base also sets `K8S_SCALE_REPLICAS`, which `restart` ignores.

```yaml
# overlays/<stage>/cronjob-patch.yaml
containers:
  - name: scaler
    args: ["restart"]
```

## Act on a StatefulSet

Include the component `rbac-statefulset` and set the kind:

```yaml
# overlays/<stage>/cronjob-patch.yaml
containers:
  - name: scaler
    env:
      - name: K8S_SCALE_KIND
        value: statefulset
      - name: K8S_SCALE_DEPLOYMENT   # the name of the StatefulSet
        value: db
```
