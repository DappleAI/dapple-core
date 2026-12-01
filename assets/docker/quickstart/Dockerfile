# One image for the Docker quick start (compose.yaml at the repo root).
#
# Every quick-start service runs from this image, so the workspace's shared
# dependencies compile once instead of once per service. Build context is
# the repository root:
#
#   docker build -f assets/docker/quickstart/Dockerfile -t dapple-core .
#
# For production-style per-service images, use the root Dockerfile instead.

FROM rust:1.100-trixie AS builder
WORKDIR /app
ENV SQLX_OFFLINE=true \
    CARGO_INCREMENTAL=0 \
    CARGO_PROFILE_RELEASE_DEBUG=0
ARG TARGETARCH

COPY . .

# The cache mounts keep the registry and target/ between builds, so a rebuild
# after a source edit recompiles only what changed. Binaries are copied out of
# the cached target/ because cache mounts are not part of the image.
RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,target=/app/target,sharing=locked \
    # gemm-common's FP16 SIMD needs this on arm64 (Apple Silicon hosts).
    if [ "$TARGETARCH" = "arm64" ]; then export RUSTFLAGS="-C target-feature=+fp16"; fi && \
    cargo build --release --locked \
      -p dapple-prompt-api --bin dapple-prompt-api --bin dapple-admin \
      -p dapple-prompt-flow --bin dapple-prompt-flow \
      -p dapple-prompt-conduit --bin dapple-prompt-conduit && \
    mkdir -p /out && \
    cp target/release/dapple-prompt-api target/release/dapple-admin \
       target/release/dapple-prompt-flow target/release/dapple-prompt-conduit /out/

FROM debian:trixie-slim
# curl, jq and tar let the hello-dapple example run inside the stack
# (`docker compose run --rm example`), so the host needs nothing but Docker.
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl jq tar \
    && rm -rf /var/lib/apt/lists/*
COPY --from=builder /out/ /usr/local/bin/
COPY examples /opt/dapple/examples
WORKDIR /opt/dapple
