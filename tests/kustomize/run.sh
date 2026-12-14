#!/usr/bin/env bash
# Renders each Kustomize overlay without a cluster and checks the settings of
# the run coordination. Needs kubectl.
#
# Usage: tests/kustomize/run.sh
set -u

REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
FAILED=0

check() { # description, got, want
    if [ "$2" = "$3" ]; then echo "ok   $1"; else FAILED=$((FAILED + 1)); echo "FAIL $1: got [$2], want [$3]"; fi
}

for overlay in "${REPO_ROOT}"/kustomize/overlays/*/; do
    name="$(basename "${overlay}")"
    if ! out="$(kubectl kustomize "${overlay}")"; then
        FAILED=$((FAILED + 1))
        echo "FAIL ${name} does not render"
        continue
    fi
    env_value() { grep -A1 -- "- name: $1\$" <<<"${out}" | sed -n "s/^ *value: //p"; }
    spec_value() { sed -n "s/^  $1: //p" <<<"${out}"; }

    # Different values would give the runs the wrong keys.
    check "${name}: schedule" "$(env_value K8S_SCALE_SCHEDULE)" "$(spec_value schedule)"
    check "${name}: time zone" "$(env_value K8S_SCALE_SCHEDULE_TZ)" "$(spec_value timeZone)"
    check "${name}: no placeholder is left" "$(grep -c REPLACE_ME <<<"${out}")" 0
    lease="$(env_value K8S_SCALE_LEASE)"
    check "${name}: Lease ${lease} exists" "$(grep -A7 '^kind: Lease$' <<<"${out}" | grep -c "^  name: ${lease}\$")" 1
    check "${name}: the Role allows the Lease" "$(grep -A1 'resourceNames:' <<<"${out}" | grep -c -- "- ${lease}\$")" 1
done

echo "${FAILED} failed"
[ "${FAILED}" -eq 0 ]
