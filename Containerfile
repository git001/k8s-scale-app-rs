# syntax=docker/dockerfile:1
#
# Default image: distroless — only the app binary, CA trust store and
# license files. No shell, no package manager, no OS utilities. For
# debugging use Containerfile.debug (contains bash/curl/dig).

# ---- Build stage --------------------------------------------------------
FROM docker.io/library/rust:1.100 AS builder

WORKDIR /build

# The release binary, because compiling cargo-about takes as long as the tool itself.
# For another version, take the SHA256 sums from its GitHub release.
RUN set -eu; \
    version=0.9.3; \
    arch="$(uname -m)"; \
    case "$arch" in \
        x86_64)  sha256=3ad1e94ea1e63d69d1961f4fb15ccbbe9575d906111f96d2cb4dce6df48f71b4 ;; \
        aarch64) sha256=eb4d9ff6ebd2518152a8308729431a04b3836e71d2bd5ead7aea69f91a71162e ;; \
        *) echo "ERROR: no cargo-about binary for $arch" >&2; exit 1 ;; \
    esac; \
    name="cargo-about-$version-$arch-unknown-linux-musl"; \
    curl -fsSL --retry 3 -o /tmp/about.tar.gz \
        "https://github.com/EmbarkStudios/cargo-about/releases/download/$version/$name.tar.gz"; \
    echo "$sha256  /tmp/about.tar.gz" | sha256sum -c -; \
    tar -xzf /tmp/about.tar.gz -C /usr/local/cargo/bin --strip-components=1 --no-same-owner "$name/cargo-about"; \
    rm /tmp/about.tar.gz; \
    cargo about --version

COPY Cargo.toml Cargo.lock rust-toolchain.toml about.toml about.hbs ./
COPY src ./src

RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/build/target \
    cargo build --release && \
    mkdir -p /out/licenses && \
    cargo about generate about.hbs > /out/licenses/LICENSES.txt && \
    cp target/release/k8s-scale-app-rs /out/k8s-scale-app-rs && \
    strip /out/k8s-scale-app-rs

# ---- ca-certificates source stage ---------------------------------------
# ubi10-micro ships without ca-certificates. Pull them from ubi-minimal so
# TLS to arbitrary APIs (KUBECONFIG use-case) works. The in-cluster CA is
# still mounted from the ServiceAccount secret at runtime.
FROM registry.access.redhat.com/ubi10/ubi-minimal:latest AS ca-source
RUN microdnf install -y ca-certificates && microdnf clean all

# ---- Runtime stage (distroless via ubi10-micro) -------------------------
FROM registry.access.redhat.com/ubi10/ubi-micro:latest

LABEL org.opencontainers.image.source="https://github.com/git001/k8s-scale-app-rs" \
      org.opencontainers.image.title="k8s-scale-app-rs" \
      org.opencontainers.image.description="Set Kubernetes Deployment replicas via the Kubernetes API (distroless)" \
      org.opencontainers.image.licenses="MIT"

COPY --from=ca-source /etc/pki /etc/pki
COPY --from=builder /out/k8s-scale-app-rs /usr/local/bin/k8s-scale-app-rs
COPY --from=builder /out/licenses/LICENSES.txt /licenses/LICENSES.txt
COPY LICENSE /licenses/LICENSE

USER 1001:1001

ENTRYPOINT ["/usr/local/bin/k8s-scale-app-rs"]
