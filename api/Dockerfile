# Build stage
FROM rust:1.88-bookworm AS builder

# The API shares its transaction builder with the CLI, so the repository root
# must be the Docker build context:
#   docker build -t btcx_api -f api/Dockerfile .
WORKDIR /app

COPY api/Cargo.toml api/Cargo.lock ./api/
COPY cli/src/lib/Cargo.toml ./cli/src/lib/

COPY api/src ./api/src
COPY cli/src/lib/lib.rs cli/src/lib/create_tx.rs cli/src/lib/error.rs \
     cli/src/lib/transaction_builder.rs cli/src/lib/types.rs ./cli/src/lib/

WORKDIR /app/api
RUN cargo build --release

# Runtime stage
FROM debian:bookworm-slim

WORKDIR /app

COPY --from=builder /app/api/target/release/btcx_api /app/btcx_api

EXPOSE 8081

CMD ["/app/btcx_api"]
