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
