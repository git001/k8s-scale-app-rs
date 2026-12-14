# Trigger over HTTPS with vigil

With `vigil.enabled: true` the chart creates no CronJob, but a Deployment and a Service.
In its pod runs `vigild` from [vigil](https://github.com/git001/vigil-rs), which starts the tool when
a job is triggered over HTTPS, and optionally on a schedule. The caller needs no access to the
Kubernetes API. This mode is available with Helm only.

> **WARNING: The target must not be the vigil Deployment itself. Scaling it to 0 would stop vigil,
> and nothing could scale it up again. The chart rejects such a job.**

## Example

```yaml
target:
  name: my-app
serviceAccount:
  create: true
vigil:
  enabled: true
  jobs:
    scale-up:   { mode: scale, replicas: 3 }
    scale-down: { mode: scale, replicas: 0, schedule: "0 19 * * 1-5", scheduleTz: Europe/Vienna }
    restart-db: { mode: restart, kind: statefulset, name: db }
  identities:
    ci:  { access: write, basic: { existingSecret: scale-trigger } }
    ops: { access: write, tls: true }
  tls:
    existingSecret: scale-server-tls    # kubernetes.io/tls, e.g. from cert-manager
    clientCA:
      existingSecret: scale-client-ca   # key ca.crt, only for tls identities
```

The chart does not create the Secrets. The server certificate usually comes from cert-manager; the
other two:

```bash
kubectl create secret generic scale-trigger \
  --from-literal=password-hash="$(openssl passwd -6)"
kubectl create secret generic scale-client-ca --from-file=ca.crt=client-ca.pem
```

## Jobs

A job is one action with fixed values. The trigger takes no parameters, so define one job per
replica count.

| Key | Description |
|--------------|------------------------------------------------------------|
| `mode` | `scale` or `restart`. Required. |
| `replicas` | Required with `scale`, an error with `restart`. |
| `name` | Name of the workload, default `target.name`. |
| `kind` | Kind of the workload, default `target.kind`. |
| `dryRun` | Server-side dry run, default `false`. |
| `runTimeout` | Time limit of a run, default `vigil.runTimeout` (2 minutes). |
| `schedule` | Cron pattern; the job also runs at these times. |
| `scheduleTz` | Time zone of the schedule, default UTC. An error without `schedule`. |
| `rolloutCheck` | Only `restart`: `false` restarts even while a rollout is in progress. Default `rolloutCheck`. |

The name of a job may contain lower-case letters, digits and `-`.

A job with a schedule appears twice in the API: `scale-down` is for the trigger over HTTPS, and
`scale-down-scheduled` runs at the times of the schedule.

## Several replicas

`vigil.replicas` sets the number of pods, default 1. A scheduled job still runs once, because all
pods use the same Lease, see [Run coordination](08-run-coordination.md#run-coordination). With one
pod, runs that are missed while it restarts are not caught up.

## Identities

An identity may call the API with a password (`basic`) or with a client certificate (`tls: true`).
To trigger a job it needs `access: write`.

`write` covers **every** job of the release, including stopping jobs. vigil has no permissions per
job; use a second release to separate callers.

## Trigger a job

With a password:

```bash
curl --cacert ca.pem -u ci:"$PASSWORD" -H 'Content-Type: application/json' \
  -d '{"action":"start","services":["scale-up"]}' https://my-host:8443/v1/services
```

With a client certificate:

```bash
curl --cacert ca.pem --cert client.pem --key client-key.pem \
  -H 'Content-Type: application/json' \
  -d '{"action":"start","services":["scale-up"]}' https://my-host:8443/v1/services
```

The response arrives when the run has ended. Triggers of one job within 30 seconds count as one run
(`dedupe.httpWindowSeconds`), so a repeated request does no harm. To run a job again, wait for the
next window.

> **WARNING: A failed job also answers HTTP 200. Check `result.status` in the response for `done` or
> `error`. `curl --fail` is not enough.**

## Exposing the API

| Setting | Creates | Password | Client certificate |
|------------------------------|--------------------------|-------------|-----------------------|
| Service only (default) | `ClusterIP` Service; `vigil.service.type` changes it | yes | yes |
| `vigil.openshift.enabled` | OpenShift Route; also leaves the UID to the namespace | yes | only with `termination: passthrough` (default) |
| `vigil.gatewayApi.enabled`, `routeType: tls` | TLSRoute; TLS ends at vigild | yes | yes |
| `vigil.gatewayApi.enabled`, `routeType: http` | HTTPRoute and BackendTLSPolicy; TLS ends at the Gateway | yes | no |

## Gateway API

`vigil.gatewayApi` always needs `parentRefs`. The two route types have different requirements:

- `routeType: tls` needs a TLS listener with `mode: Passthrough`, and `hostnames`, because the
  Gateway routes by the TLS server name.
- `routeType: http` needs `backendTLS.hostname`, a name in the server certificate, and
  `backendTLS.caConfigMap`, a ConfigMap with the CA of that certificate under `ca.crt`. vigild
  only speaks HTTPS, so the Gateway has to connect to it with TLS.

Tested controllers:

| Gateway | `routeType: tls` | `routeType: http` |
|------------------------|----------------------|------------------------------|
| Envoy Gateway v1.10.0 | password, client certificate | password |
| Istio 1.31.4 | password, client certificate | password |
| HAProxy Unified Gateway v1.0.10 | password, client certificate | **does not work**: answers 502, because it does not apply BackendTLSPolicy |

The tests ran through a port-forward to the Service of the Gateway, without a cloud load balancer.
Envoy Gateway was tested with release 1.1.0, the other two with the state before the checks for
unknown settings.
