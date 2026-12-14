# k8s-scale-app-rs

Small Rust CLI that does one of two things to a Kubernetes Deployment or StatefulSet, via the Kubernetes API:

- **scale** it to a fixed replica count
- **restart** it with a rolling restart, like `kubectl rollout restart`

There are two ways to run it in the cluster:

- as a **CronJob**, deployed with Helm or Kustomize
- **over HTTPS**, through [vigil](https://github.com/git001/vigil-rs), deployed with Helm

![What starts the tool and what it acts on](docs/images/overview.svg)

Features:

- Each run acts once, also with retries, repeated requests or several vigil pods
- Minimal RBAC: `scale` uses the `scale` subresource, and the Role is limited to one namespace
- Server-side dry run
- Unknown settings are errors, so a typo cannot turn a dry run into a real change
- Optional extra CA chain for the cluster API, e.g. a corporate CA
- Signed images and chart, with SBOM and SLSA provenance for the images

## Quick start

Scale `my-app` to 0 every weekday at 19:00:

```bash
helm install scale-my-app oci://ghcr.io/git001/charts/k8s-scale-app-rs \
  --namespace my-app-dev \
  --set schedule="0 19 * * 1-5" \
  --set target.name=my-app --set target.replicas=0 \
  --set serviceAccount.create=true
```

Add `--set target.dryRun=true` to try it without a change.

## Documentation

The manual is also available as one [PDF](docs/pdf/manual.pdf).

| Chapter | Content |
|---------|---------|
| [Overview](docs/manual/01-overview.md) | Ways to run the tool, requirements, images, resources and quota |
| [Command line](docs/manual/02-command-line.md) | Options, environment variables, exit codes |
| [Deploy with Helm](docs/manual/03-helm.md) | CronJob, important values |
| [Trigger over HTTPS with vigil](docs/manual/04-vigil.md) | Jobs, identities, OpenShift Route, Gateway API |
| [Deploy with Kustomize](docs/manual/05-kustomize.md) | Base, components, overlays |
| [Extra CA chain](docs/manual/06-extra-ca.md) | Trust a corporate CA |
| [RBAC](docs/manual/07-rbac.md) | What the Role allows |
| [Run coordination](docs/manual/08-run-coordination.md) | Why each run acts once, failures, running a job again |

Design: [run coordination](docs/design/run-coordination.md) explains why it works this way.

Blog posts: [k8s-scale-app-rs: Scale or Restart a Kubernetes Deployment from a CronJob](https://blog.none.at/blog/2026/2026-07-06-k8s-scale-app-rs/) and [k8s-scale-app-rs 1.1: Trigger Scale and Restart Jobs over HTTPS with vigil, mTLS and the Gateway API](https://blog.none.at/blog/2026/2026-11-09-k8s-scale-app-rs/).

## Build locally

Needs Rust 1.100 (edition 2024). The Kubernetes API types are those of the k8s-openapi feature `v1_34`.

```bash
cargo build --release
./target/release/k8s-scale-app-rs --help
./target/release/k8s-scale-app-rs scale --help
./target/release/k8s-scale-app-rs restart --help
```

The release binary uses `mimalloc` as the global allocator (`#[global_allocator]` in [src/main.rs](src/main.rs)).

## Testing

Three test surfaces, all invoked by `cargo test`:

| Where                | Purpose                                                              | Needs cluster? |
|----------------------|----------------------------------------------------------------------|----------------|
| [src/](src/), `tests.rs` of each module   | Unit tests, with a stub of the Kubernetes API         | no             |
| [tests/cli/](tests/cli/)                  | CLI parsing, validation, help output (subprocess)     | no             |
| [tests/cluster.rs](tests/cluster.rs)      | Auth + client-build + API roundtrip against real API  | auto-skip      |

Cluster tests auto-skip (they print a `SKIP:` line and pass) unless one of these is true:

- `KUBECONFIG` env var is set and the file exists
- `/var/run/secrets/kubernetes.io/serviceaccount/token` exists (in-cluster)

```bash
# Without cluster (unit + CLI tests only):
cargo test --release

# With cluster (all tests):
KUBECONFIG=~/.kube/config cargo test --release
```

### VTest2 tests and coverage

The [VTest2](https://code.vinyl-cache.org/vtest/VTest2) tests in [tests/vtest/](tests/vtest/) run the real binary against a fake Kubernetes API server and check the requests it sends. They need no cluster, but the `vtest` binary. See [tests/vtest/README.md](tests/vtest/README.md).

```bash
cargo build
tests/vtest/run.sh                     # VTest2 tests only
tests/vtest/run.sh --coverage          # unit + Rust integration + VTest2, combined report
tests/vtest/run.sh --coverage --html   # the same as an HTML report
```

Coverage needs `cargo-llvm-cov` and the `llvm-tools` rustup component. A coverage run ignores `KUBECONFIG` unless `CLUSTER_TEST=1` is set.

### Chart values

[tests/chart/run.sh](tests/chart/run.sh) needs Helm, but no cluster. It renders the shipped values files and checks that unknown keys and wrong values are rejected. [tests/kustomize/run.sh](tests/kustomize/run.sh) does the same for the Kustomize overlays and needs `kubectl`.

### Tests on a cluster

These scripts install the chart on the cluster in `KUBECONFIG`. Each one creates and removes its own namespace.

| Script | What it covers | Namespace |
|--------|----------------|-----------|
| [vigil.sh](tests/k8s/vigil.sh) | vigil mode: jobs over HTTPS, identities, a schedule, RBAC | `k8s-scale-vigil-test` |
| [cronjob.sh](tests/k8s/cronjob.sh) | Run coordination with Jobs: duplicates, killed runs, rollouts, Helm upgrades | `k8s-scale-cronjob-test` |
| [vigil-replicas.sh](tests/k8s/vigil-replicas.sh) | Run coordination with three vigil pods, takes about 25 minutes | `k8s-scale-replicas-test` |

```bash
KUBECONFIG=~/.kube/test-cluster.yml tests/k8s/vigil.sh
```

## Build the container image

Two variants live side by side. Both share the same builder stage but differ in the runtime base:

| File                                  | Base image                            | Tag suffix   | Size    | Contains |
|---------------------------------------|---------------------------------------|--------------|---------|----------|
| [Containerfile](Containerfile)        | `registry.access.redhat.com/ubi10/ubi-micro` | (none) | ~40 MB  | Binary + CA trust store + time zones + `/licenses/` — no package manager, no `curl`/`dig` |
| [Containerfile.debug](Containerfile.debug) | `registry.access.redhat.com/ubi10/ubi-minimal` | `-debug` | ~120 MB | Everything above + `bash`, `curl`, `bind-utils` (`dig`) |

Local build:

```bash
# Default (distroless-style):
podman build -t ghcr.io/git001/k8s-scale-app-rs:local .

# Debug variant:
podman build -f Containerfile.debug -t ghcr.io/git001/k8s-scale-app-rs:local-debug .
```

The base images are fixed to a version and a digest. `make base-images` sets them to the current versions, e.g. before a release. It needs `skopeo`.

Both images run as UID `1001` and generate a `LICENSES.txt` bundle from `cargo-about` during build. The bundle plus the project `LICENSE` are placed under `/licenses/` inside the image (the path Red Hat expects for UBI compliance).

## Build the documentation

```bash
make
```

This renders [docs/diagrams/](docs/diagrams/) to SVG and the manual to PDF, only what changed. The results are committed, and CI does not build them. It needs Graphviz, [pandoc](https://pandoc.org/), [typst](https://typst.app/) and the fonts IBM Plex Sans and Mono; see the [Makefile](Makefile).

## Continuous integration

[.github/workflows/build-publish.yaml](.github/workflows/build-publish.yaml) runs on every push to `main`, every tag `v*`, and (build-only) on pull requests:

1. **`test`** — `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test --release`. Cluster tests auto-skip in CI.
2. **`build-image`** — matrix over both Containerfiles. Each variant is built with buildx, pushed to `ghcr.io/git001/k8s-scale-app-rs`, smoke-tested, then:
   - signed with **cosign keyless** via GitHub OIDC (no key management, uses Sigstore Fulcio + Rekor),
   - has an SPDX-JSON **SBOM** generated with syft attached via `cosign attest --type spdxjson`,
   - has an **SLSA build provenance** attestation pushed with `actions/attest-build-provenance`.
3. **`publish-chart`** — `helm lint` and `helm package` on every push; OCI push to `oci://ghcr.io/git001/charts` + cosign-sign + SLSA provenance only on tag events (avoids overwrite conflicts on GHCR).
4. **`release`** — creates the GitHub Release with the packaged chart, only on tag events.

### Verifying a published image

This needs cosign v3; cosign v2 finds no signatures.

```bash
IMG=ghcr.io/git001/k8s-scale-app-rs:latest
IDENTITY='^https://github.com/git001/k8s-scale-app-rs/'
ISSUER=https://token.actions.githubusercontent.com

# Signature
cosign verify \
  --certificate-identity-regexp "$IDENTITY" \
  --certificate-oidc-issuer "$ISSUER" \
  "$IMG"

# SBOM attestation
cosign verify-attestation --type spdxjson \
  --certificate-identity-regexp "$IDENTITY" \
  --certificate-oidc-issuer "$ISSUER" \
  "$IMG"

# SLSA provenance (version 1)
cosign verify-attestation --type slsaprovenance1 \
  --certificate-identity-regexp "$IDENTITY" \
  --certificate-oidc-issuer "$ISSUER" \
  "$IMG"
```

For enforcement inside the cluster, use an admission controller that consumes cosign attestations — [Kyverno](https://kyverno.io/), [Sigstore policy-controller](https://github.com/sigstore/policy-controller), or [Connaisseur](https://sse-secure-systems.github.io/connaisseur/).

## License

MIT — see [LICENSE](LICENSE). The published container images also ship an aggregated `/licenses/LICENSES.txt` with the full text of every Rust crate license bundled into the release binary, generated from [about.toml](about.toml) via `cargo-about`. Accepted SPDX identifiers are whitelisted there — an unknown license in a new dependency will fail the container build on purpose.
