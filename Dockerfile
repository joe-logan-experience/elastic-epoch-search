# ---------- Build stage ----------
FROM rust:1.89-bookworm AS builder
WORKDIR /app
# Cache layers first
COPY Cargo.toml Cargo.lock* ./
# Create a dummy src to build deps
RUN mkdir -p src && echo "fn main() {println!(\"build deps\");}" > src/main.rs
RUN cargo build --release && rm -rf target/release/deps/tantivystore*
# Now copy real sources
COPY src ./src
COPY migrations ./migrations
RUN cargo build --release

# ---------- Runtime stage ----------
FROM gcr.io/distroless/cc-debian12
WORKDIR /app
COPY --from=builder /app/target/release/tantivystore /app/tantivystore
COPY migrations /app/migrations
# (optional) run as non-root; if you hit volume perms later, remove this line
USER 65532:65532
ENV RUST_LOG=info
ENTRYPOINT ["/app/tantivystore"]
