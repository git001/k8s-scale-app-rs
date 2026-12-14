# Overview

k8s-scale-app-rs is a small command-line tool that does one of two things to a Kubernetes
Deployment or StatefulSet:

- **scale** sets a fixed replica count,
- **restart** triggers a rolling restart, the same way `kubectl rollout restart` does.

One run performs one action on one workload and then exits. The tool uses the Kubernetes API
directly, so the image contains neither `kubectl` nor a shell script.

![What starts the tool and what it acts on](../images/overview.svg)

## Ways to run it

| What you need | Use | Chapter |
|-------------------------|-------------------|-----------------------|
| An action at fixed times | CronJob, with Helm or Kustomize | [Deploy with Helm](03-helm.md#deploy-with-helm), [Deploy with Kustomize](05-kustomize.md#deploy-with-kustomize) |
| An action on request, over HTTPS | vigil mode, with Helm | [Trigger over HTTPS with vigil](04-vigil.md#trigger-over-https-with-vigil) |
| Several actions in one release | vigil mode, with Helm | [Trigger over HTTPS with vigil](04-vigil.md#trigger-over-https-with-vigil) |
| A single action by hand | the binary with a kubeconfig | [Command line](02-command-line.md#command-line) |

In the cluster, the tool always acts on a workload **in its own namespace**: the chart and the
Kustomize base take the namespace from the pod.

## What the cluster needs

| Component | Version |
|-----------|---------|
| Kubernetes | 1.30 or newer |
| Helm | 4 |
| Kustomize | 5 or newer, `kubectl kustomize` works |

## Images

| Image | Contents |
|-----------------------------------|---------------------------------------|
| `ghcr.io/git001/k8s-scale-app-rs:<tag>` | the binary, the CA trust store and the time zones on UBI 10 micro, about 40 MB |
| `ghcr.io/git001/k8s-scale-app-rs:<tag>-debug` | the same on UBI 10 minimal, with `bash`, `curl` and `dig`, about 120 MB |

Both run as UID 1001. The images are signed; the [README](../../README.md#verifying-a-published-image)
shows how to verify them.

## Resources

Plan this in addition in the quota of the namespace. The values are the defaults of the chart; the
Kustomize base has the same ones for the CronJob.

| | Pods | CPU request | Memory request | CPU limit | Memory limit |
|------------------------|------|-------------|----------------|-----------|--------------|
| CronJob, while it runs | 1 | 10m | 16Mi | 100m | 64Mi |
| vigil, one replica | 1 | 10m | 32Mi | 200m | 128Mi |
| the same during an update | 2 | 20m | 64Mi | 400m | 256Mi |
| vigil, three replicas | 3 | 30m | 96Mi | 600m | 384Mi |
| the same during an update | 4 | 40m | 128Mi | 800m | 512Mi |

An update of vigil starts a new pod before it stops an old one. With up to three replicas, **the update
hangs if the quota has no room for the additional pod**, so plan the values of the update.

A vigil pod has two containers, but they do not add up: the init container `copy-vigild` ends before
`vigil` starts, and Kubernetes counts the larger one.

- **Use in practice:** a vigil pod needs about 16 MiB, and about 10 MiB more for each job that runs at
  the same time. The memory limit is enough for about 10 jobs at once. The pod of a CronJob needs up
  to 20 MiB for a few seconds.
- **The workload counts as well:** `scale` needs room for the new replicas, and `restart` for the
  additional pods of the rolling update. If the quota does not allow them, the run still ends with exit
  code 0, because the API server has accepted the change, but the pods do not start.
- **Objects:** one Lease per job, if the quota limits `count/leases.coordination.k8s.io`.

`resources` sets the values of the CronJob, `vigil.resources` those of the vigil pod.
