#!/usr/bin/env bash
# The run coordination in CronJob mode on a real cluster: several Jobs for one
# occurrence, claims left behind, rollouts in progress, and Helm upgrades.
#
# Needs KUBECONFIG and helm, and network access for the chart 1.1.0. Creates and
# removes the namespace k8s-scale-cronjob-test. Takes about 5 minutes.
#
#   KUBECONFIG=/path/to/test-cluster.yml tests/k8s/cronjob.sh
#
# Environment variables:
#   KUBECTL     kubectl binary (default: kubectl)
#   IMAGE_REPO  image repository (default: the chart's)
#   IMAGE_TAG   image tag        (default: the chart's)

set -uo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
NS=k8s-scale-cronjob-test
# shellcheck source=tests/k8s/lib.sh
. "${REPO_ROOT}/tests/k8s/lib.sh"
start

RELEASE=k8s-scale-app-rs
LEASE=${RELEASE}-runlock
# The CronJob itself does not start during the test. All Jobs by hand belong to
# the last first of January.
VALUES=(--set mode=restart --set target.name=web --set serviceAccount.create=true --set-string schedule='0 0 1 1 *')
IMAGE=()
[ -n "${IMAGE_REPO:-}" ] && IMAGE+=(--set "image.repository=${IMAGE_REPO}")
[ -n "${IMAGE_TAG:-}" ] && IMAGE+=(--set-string "image.tag=${IMAGE_TAG}")

upgrade() { helm upgrade "${RELEASE}" "${REPO_ROOT}/chart" -n "${NS}" "${VALUES[@]}" "${IMAGE[@]}" "$@" >/dev/null; }

# job <name> [VARIABLE=value...]: runs a Job of the CronJob. Prints the exit
# code of its last pod and the decision from the log.
job() {
    local name="$1" pod="" code="" done=""
    shift
    K create job "${name}" --from="cronjob/${RELEASE}" --dry-run=client -o yaml > "${WORK}/job.yaml"
    if [ $# -gt 0 ]; then
        K set env --local -f "${WORK}/job.yaml" "$@" -o yaml > "${WORK}/job-env.yaml"
        mv "${WORK}/job-env.yaml" "${WORK}/job.yaml"
    fi
    K create -f "${WORK}/job.yaml" >/dev/null
    for _ in $(seq 150); do
        done="$(K get job "${name}" -o jsonpath='{.status.conditions[?(@.status=="True")].type}')"
        case "${done}" in *Complete* | *Failed*) break ;; esac
        sleep 1
    done
    pod="$(K get pod -l "job-name=${name}" --sort-by=.metadata.creationTimestamp -o name | tail -1)"
    code="$(K get "${pod}" -o jsonpath='{.status.containerStatuses[0].state.terminated.exitCode}')"
    echo "${code} $(K logs "${pod}" | sed -n 's/.* decision=\([a-z-]*\).*/\1/p' | tail -1)"
}

deployment web

echo "==> Upgrade from 1.1.0, which has no Lease"
helm install "${RELEASE}" oci://ghcr.io/git001/charts/k8s-scale-app-rs --version 1.1.0 -n "${NS}" \
    "${VALUES[@]}" >/dev/null 2>&1 || fail "install 1.1.0"
check "a Job of 1.1.0" "$(job old)" "0 "
settled web
check "it restarts the target" "$(revision web)" 2
upgrade || fail "upgrade from 1.1.0"
check "the upgrade creates the Lease" "$(K get lease "${LEASE}" -o name)" "lease.coordination.k8s.io/${LEASE}"

echo "==> Several Jobs for one occurrence"
check "a dry run" "$(job dry K8S_SCALE_DRY_RUN=true)" "0 dry-run"
check "it changes nothing" "$(revision web)" 2
check "first Job" "$(job first)" "0 claimed"
check "second Job" "$(job second)" "0 skipped-done"
check "one rollout" "$(revision web)" 3
settled web
check "third Job with force" "$(job third K8S_SCALE_FORCE=true)" "0 claimed"
check "two rollouts" "$(revision web)" 4
settled web
K create job a --from="cronjob/${RELEASE}" --dry-run=client -o yaml > "${WORK}/a.yaml"
for n in 1 2 3 4; do
    sed "s/^  name: a\$/  name: same-${n}/" "${WORK}/a.yaml" \
        | K set env --local -f - K8S_SCALE_RUN_KEY=at-once -o yaml | K create -f - >/dev/null &
done
wait
for n in 1 2 3 4; do K wait "job/same-${n}" --for=condition=Complete --timeout=90s >/dev/null || fail "Job same-${n}"; done
check "four Jobs at the same time: one rollout" "$(revision web)" 5
settled web

echo "==> Helm upgrade right after a run"
for server_side in true false; do
    before="$(lease_annotation "${LEASE}" done-keys)"
    upgrade --server-side="${server_side}" --set "logLevel=debug" --set "backoffLimit=1" \
        || fail "upgrade --server-side=${server_side}"
    check "--server-side=${server_side} keeps the keys" "$(lease_annotation "${LEASE}" done-keys)" "${before}"
    check "the next Job skips" "$(job "after-${server_side}")" "0 skipped-done"
done
check "no rollout" "$(revision web)" 5

echo "==> A run was killed"
leave_claim "${LEASE}" "${RELEASE}:killed" running 1
K get lease "${LEASE}" -o jsonpath='{.spec.renewTime}' > "${WORK}/renew"
upgrade --server-side=false
check "an upgrade keeps the claim" "$(K get lease "${LEASE}" -o jsonpath='{.spec.renewTime}')" "$(cat "${WORK}/renew")"
check "a Job while the claim is fresh" "$(job fresh K8S_SCALE_RUN_KEY=killed)" "75 busy"
check "its retry ends the same way" "$(K get pod -l job-name=fresh -o name | wc -l)" 2
check "no rollout" "$(revision web)" 5
leave_claim "${LEASE}" "${RELEASE}:killed" running 301
check "after the TTL" "$(job stale K8S_SCALE_RUN_KEY=killed)" "0 took-over-stale"
check "one rollout" "$(revision web)" 6
settled web
# The run reached the target before it was killed.
K annotate lease "${LEASE}" "${PREFIX}/done-keys-" >/dev/null
leave_claim "${LEASE}" "${RELEASE}:killed" ambiguous 1
check "a run that reached the target" "$(job applied K8S_SCALE_RUN_KEY=killed)" "0 recorded-after-verify"
check "no rollout" "$(revision web)" 6

echo "==> A rollout of the target"
K patch deploy web --type=merge -p '{"spec":{"progressDeadlineSeconds":60}}' >/dev/null
settled web
K set image deploy/web pause=registry.invalid/none:1 >/dev/null
check "a Job during the rollout" "$(job rolling K8S_SCALE_RUN_KEY=rolling)" "75 rollout-in-progress"
check "the Job restarts nothing" "$(revision web)" 7
K wait deploy/web --for=condition=Progressing=false --timeout=120s >/dev/null || fail "the rollout does not fail"
check "a Job after the rollout has failed" "$(job broken K8S_SCALE_RUN_KEY=rolling)" "0 claimed"
check "it restarts the target" "$(revision web)" 8
K set image deploy/web pause=registry.k8s.io/pause:3.10 >/dev/null
settled web

echo "==> Without the Lease"
before="$(revision web)"
K delete lease "${LEASE}" >/dev/null
check "a Job" "$(job without K8S_SCALE_RUN_KEY=without)" "77 "
check "no rollout" "$(revision web)" "${before}"
upgrade || fail "upgrade without the Lease"
check "an upgrade creates it again" "$(job again K8S_SCALE_RUN_KEY=without)" "0 claimed"
