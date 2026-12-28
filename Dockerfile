# Keep the toolchain in step with rust-toolchain.toml.
# Build stage
FROM rust:1.99.1-trixie AS builder

WORKDIR /app

# Compile the dependencies in their own layer, cached until the manifests change.
COPY rust-toolchain.toml Cargo.toml Cargo.lock build.rs ./
RUN mkdir src \
    && echo 'fn main() {}' > src/main.rs \
    && touch src/lib.rs \
    && cargo build --release --locked \
    && rm -rf src

COPY . .
# Make the real sources newer than the placeholders.
RUN touch src/main.rs src/lib.rs && cargo build --release --locked

# Production stage (same Debian release as the builder, for a matching glibc)
FROM debian:trixie-slim

WORKDIR /app

RUN groupadd --system appgroup && useradd --system --gid appgroup appuser

COPY --from=builder /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/
COPY --from=builder /app/target/release/cugrader-api /app/cugrader-api

USER appuser

EXPOSE 8080

HEALTHCHECK --interval=10s --timeout=3s --start-period=5s --retries=3 \
  CMD ["/app/cugrader-api", "healthcheck"]

ENTRYPOINT ["/app/cugrader-api"]
