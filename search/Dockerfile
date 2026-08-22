# syntax=docker/dockerfile:1

# --- builder ---------------------------------------------------------------
FROM rust:1-slim AS builder
ARG TARGETARCH
WORKDIR /app

# Resolve o target musl correto pra arquitetura de build (amd64/arm64) —
# mesmo padrão usado em rust-mars-rover e rust-nasa-logs.
RUN case "$TARGETARCH" in \
      amd64) echo x86_64-unknown-linux-musl > /rust_target.txt ;; \
      arm64) echo aarch64-unknown-linux-musl > /rust_target.txt ;; \
      *) echo "arquitetura não suportada: $TARGETARCH" >&2; exit 1 ;; \
    esac \
    && rustup target add "$(cat /rust_target.txt)" \
    && apt-get update \
    && apt-get install -y --no-install-recommends musl-tools protobuf-compiler \
    && rm -rf /var/lib/apt/lists/*

# Workspace inteiro necessário para resolver o Cargo.toml raiz — mesmo
# motivo do embedder/Dockerfile (ver docs/trade-offs.md).
COPY . .
RUN cargo build --release -p search --target "$(cat /rust_target.txt)" \
    && cp "target/$(cat /rust_target.txt)/release/search" /app/search-bin

# --- runtime -----------------------------------------------------------
# `search` não tem nenhuma dependência nativa (sem ort/onnxruntime) —
# binário estático musl, scratch é suficiente.
FROM scratch
COPY --from=builder /app/search-bin /search
ENTRYPOINT ["/search"]
