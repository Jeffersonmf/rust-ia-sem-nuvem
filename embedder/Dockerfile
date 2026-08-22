# syntax=docker/dockerfile:1

# --- builder ---------------------------------------------------------------
# Fixado em bookworm (Debian 12): precisa bater com a versão do glibc da
# imagem runtime (`distroless/cc-debian12`) — `rust:1-slim` "solto" já
# mudou de base (trixie/Debian 13) e produz binários que pedem uma GLIBC
# mais nova do que o distroless-12 tem, quebrando em runtime com
# "GLIBC_2.38 not found". Ver docs/trade-offs.md.
FROM rust:1-slim-bookworm AS builder
WORKDIR /app

# protobuf-compiler: exigido pelo build.rs do crate `proto` (tonic-build).
# ca-certificates: o build script do `ort` baixa o onnxruntime (estático)
# via HTTPS durante a compilação.
# build-essential + perl: compilam o OpenSSL vendorizado (feature
# "vendored" no Cargo.toml) a partir do source — evita depender de
# libssl-dev/pkg-config do sistema (ver docs/trade-offs.md).
RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        protobuf-compiler ca-certificates build-essential perl \
    && rm -rf /var/lib/apt/lists/*

# Workspace inteiro é necessário para resolver o Cargo.toml raiz, mesmo
# construindo só o binário `embedder` — sem camada de cache de
# dependências separada aqui (ver docs/trade-offs.md: o build.rs do
# `proto` precisa dos .proto reais presentes, o que torna o truque usual
# de "dummy source" mais complexo do que o ganho justificaria neste
# workspace de 3 crates).
COPY . .
RUN cargo build --release -p embedder \
    && cp target/release/embedder /app/embedder-bin

# --- runtime -----------------------------------------------------------
# onnxruntime é linkado ESTATICAMENTE no binário pelo `ort` (confirmado:
# `cargo:rustc-link-lib=static=onnxruntime` no log de build) — mas o C++
# runtime (libstdc++/libgcc) continua sendo dependência dinâmica do
# sistema. `scratch` não serve aqui (diferente de mars-rover/nasa-logs);
# `distroless/cc` traz exatamente isso, sem shell, sem gerenciador de
# pacotes, superfície de ataque mínima.
FROM gcr.io/distroless/cc-debian12
COPY --from=builder /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/ca-certificates.crt
COPY --from=builder /app/embedder-bin /embedder
ENTRYPOINT ["/embedder"]
