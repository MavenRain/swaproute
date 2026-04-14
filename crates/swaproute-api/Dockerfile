# syntax=docker/dockerfile:1.6

# Multi-stage build for the swaproute-api binary.
#
# Stage 1 (builder): compiles the workspace in release mode.  Only
# the api binary is copied into the runtime image.
# Stage 2 (runtime): a minimal debian-slim image that carries just
# the binary, the CA roots needed for Postgres TLS, and a non-root
# user.

FROM rust:1.83-slim-bookworm AS builder

RUN apt-get update \
    && apt-get install -y --no-install-recommends pkg-config libssl-dev ca-certificates \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /build

COPY Cargo.toml Cargo.lock ./
COPY crates ./crates

RUN cargo build --release --bin swaproute-api

FROM debian:bookworm-slim AS runtime

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --create-home --uid 10001 swaproute

WORKDIR /app

COPY --from=builder /build/target/release/swaproute-api /usr/local/bin/swaproute-api

USER swaproute

ENV SWAPROUTE_ADDR=0.0.0.0:3000
EXPOSE 3000

ENTRYPOINT ["/usr/local/bin/swaproute-api"]
