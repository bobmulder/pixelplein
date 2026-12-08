# syntax=docker/dockerfile:1
#
# Pixelplein in één container (ontwerp M16): de server en de browserclient.
#
#   docker compose up --build        # en dan http://localhost:8080
#
# Stap 1 bouwt de server en de wasm-client, stap 2 is een kleine image met
# alleen wat nodig is om te spelen. De database staat in /data (een volume).

ARG RUST_VERSION=1.100
ARG TRUNK_VERSION=0.22.2

FROM rust:${RUST_VERSION}-slim-bookworm AS build
ARG TRUNK_VERSION
ARG TARGETARCH

# Achter een proxy met een eigen certificaat: geef het mee met
# `--secret id=extra_ca,src=pad/naar/ca.crt`. Zonder dat gebeurt er niets.
RUN --mount=type=secret,id=extra_ca,required=false \
    if [ -s /run/secrets/extra_ca ]; then \
        cp /run/secrets/extra_ca /usr/local/share/ca-certificates/extra_ca.crt \
        && update-ca-certificates; \
    fi
# brotli comprimeert de wasm (scripts/comprimeer.sh).
RUN apt-get update \
    && apt-get install -y --no-install-recommends brotli \
    && rm -rf /var/lib/apt/lists/*
ENV SSL_CERT_FILE=/etc/ssl/certs/ca-certificates.crt \
    CARGO_HTTP_CAINFO=/etc/ssl/certs/ca-certificates.crt

# Trunk bouwt de browserclient; het haalt zelf wasm-bindgen en wasm-opt op.
ADD https://github.com/trunk-rs/trunk/releases/download/v${TRUNK_VERSION}/trunk-x86_64-unknown-linux-gnu.tar.gz /tmp/trunk-amd64.tar.gz
ADD https://github.com/trunk-rs/trunk/releases/download/v${TRUNK_VERSION}/trunk-aarch64-unknown-linux-gnu.tar.gz /tmp/trunk-arm64.tar.gz
RUN tar -xzf "/tmp/trunk-${TARGETARCH:-amd64}.tar.gz" -C /usr/local/bin trunk \
    && rm /tmp/trunk-*.tar.gz \
    && trunk --version

WORKDIR /src
COPY rust-toolchain.toml ./
# Installs the toolchain and the wasm target that rust-toolchain.toml names.
RUN rustup toolchain install && rustup show active-toolchain
COPY . .

RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/src/target \
    --mount=type=cache,target=/root/.cache/trunk \
    cargo build --release --locked -p pixelplein-server \
    && trunk build --release \
    && scripts/comprimeer.sh dist \
    && mkdir -p /out \
    && cp target/release/pixelplein-server /out/ \
    && cp -r dist /out/dist

FROM debian:bookworm-slim

RUN useradd --system --uid 10001 --home-dir /app --shell /usr/sbin/nologin pixelplein \
    && mkdir -p /data \
    && chown pixelplein /data

COPY --from=build /out/pixelplein-server /app/pixelplein-server
COPY --from=build /out/dist /app/dist

ENV PIXELPLEIN_ADDR=0.0.0.0:8080 \
    PIXELPLEIN_WEB_DIR=/app/dist \
    PIXELPLEIN_DB=sqlite:///data/pixelplein.db \
    RUST_LOG=info

USER pixelplein
WORKDIR /app
VOLUME /data
EXPOSE 8080

HEALTHCHECK --interval=15s --timeout=5s --start-period=10s --retries=3 \
    CMD ["/app/pixelplein-server", "health"]

ENTRYPOINT ["/app/pixelplein-server"]
