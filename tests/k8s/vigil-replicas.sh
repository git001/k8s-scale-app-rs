#!/usr/bin/env bash
# The run coordination with three vigil pods on a real cluster: a schedule that
# all of them run, and triggers over HTTPS that reach different pods.
#
# Needs KUBECONFIG, helm, curl and openssl. Creates and removes the namespace
# k8s-scale-replicas-test. Takes MINUTES plus about 3 minutes.
#
#   KUBECONFIG=/path/to/test-cluster.yml tests/k8s/vigil-replicas.sh
#
# Environment variables:
#   KUBECTL     kubectl binary (default: kubectl)
#   IMAGE_REPO  image repository (default: the chart's)
#   IMAGE_TAG   image tag        (default: the chart's)
#   MINUTES     how long to watch the job that runs every minute (default: 20)

set -uo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
NS=k8s-scale-replicas-test
# shellcheck source=tests/k8s/lib.sh
. "${REPO_ROOT}/tests/k8s/lib.sh"
start

MINUTES="${MINUTES:-20}"
RELEASE=k8s-scale-app-rs
TICK=${RELEASE}-tick-runlock

for name in web other ticker; do deployment "${name}"; done

openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -days 1 \
    -keyout "${WORK}/tls.key" -out "${WORK}/tls.crt" -subj /CN=localhost \
    -addext subjectAltName=DNS:localhost 2>/dev/null
PASSWORD="$(openssl rand -hex 16)"
openssl passwd -6 "${PASSWORD}" > "${WORK}/password-hash"
K create secret tls server --cert="${WORK}/tls.crt" --key="${WORK}/tls.key" >/dev/null
K create secret generic hash --from-file="${WORK}/password-hash" >/dev/null

cat > "${WORK}/values.yaml" <<'YAML'
serviceAccount: { create: true }
dedupe: { httpWindowSeconds: 60 }
vigil:
  enabled: true
  replicas: 3
  jobs:
    web: { mode: restart, name: web }
    other: { mode: restart, name: other }
    tick: { mode: restart, name: ticker, schedule: "* * * * *", scheduleTz: Europe/Vienna }
  identities:
    ci: { access: write, basic: { existingSecret: hash } }
  tls: { existingSecret: server }
YAML
IMAGE=()
[ -n "${IMAGE_REPO:-}" ] && IMAGE+=(--set "image.repository=${IMAGE_REPO}")
[ -n "${IMAGE_TAG:-}" ] && IMAGE+=(--set-string "image.tag=${IMAGE_TAG}")
helm install "${RELEASE}" "${REPO_ROOT}/chart" -n "${NS}" -f "${WORK}/values.yaml" "${IMAGE[@]}" >/dev/null \
    || { fail "helm install"; exit 1; }
K rollout status "deploy/${RELEASE}" --timeout=180s >/dev/null || { fail "vigil rollout"; exit 1; }
mapfile -t PODS < <(K get pod -l app.kubernetes.io/component=vigil -o name)
check "vigil pods" "${#PODS[@]}" 3

# One connection to each pod, not through the Service. kubectl port-forward ends
# when a connection breaks, so every request makes sure that it runs.
ensure_forward() { # pod number
    local pid="${WORK}/forward-$1.pid"
    if [ -s "${pid}" ] && kill -0 "$(cat "${pid}")" 2>/dev/null; then return; fi
    "${KUBECTL}" -n "${NS}" port-forward "${PODS[$1]}" "1845$1:8443" >/dev/null 2>"${WORK}/forward-$1.log" &
    echo "$!" > "${pid}"
    for _ in 1 2 3 4 5 6 7 8 9 10; do
        curl -s --max-time 2 --cacert "${WORK}/tls.crt" -o /dev/null "https://localhost:1845$1/v1/health" && return
        sleep 1
    done
    fail "connection to pod $1: $(cat "${WORK}/forward-$1.log")"
}
for i in 0 1 2; do ensure_forward "${i}"; done

trigger() { # pod number, job: prints the status of the run
    ensure_forward "$1" >&2
    curl -s --max-time 150 --cacert "${WORK}/tls.crt" -u "ci:${PASSWORD}" -H 'Content-Type: application/json' \
        -d "{\"action\":\"start\",\"services\":[\"$2\"]}" "https://localhost:1845$1/v1/services" \
        | sed -n 's/.*"result":{.*"status":"\([a-z]*\)".*/\1/p'
}
# Waits until the given second of the minute, or a later one before $2.
second() { while s=$((10#$(date +%S))); [ "${s}" -lt "$1" ] || [ "${s}" -ge "$2" ]; do sleep 0.5; done; }

# The time windows and the schedule both change with the minute.
next_minute() { sleep $((60 - 10#$(date +%S))); }

echo "==> Triggers over HTTPS"
second 0 20
for i in 0 1 2; do trigger "${i}" web > "${WORK}/web-${i}" & pids[i]=$!; done
trigger 0 other > "${WORK}/other-0"
wait "${pids[@]}"
check "three triggers of one job" "$(cat "${WORK}"/web-?)" donedonedone
check "one rollout" "$(revision web)" 2
check "another job at the same time" "$(cat "${WORK}/other-0")" done
check "its rollout" "$(revision other)" 2
settled web
settled other

next_minute
leave_claim "${RELEASE}-web-runlock" web:lost ambiguous 1
check "a job whose neighbour has an ambiguous claim" "$(trigger 1 other)" done
check "its rollout" "$(revision other)" 3
check "the job with the claim" "$(trigger 2 web)" done
check "its rollout" "$(revision web)" 3

echo "==> The schedule and a trigger of the same job"
next_minute
second 15 25
settled ticker
before="$(revision ticker)"
check "trigger" "$(trigger 1 tick)" done
check "one more rollout" "$(revision ticker)" $((before + 1))
settled ticker
check "a trigger of the scheduled service" "$(trigger 2 tick-scheduled)" done
check "that occurrence ran already" "$(revision ticker)" $((before + 1))

echo "==> ${MINUTES} minutes of a job that runs every minute in three pods"
second 30 50
before="$(revision ticker)"
first=$(($(date +%s) / 60 + 1))
sleep $((MINUTES * 60))
check "rollouts" $(($(revision ticker) - before)) "${MINUTES}"
keys="$(lease_annotation "${TICK}" done-keys | tr -d '[]\\" ' | tr ',' '\n')"
want="$(for m in $(seq "${first}" $((first + MINUTES - 1))); do echo "tick:tick-$((m * 60))"; done)"
check "each occurrence is recorded once" "$(grep -cxF "${want}" <<<"${keys}")" "${MINUTES}"
check "no claim is left" "$(lease_annotation "${TICK}" current-key)" ""

# Counted over all pods: one of them acts, the others skip or find it done.
logs="$(for pod in "${PODS[@]}"; do K logs "${pod}" -c vigil --tail=-1; done)"
echo "decisions: $(grep -o 'decision=[a-z-]*' <<<"${logs}" | sort | uniq -c | tr -s ' \n' ' ')"
