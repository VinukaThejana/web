# syntax=docker/dockerfile:1

# Container build of the same `portfolio` binary, serving on :8080 (local/non-Lambda mode).
# The Rust image is pinned to an exact release; Debian is pinned to the bookworm release line
# so security updates still arrive. Pin both by digest if builds must be bit-for-bit repeatable.

FROM rust:1.99.0-bookworm AS builder
WORKDIR /app
ENV SQLX_OFFLINE=true
COPY . .
# Cache mounts keep the registry and target dir between builds (in place of cargo-chef);
# the binary is copied out because the target mount is not part of the image.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/app/target \
    cargo build --release --locked --bin portfolio \
    && cp target/release/portfolio /usr/local/bin/portfolio

FROM debian:12-slim AS runtime
WORKDIR /app

RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --no-create-home --shell /usr/sbin/nologin app

COPY --from=builder /usr/local/bin/portfolio /usr/local/bin/portfolio
COPY --from=builder /app/public /app/public

USER app
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/portfolio"]
