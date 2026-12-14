# Deploy with Kustomize

Kustomize creates a CronJob, like the chart without vigil. The two ways do not depend on each other.

```bash
kubectl kustomize kustomize/overlays/dev   # show the manifests
kubectl apply -k kustomize/overlays/dev    # apply them
```

## Layout

```
kustomize/
├── base/                      CronJob, runs "scale"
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

The base contains only the CronJob. An overlay adds the components that it needs, and patches the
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
