#!/usr/bin/env bash
# Sets the base images of both Containerfiles to the current versions, each as
# <image>:<tag>@<digest>. Changes only the files; look at the diff, build and
# commit. Needs skopeo and network access.
#
# Usage: scripts/base-images.sh   (or: make base-images)
set -euo pipefail

cd "$(dirname "$0")/.."
FILES=(Containerfile Containerfile.debug)
UBI=registry.access.redhat.com/ubi10
RUST=docker.io/library/rust

pin() { # image, tag
    local image="$1" tag="$2" digest
    digest="$(skopeo inspect --no-tags --format '{{.Digest}}' "docker://${image}:${tag}")"
    [[ "${digest}" =~ ^sha256:[0-9a-f]{64}$ ]] || { echo "ERROR: no digest for ${image}:${tag}" >&2; exit 1; }
    sed -i -E "s|^(FROM ${image}):[^ ]+|\1:${tag}@${digest}|" "${FILES[@]}"
    grep -q -F "FROM ${image}:${tag}@${digest}" "${FILES[@]}" \
        || { echo "ERROR: no FROM line for ${image}" >&2; exit 1; }
    echo "${image}:${tag}@${digest}"
}

# The builder has the toolchain that cargo uses.
rust_version="$(sed -n 's/^channel = "\(.*\)"/\1/p' rust-toolchain.toml)"
pin "${RUST}" "${rust_version}"

# The labels of "latest" name its fixed tag, e.g. 10.3-1797228972.
for name in ubi-minimal ubi-micro; do
    tag="$(skopeo inspect --no-tags \
        --format '{{index .Labels "version"}}-{{index .Labels "release"}}' "docker://${UBI}/${name}:latest")"
    [[ "${tag}" =~ ^[0-9.]+-[0-9]+$ ]] || { echo "ERROR: unexpected version of ${name}: ${tag}" >&2; exit 1; }
    pin "${UBI}/${name}" "${tag}"
done
