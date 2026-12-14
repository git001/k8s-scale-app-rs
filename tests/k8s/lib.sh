# Shared by the tests of the run coordination. Expects NS, the namespace of the test.

: "${KUBECONFIG:?KUBECONFIG must point at a test cluster}"
export KUBECONFIG
KUBECTL="${KUBECTL:-kubectl}"
PREFIX=k8s-scale-app-rs.git001.github.io
WORK="$(mktemp -d)"
FAILS=0

K() { "${KUBECTL}" -n "${NS}" "$@"; }
pass() { echo "PASS $1"; }
fail() { echo "FAIL $1"; FAILS=$((FAILS + 1)); }
check() { if [ "$2" = "$3" ]; then pass "$1 ($2)"; else fail "$1: got [$2], want [$3]"; fi; }

cleanup() {
    for pid in "${WORK}"/*.pid; do [ -s "${pid}" ] && kill "$(cat "${pid}")" 2>/dev/null; done
    "${KUBECTL}" delete namespace "${NS}" --wait=true --timeout=150s --ignore-not-found >/dev/null
    rm -rf "${WORK}"
    echo "failures: ${FAILS}"
    if [ "${FAILS}" -ne 0 ]; then exit 1; fi
}

start() {
    if "${KUBECTL}" get namespace "${NS}" >/dev/null 2>&1; then
        echo "namespace ${NS} already exists: is another run active?" >&2
        exit 2
    fi
    trap cleanup EXIT
    "${KUBECTL}" create namespace "${NS}" >/dev/null
}

deployment() { # name
    K create deployment "$1" --image=registry.k8s.io/pause:3.10 --replicas=1 >/dev/null
    K rollout status "deploy/$1" --timeout=150s >/dev/null || fail "rollout $1"
}

# Every restart is a new revision of the Deployment.
revision() { K get deploy "$1" -o jsonpath='{.metadata.annotations.deployment\.kubernetes\.io/revision}'; }
settled() { K rollout status "deploy/$1" --timeout=150s >/dev/null || fail "rollout $1"; }

lease_annotation() { # Lease, name
    K get lease "$1" -o json | sed -n "s|^ *\"${PREFIX}/$2\": \"\(.*\)\",\{0,1\}\$|\1|p"
}

# The claim that a killed run (running) or a run without an answer (ambiguous)
# leaves behind.
leave_claim() { # Lease, key, state, age in seconds
    local since
    since="$(date -u -d "-$4 seconds" +%Y-%m-%dT%H:%M:%S.000000Z)"
    K patch lease "$1" --type=merge -p "{
        \"metadata\": {\"annotations\": {\"${PREFIX}/current-key\": \"$2\", \"${PREFIX}/current-state\": \"$3\"}},
        \"spec\": {\"holderIdentity\": \"killed/0\", \"leaseDurationSeconds\": 300,
                   \"acquireTime\": \"${since}\", \"renewTime\": \"${since}\"}}" >/dev/null
}
