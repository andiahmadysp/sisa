# syntax=docker/dockerfile:1.7
FROM rust:1.95-bookworm AS builder
WORKDIR /app

COPY Cargo.toml Cargo.lock ./
COPY core ./core
COPY server ./server
COPY docs/category_seed.csv ./docs/category_seed.csv

RUN cargo build --release --locked -p sisa_server

FROM debian:bookworm-slim AS runtime
RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates curl sqlite3 \
    && rm -rf /var/lib/apt/lists/* \
    && useradd -m -u 10001 sisa

WORKDIR /app
RUN mkdir -p /data && chown -R sisa:sisa /data
COPY --from=builder /app/target/release/sisa_server /usr/local/bin/sisa_server

USER sisa
ENV DATABASE_URL=sqlite:///data/sisa.db
ENV BIND_ADDR=0.0.0.0:8080
EXPOSE 8080

HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
  CMD curl -fsS http://127.0.0.1:8080/health || exit 1

CMD ["sisa_server", "serve"]
