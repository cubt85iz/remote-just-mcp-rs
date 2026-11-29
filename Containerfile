# --- Stage 1: Build ---
FROM rust:1-alpine AS builder

# Install build dependencies for libssh2 and openssl
RUN apk add --no-cache musl-dev openssl-dev pkgconfig libssh2-dev openssl-libs-static zlib-static

WORKDIR /app
COPY . .
RUN cargo build --release

# --- Stage 2: Runtime ---
FROM alpine:latest

# Install runtime dependencies
RUN apk add --no-cache libssh2 openssl ca-certificates openssh-client

WORKDIR /app

# Copy only the compiled binary from the builder
COPY --from=builder /app/target/release/remote-just-mcp-rs .

# Set environment variables (can be overridden at runtime)
ENV PORT=8000

EXPOSE 8000

CMD ["./remote-just-mcp-rs"]