# Run coordination: one execution per run, with several vigil replicas

Status: implemented for release 1.2.0.

Scope: k8s-scale-app-rs, tool, chart and Kustomize. vigild stays unchanged: the chart gives each vigil
service a fixed environment (section 9).

## 1. Problem

The tool runs `scale` or `restart` once and exits. It runs from a CronJob (the default) or, with
`vigil.enabled`, from vigild, which starts fixed jobs on an HTTPS trigger or on a cron schedule.
Each vigil replica starts every scheduled job, so without coordination only one replica is possible.

Requirements:

1. **CronJob mode:** at most one execution per job and schedule occurrence, also when someone runs
   `kubectl create job --from=cronjob/<name>` in that interval.
2. **HTTP:** a trigger that arrives twice (client retry, double click) leads to one execution.
3. **Several vigil replicas:** a scheduled job runs once per occurrence, not once per pod.
4. **Failures:** a failed run must be retryable, and a retry must not cause a second rollout.

`scale` is idempotent, `restart` is not: two `restartedAt` patches are two rollouts. The mechanism
is the same for both, but `restart` is where mistakes are visible.

## 2. Where the coordination lives

In the tool, because:

1. The tool already talks to the Kubernetes API. The only new dependency is `croner`, the crate that
   vigild uses for its schedules, so both compute the same occurrences. A Lease in vigild
   would add a Kubernetes client, credentials and RBAC to a process that also runs as PID 1
   outside Kubernetes.
2. The tool knows the cluster semantics (target, rollout state, `restartedAt`).

A separate key-value store is not needed: the requirement is one compare-and-set on a few bytes,
which the API server provides with RBAC and audit.

## 3. The run key

The run key identifies one execution. **It always starts with the job.** The tool also writes the key
to the target (section 6), and several jobs can act on the same target: without the job in the key,
two of them at the same occurrence would look like one run.

```
<job>:<occurrence>
```

`<job>` comes from `K8S_SCALE_JOB`, which the chart sets: the vigil job name in vigil mode, the
release's full name in CronJob mode. A job always has the same target; the verification in section 6
relies on it.

`<occurrence>`, first match wins:

| # | Source | Occurrence |
|---|--------------------------------|--------------------------------|
| 1 | `K8S_SCALE_RUN_KEY` | the given value, for operators and tests |
| 2 | `K8S_SCALE_TRIGGER=schedule`, with `K8S_SCALE_SCHEDULE` and `K8S_SCALE_SCHEDULE_TZ` | `tick-<epoch>` of the occurrence, computed as below |
| 3 | `K8S_SCALE_TRIGGER=api` | `http-<floor(now / httpWindowSeconds)>` |

The chart sets `K8S_SCALE_TRIGGER`: always `schedule` in CronJob mode, and in vigil mode a fixed
value per vigil service (section 9).

![Where the occurrence in the run key comes from](../images/run-key.svg)

Rules:

- **Scheduled runs compute the occurrence from the schedule**, in CronJob mode and in vigil mode,
  not from a time window. The chart passes `schedule` and the time zone. The tool computes the
  last occurrence at or before `now + tolerance`, as UTC epoch seconds. The tolerance is 30
  seconds, or half the interval between the occurrences around now if that is shorter. It covers
  a scheduler that fires a few milliseconds before the occurrence: without it, "last occurrence
  before now" would be the previous one, which is usually done, and the run would be skipped.
  Whether vigild can fire early is not known; a CronJob always starts after the occurrence.
- A scheduled Job and a manual `create job --from` in the same interval get the same key, also with
  irregular schedules such as `0 6,7 * * 1-5`. A fixed window would skip three of four runs of
  `*/15` with a window of 3600 seconds, and it fits no irregular schedule at all.
- The chart must set `spec.timeZone` of the CronJob and `K8S_SCALE_SCHEDULE_TZ` from the same
  value (new value `timeZone`, default `UTC`). Otherwise the controller and the tool can compute
  different occurrences.
- Always use epoch seconds, never local wall-clock strings: with `30 2 * * *` in `Europe/Vienna`,
  local 02:30 occurs twice on the night the clocks go back.
- A Job that starts after the next occurrence has already passed (long scheduling delay) computes
  the newer occurrence. This is accepted and documented.
- Missing settings exit 2 before the first API call, and the message names them: no `K8S_SCALE_JOB`;
  neither `K8S_SCALE_RUN_KEY` nor `K8S_SCALE_TRIGGER`; `K8S_SCALE_TRIGGER=schedule` without
  `K8S_SCALE_SCHEDULE`. There is no default for the trigger: a wrong guess would give a wrong key.
  A missing `K8S_SCALE_SCHEDULE_TZ` means UTC. A schedule or a time zone that the tool cannot read
  exits 2 as well.
- `K8S_SCALE_FORCE=true` (`--force`) ignores finished keys and fresh claims, logs a warning and still
  records the key. An ambiguous or stale claim is verified as always, so that its key is not lost.
  The rollout check still applies.
- A dry run does not use up its key: it reads the Lease and sends the claim as a server-side dry run,
  which checks the permissions, and then the action as a dry run. It does not look at finished keys
  or claims and records nothing.
- A unique invocation id must never be the key; it belongs in the holder identity and the logs.

## 4. The Lease

One `coordination.k8s.io/v1` Lease per job, in the release namespace: `<fullname>-runlock` in CronJob
mode, `<fullname>-<job>-runlock` in vigil mode.

One Lease per job and not per release, so that a claim that stays behind (section 6) holds up only
its own job, and so that whoever takes over a claim knows its target.

| Field | Meaning |
|--------------------------|----------------------------------|
| `spec.holderIdentity` | `<POD_NAME>/<instance id>`; the tool creates a random instance id at start, so two jobs in the same pod and a retry in a new pod differ |
| `spec.acquireTime`, `spec.renewTime`, `spec.leaseDurationSeconds` | the claim and its age; stale after `renewTime + leaseDurationSeconds` |
| annotation `<prefix>/current-key` | key of the claim |
| annotation `<prefix>/current-state` | `running` or `ambiguous` (section 6) |
| annotation `<prefix>/done-keys` | JSON array of finished keys, newest first, capped at `historySize` (default 32) |

`<prefix>` defaults to `k8s-scale-app-rs.git001.github.io`. `done-keys` is a ring buffer and not a
single value, so that the late retry of an older run is still recognised. A capped length keeps the
object from growing without limit.

### Who creates the Lease

The chart renders each Lease as a normal release resource with metadata only and `spec: {}`. The
tool owns `spec` and the annotations, and the chart never renders them.

It is not a Helm hook: a `pre-install` hook does not run for a release that is upgraded to this
version, so the Lease would be missing and every run would exit 77; a `pre-upgrade` hook with
`before-hook-creation` would delete the Lease and its state at every upgrade; and
`helm uninstall` leaves hook resources behind.

`helm upgrade`, also with a new chart version, and `helm rollback` leave the fields written by the
tool unchanged, with server-side apply and with the three-way merge (checked with Helm 4.2.2 on
Kubernetes 1.35.8, with `--server-side=true` and `false`). `helm uninstall` removes the Leases. So
the tool needs no `create` permission.

## 5. Claim protocol

The optimistic lock is `metadata.resourceVersion`: read, change in memory, write back with
`replace()` (PUT). A stale write gets **409 Conflict**. A merge `patch()` has no precondition and
would remove the protection. If the Role needs `patch` on leases, the implementation is wrong.

A 409 means that someone changed the object, not that someone did the work. Re-read and decide
again.

![Decision before the action: act, skip, wait or take over](../images/claim.svg)

```
fn decide(key) -> Decision {
  loop {                                        // backoff: jittered; Busy after 30 seconds
    lease = get(lease)?                         // 404/403 -> exit 77 (fail closed)
    if done_keys(lease).contains(key)           { return Skip(AlreadyDone) }
    if let Some(c) = claim(lease) {
      if c.state == running && !c.stale         { backoff(); continue }  // any key
      if verify_applied(c.key) {                // ambiguous or stale: section 6
        add c.key to done-keys
        if c.key == key                         { replace(lease); return Skip(Recorded) }
      }
    }
    set current-key = key, current-state = running, holder = me, acquire/renew = now
    match replace(lease) {                      // writes done-keys and the claim together
      Ok                                        => return Claimed,
      Err(409)                                  => { backoff(); continue }
      Err(403 or 404)                           => exit 77
      Err(e)                                    => exit 70
    }
  }
}
```

With `--force`, the tool does not look for its own key in `done-keys`, and does not wait for a claim that
is not stale.

The same backoff covers the wait for a claim and the retry after a 409. Its delays grow from 100
milliseconds to 2 seconds.

After the action, a second `replace` records the outcome (section 6). It is tried again for up to 15
seconds.

**A run never skips because of a claim, only because of a finished key.** If another run holds a
fresh claim, with the same key or another one, the tool waits with backoff, at most 30 seconds in
total. The action is a single PATCH that takes about a second, so normally the other run finishes in
that time, and a duplicate then finds its key in `done-keys` and exits 0. If the claim is still there
after 30 seconds, the tool exits 75: the other run may have died, and exit 0 would report a success
that nobody has seen.

This serialises the API calls of one job, not the rollouts; section 7 covers rollouts.

## 6. Action outcome and failures

If every failed action left its claim in place, no retry could run until the claim is stale. The
outcome therefore decides what happens to the claim:

| Outcome | Examples | Lease | Exit |
|----------------|----------------------|--------------------|-----|
| Success | PATCH answered 2xx | move key to `done-keys`, clear the claim | 0 |
| Definite failure, not applied | 4xx from the API server; connection refused before the request was sent | clear the claim, key not done | 70 |
| Ambiguous, maybe applied | client timeout after sending; 5xx; connection reset after sending | keep the claim, set `current-state: ambiguous` | 70 |
| Pod killed between claim and outcome | OOM, eviction, SIGKILL | claim stays `running` until stale | none |

![What happens to the claim after each outcome](../images/outcome.svg)

A cleared claim lets the next attempt (the `backoffLimit` retry, the next HTTP trigger) run
immediately. The next run of the job, with the same key or another one, verifies an ambiguous claim at
once, and a `running` claim once it is stale.

**A killed pod** is reported, but not repeated automatically: the retry of the CronJob exits 75 while
the claim is fresh, so the Job ends as failed. After `claimTtlSeconds`, a manual
`kubectl create job --from=cronjob/<name>` in the same interval has the same key, verifies the claim
and acts if necessary. Otherwise the next occurrence runs as planned.

**Verification.** In `restart` mode the tool writes, in the same PATCH that sets `restartedAt`, the
annotation `<prefix>/run-key: <key>` into the pod template of the target. Before taking over an
ambiguous or stale claim, the tool reads the target and compares the annotation with the key **of the
claim**:

- they are equal: that run was applied, so its key goes to `done-keys`. If it is also the key of this
  run, the tool exits 0; otherwise it continues with its own claim, in the same `replace`;
- otherwise: that run was not applied. The tool takes over and acts.

Without recording the old key, a late retry of the old run would find no trace of it and restart the
target a second time.

That is close to exactly once, at the cost of one GET. Comparing `restartedAt` against a time
window would also match a manual `kubectl rollout restart`. Changing the annotation
causes no extra rollout, because it is part of the restart patch.

In `scale` mode, repeating the PATCH is harmless, so an ambiguous or stale claim is taken over without
verification.

If the action succeeded but the outcome cannot be recorded, the tool logs a warning and exits 0. The
claim stays `running`, and the next run after it is stale verifies it.

## 7. Overlapping rollouts

The claim only lasts as long as the PATCH. A rollout continues for minutes afterwards, so two
`restart` runs with different keys a few seconds apart still produce two overlapping rollouts. The
claim cannot prevent that.

Before a `restart`, the tool checks whether a rollout of the target is in progress, with what
Kubernetes itself reports:

- `metadata.generation != status.observedGeneration`: the controller has not seen the last change, for
  example a `scale` just before. The tool reads again for up to 5 seconds, then it counts as in
  progress;
- Deployment: not in progress if the condition `Progressing` reports the rollout as complete
  (`NewReplicaSetAvailable`, and no old pods left) or as failed (status `False`). Otherwise the rules
  of `kubectl rollout status` apply;
- StatefulSet: in progress while `currentRevision` and `updateRevision` differ; with a partition,
  while fewer pods than expected are updated; never with `OnDelete`.

So a workload with broken pods can restart once its rollout has ended. A StatefulSet has no state for a
failed rollout: if a new pod does not become ready, restarts exit 75 until somebody repairs it.

If a rollout is in progress, the tool clears its claim and exits 75. This is on by default; the flag
`--allow-overlapping-rollout` turns it off for one run, and the chart value `rolloutCheck: false` for
a release or a vigil job. This needs only `get` on the target, which the Role already has.

Two different jobs with the same target have different Leases, so nothing serialises their API calls.
Normally the second one sees the rollout of the first and exits 75. If both check within the same
moment, both restart.

Consequence: in vigil mode a run that exits 75 is not repeated, because the chart sets
`on-failure: ignore`. An HTTP caller sees `result.status: error` and can retry. A scheduled run is
lost until its next occurrence; log it as a warning.

## 8. RBAC

Added to the existing Role:

```yaml
  - apiGroups: ["coordination.k8s.io"]
    resources: ["leases"]
    resourceNames: ["<fullname>-runlock"]   # in vigil mode one name per job
    verbs: ["get", "update"]
```

No `create`, `delete`, `patch`, `list` or `watch`; section 4 shows that `create` is not needed. If
the Lease is missing or not readable, the tool exits 77 and names the remedy (`helm upgrade`).
There is no switch to run without coordination instead.

`--lease <name>` (`K8S_SCALE_LEASE`) is required in every mode; without it the tool exits 2. The
chart and the Kustomize base set it. Outside of them, e.g. on a laptop with a kubeconfig, the user
creates the Lease; the manual gives the manifest and the Role rule.

## 9. Chart changes

```yaml
timeZone: UTC            # CronJob spec.timeZone, also passed to the tool

rolloutCheck: true       # section 7; also per vigil job, an error with mode scale

dedupe:                  # always on, there is no switch to turn it off
  annotationPrefix: k8s-scale-app-rs.git001.github.io
  claimTtlSeconds: 300   # 120 or more
  historySize: 32
  httpWindowSeconds: 30  # 5 or more

vigil:
  replicas: 1            # new
```

- All of it goes into `values.schema.json`. Unknown keys stay hard errors.
- The chart always renders one Lease per job and the Role rule, and passes the name of the Lease to
  each job as `K8S_SCALE_LEASE`.
- A vigil job name becomes part of a resource name, so it may contain only lower-case letters, digits
  and `-`. The chart fails for other names. Releases before 1.2.0 accept them.
- vigil mode: a job with `schedule` becomes two vigil services. `<job>` has no schedule, is started
  only over HTTPS and gets `K8S_SCALE_TRIGGER=api`. `<job>-scheduled` has the schedule and gets
  `K8S_SCALE_TRIGGER=schedule`. Both get `K8S_SCALE_JOB=<job>`, and both use the Lease of
  the job. The chart fails if a job name ends in `-scheduled` and collides with such a service.
  A job without `schedule` stays one service with `K8S_SCALE_TRIGGER=api`.
- Kustomize: as coordination is always on, the base gets the Lease, the components `rbac` and
  `rbac-statefulset` get the Role rule, and the CronJob gets `K8S_SCALE_JOB`, `K8S_SCALE_TRIGGER=schedule`, `K8S_SCALE_SCHEDULE`,
  `K8S_SCALE_SCHEDULE_TZ`, `POD_NAME` and the Lease name. The schedule and the time zone appear
  twice there (CronJob and environment). The base has `REPLACE_ME` in the environment, and each
  overlay copies the values with a Kustomize replacement: in the base, it would run before the
  patches of the overlay. An overlay without the replacement ends with exit code 2 instead of wrong
  keys.
- Every new `K8S_SCALE_*` variable needs a clap argument; otherwise the tool exits 2 as an unknown
  setting.
- Environment in both modes: `K8S_SCALE_JOB`, `K8S_SCALE_DEDUPE_*`, and `POD_NAME` through the
  Downward API, plus `K8S_SCALE_TRIGGER`, `K8S_SCALE_SCHEDULE` and `K8S_SCALE_SCHEDULE_TZ` for
  scheduled runs. In vigil mode `POD_NAME` must be added to `pass-env-glob`.
- `claimTtlSeconds` is at least 120, in the tool and in the schema. A run ends by itself after 115
  seconds, so a run that is alive cannot lose its claim.
- A schedule is rejected if vigild and the tool cannot read it: `@every 5m`, and steps without a range
  such as `5/15`. Kubernetes accepts both for a CronJob.
- The vigil Deployment uses a rolling update, as replicas may overlap.

## 10. What the implementation covers

- CronJob mode: one execution per occurrence, manual Jobs included.
- vigil mode with any number of replicas: scheduled jobs run once per occurrence; HTTPS duplicates
  inside the window run once; an HTTPS start of a scheduled job after its scheduled run is a
  separate run with its own key.
- `vigil.replicas` above 1 is allowed for all jobs.

## 11. Exit codes and logs

| Code | Meaning |
|-----|-------------------------------------------------------|
| 0 | acted, or skipped as a duplicate |
| 1 | no usable kubeconfig or CA bundle, before the first request |
| 2 | configuration error: missing settings (section 3) or unknown `K8S_SCALE_*` variables |
| 70 | API error, or the action failed (section 6) |
| 75 | busy: another run still holds the claim, contention not resolved, or a rollout in progress |
| 77 | Lease missing, or not permitted |

A skip exits 0. Otherwise the CronJob retry would fail again for correct behaviour. The difference
belongs in the log: one info line per run with job, key, key source, decision (`claimed`,
`skipped-done`, `took-over-stale`, `took-over-ambiguous`,
`recorded-after-verify`, `busy`, `rollout-in-progress`, `dry-run`) and holder identity.

Every message, errors included, is one log line with a timestamp, and all of them go to stderr.

No Prometheus metrics: a CLI that exits within a second has no endpoint to scrape. Counting the
log decisions is enough.

Timeouts: an explicit client timeout for every API call, and the whole sequence of claim, action
and record inside one `tokio::time::timeout` of 115 seconds. Every retry loop has
its own time limit, with jitter so that replicas do not retry in lockstep.

## 12. Known limits

- One Lease per job, not per target. Two jobs, or two releases, that act on the same workload are
  coordinated only by the rollout check (section 7).
- The target holds only the key of its last restart. If another job restarts the target between an
  ambiguous run and its verification, that run looks as if it was not applied, and is repeated.
- After a client timeout, the API server may still apply the PATCH. If that happens after the
  verification, the target restarts twice.
- An HTTPS trigger relies on the window. Two requests a few seconds apart can fall into two
  windows, and a deliberate second trigger of the same job inside one window is skipped; the
  caller has to wait for the next window, as the trigger takes no parameters.
- If a schedule restricts both the day of the month and the day of the week, and one of them starts
  with `*`, as in `0 0 */2 * 1`, Kubernetes runs on days that match both, while `croner` counts days
  that match one of them. Scheduled runs still get the right key, but a Job that is created by hand in
  between can get a key of its own, and then it acts.
- Clock skew between nodes only matters relative to `claimTtlSeconds`, `httpWindowSeconds` and the
  occurrence tolerance. Explicit keys are not affected.
- The vigil API lists a second service per scheduled job, `<job>-scheduled`. Starting it over
  HTTPS computes the occurrence key and is skipped if that occurrence ran already.

## 13. Tests

Unit tests against a stub API (kube `Client` over a tower service):

1. Key in `done-keys`: skip, no write, exit 0.
2. Same key, fresh claim, state `running`: waits. The other run finishes: exit 0, no action. It does
   not finish: **exit 75**, no action.
3. Same key, stale claim: verify, then take over.
4. Other key, fresh claim: waits, then acts if the claim is gone, otherwise exit 75.
5. First `replace` 409, second succeeds: one action. A 409 is retried, never treated as a skip.
6. Every `replace` 409: exit 75, no action.
7. Ring buffer over `historySize`: oldest entries dropped.
8. Lease GET 404 or 403: exit 77, no action. Each missing setting from section 3, and
   no `--lease`: exit 2, no request.
9. Key precedence, all sources present.
10. **Two jobs, same occurrence: two different keys, both run.**
11. **Action answered 4xx: claim cleared, exit 70; the retry runs.**
12. **Action timed out after sending: state `ambiguous`; the next run verifies, finds the run key on
    the target, records done, exits 0 without a second PATCH.**
13. Same as 12, run key not on the target: take over, act once.
14. **Key from the schedule: `*/15`, `0 6,7 * * 1-5` and `30 2 * * *` in `Europe/Vienna` on the night
    the clocks go back produce the expected occurrences; a manual Job in the interval gets the key
    of the scheduled one; a start 5 ms before the occurrence gets that occurrence, not the
    previous one; with a run every 20 seconds the tolerance shrinks to 10 seconds.**
15. `--force`: acts despite the Lease, logs a warning, records the key.
16. **Restart while a rollout is in progress: exit 75, claim cleared; with
    `--allow-overlapping-rollout` it acts.**
17. **Stale or ambiguous claim of another key, run key on the target: the old key is in `done-keys`
    and the new claim in the same `replace`; a late retry of the old run skips.**
18. Action succeeds, recording fails: warning, exit 0, claim stays `running`.
19. A new `K8S_SCALE_DEDUPE_*` variable is known to clap; a typo still exits 2.

Chart and Kustomize (`tests/chart/run.sh`, `tests/kustomize/run.sh`): the Leases, the Role rule and
the settings of each job, the rejected schedules and names, and the same schedule in the CronJob and
in the environment for each overlay.

Cluster tests (`tests/k8s/`):

20. CronJob mode: three `create job --from=cronjob` in one interval: one rollout, three Jobs
    successful. The third with `K8S_SCALE_FORCE=true`: two rollouts.
21. vigil with `replicas: 3`, two HTTP triggers of the same job from two connections inside the
    window: one rollout. Two different jobs: both run, also while the claim of the first
    is `ambiguous`.
22. A pod killed between claim and action: the test writes the claim that such a pod leaves behind
    into the Lease. While it is fresh, a Job ends as failed with exit 75, and there is no rollout.
    A manual Job after the TTL gives one rollout.
23. `helm upgrade` with a changed image tag right after a run, with `--server-side=true` and
    `false`: Lease annotations and `spec` survive; the next trigger in the same window still
    skips.
24. `helm upgrade` from 1.1.0, which has no Lease: the Leases are created, the first run of each job
    claims its own.
25. vigil with `replicas: 3` and a job every minute for 20 minutes: rollouts equal occurrences.
26. vigil with `replicas: 3`: the scheduled run of a job, then an HTTPS trigger of the same job:
    two rollouts.
