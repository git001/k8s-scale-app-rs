# RBAC

The ServiceAccount of the pod gets one Role in its own namespace, and no rights outside it. For a
Deployment:

```yaml
rules:
  # restart: patches the annotation in the pod template
  - apiGroups: ["apps"]
    resources: ["deployments"]
    verbs: ["get", "patch"]
  # scale: patches the scale subresource
  - apiGroups: ["apps"]
    resources: ["deployments/scale"]
    verbs: ["get", "patch", "update"]
  # run coordination: reads and writes the Lease of each job
  - apiGroups: ["coordination.k8s.io"]
    resources: ["leases"]
    resourceNames: ["scale-my-app-k8s-scale-app-rs-runlock"]
    verbs: ["get", "update"]
```

For a StatefulSet, the rules name `statefulsets` and `statefulsets/scale`. The chart creates rules
only for the kinds in use. With Kustomize, the component `rbac` covers Deployments and
`rbac-statefulset` covers StatefulSets.

The Role covers all workloads of these kinds in the namespace, not only the target, but only the
Leases of this release. With
`rbac.create: false` the chart creates no Role, and you can bind a narrower one to the
ServiceAccount, for example with `resourceNames`.
