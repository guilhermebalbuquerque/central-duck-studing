# syntax=docker/dockerfile:1

# ==============================================================================
# Stage 1: Builder (compila apenas crates/server + crates/shared)
# ==============================================================================
FROM rust:1-slim-bookworm AS builder

WORKDIR /app

# pkg-config pode ser usado por build scripts de dependencias transitivas.
# A imagem rust:1-slim-bookworm ja inclui gcc e libc6-dev necessarios para `ring`.
RUN apt-get update \
    && apt-get install -y --no-install-recommends pkg-config \
    && rm -rf /var/lib/apt/lists/*

# Copia apenas manifestos primeiro para aproveitar o cache de camadas do Docker.
# Cria um stub minimo para crates/desktop para que o workspace Cargo seja valido
# sem baixar/compilar dependencias graficas (iced/wgpu) no build da API.
COPY Cargo.toml Cargo.lock* ./
COPY crates/shared/Cargo.toml crates/shared/Cargo.toml
COPY crates/server/Cargo.toml crates/server/Cargo.toml

RUN mkdir -p crates/shared/src crates/server/src crates/desktop/src \
    && printf 'pub fn _stub() {}\n' > crates/shared/src/lib.rs \
    && printf 'fn main() {}\n' > crates/server/src/main.rs \
    && printf '[package]\nname = "desktop"\nversion.workspace = true\nedition.workspace = true\n' > crates/desktop/Cargo.toml \
    && printf 'fn main() {}\n' > crates/desktop/src/main.rs

# Pre-compila dependencias externas em camada cacheada.
RUN cargo build --release -p server

# Remove artefatos stub e copia o codigo real + migrations (embutidas via sqlx::migrate!).
RUN rm -rf crates/shared/src crates/server/src \
    target/release/server \
    target/release/deps/server* \
    target/release/deps/libshared* \
    target/release/.fingerprint/server-* \
    target/release/.fingerprint/shared-*

COPY crates/shared/src crates/shared/src
COPY crates/server/src crates/server/src
COPY crates/server/migrations crates/server/migrations

RUN touch crates/shared/src/lib.rs crates/server/src/main.rs \
    && cargo build --release -p server --bin server

# ==============================================================================
# Stage 2: Runtime minimo e nao-root
# ==============================================================================
FROM debian:bookworm-slim AS runtime

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --system --gid 10001 appuser \
    && useradd --system --uid 10001 --gid appuser --home-dir /nonexistent --shell /usr/sbin/nologin appuser

COPY --from=builder --chown=appuser:appuser /app/target/release/server /usr/local/bin/server

USER appuser

# Em producao no Render, a variavel PORT e injetada automaticamente pela plataforma
# e tem prioridade sobre SERVER_PORT (fallback local 8080).
ENV SERVER_HOST=0.0.0.0 \
    SERVER_PORT=8080 \
    RUST_LOG=info,server=info

EXPOSE 8080

CMD ["/usr/local/bin/server"]
