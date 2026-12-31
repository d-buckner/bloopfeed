# SPDX-License-Identifier: AGPL-3.0-only

FROM node:22-bookworm-slim AS web
WORKDIR /build/web
COPY web/package.json web/package-lock.json ./
RUN npm ci
COPY web/ ./
RUN npm run build

FROM rust:1-bookworm AS rust
WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
RUN cargo build --release --locked -p bloopfeed-server --bin bloopfeed

FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ffmpeg ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && mkdir -p /data /app/web

WORKDIR /app
COPY --from=rust /build/target/release/bloopfeed /app/bloopfeed
COPY --from=web /build/web/build /app/web/build

ENV BLOOPFEED_BIND=0.0.0.0:8080 \
    BLOOPFEED_DATA_DIR=/data \
    BLOOPFEED_WEB_DIR=/app/web/build

VOLUME ["/data"]
EXPOSE 8080
ENTRYPOINT ["/app/bloopfeed"]
CMD ["serve"]
