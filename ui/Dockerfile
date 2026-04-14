# syntax=docker/dockerfile:1.6

# Multi-stage build for the Elm frontend.
#
# Stage 1 (builder): downloads a pinned `elm` binary and compiles
# `src/Main.elm` to `dist/main.js` in --optimize mode.
# Stage 2 (runtime): an nginx:alpine image that serves the static
# bundle.  The browser talks directly to the api container via
# the host's exposed port, so no reverse proxy is needed.

FROM debian:bookworm-slim AS builder

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl gzip \
    && rm -rf /var/lib/apt/lists/*

ARG ELM_VERSION=0.19.1
RUN curl -fSL "https://github.com/elm/compiler/releases/download/${ELM_VERSION}/binary-for-linux-64-bit.gz" \
        -o /tmp/elm.gz \
    && gunzip /tmp/elm.gz \
    && chmod +x /tmp/elm \
    && mv /tmp/elm /usr/local/bin/elm

WORKDIR /build

COPY ui/elm.json ./elm.json
COPY ui/src ./src
COPY ui/index.html ./index.html
COPY ui/style.css ./style.css

RUN elm make src/Main.elm --optimize --output=dist/main.js

FROM nginx:1.27-alpine AS runtime

COPY --from=builder /build/index.html /usr/share/nginx/html/index.html
COPY --from=builder /build/style.css  /usr/share/nginx/html/style.css
COPY --from=builder /build/dist       /usr/share/nginx/html/dist

EXPOSE 80
