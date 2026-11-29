# Default recipe: lists all available commands
default:
    @just --list

# Enters the development toolbox for building the project in Fedora Silverblue.
enter-toolbox:
  #!/usr/bin/env bash

  # Exit immediately if a command exits with a non-zero status.
  set -euo pipefail

  # Configuration - These can be overridden by environment variables
  IMAGE_NAME="remote-just-mcp-rs-toolbox"
  CONTAINER_NAME="remote-just-mcp-rs-toolbox"

  echo "🔍 Checking for development toolbox image: ${IMAGE_NAME}..."

  # 1. Check if the image exists in Podman
  if ! podman image inspect "${IMAGE_NAME}" > /dev/null 2>&1; then
      echo "⚠️  Image '${IMAGE_NAME}' not found."
      echo "🚀 Building toolbox image from Containerfile..."
      
      if ! podman build -f toolbox.containerfile -t "${IMAGE_NAME}" .; then
          echo "❌ Error: Failed to build toolbox image." >&2
          exit 1
      fi
      echo "✅ Image built successfully."
  else
      echo "✅ Image '${IMAGE_NAME}' is ready."
  fi

  # 2. Ensure the CONTAINER exists
  # We use podman ps with a filter to check for the exact container name.
  # The regex ^/${CONTAINER_NAME}$ ensures we do not match 'my-rust-dev-2' etc.
  if [ -z "$(podman ps -a -q -f name=^/${CONTAINER_NAME}$)" ]; then
      echo "⚠️  Container '${CONTAINER_NAME}' does not exist."
      echo "🚀 Creating container '${CONTAINER_NAME}' using image '${IMAGE_NAME}'..."
      
      if ! toolbox create --image "${IMAGE_NAME}" "${CONTAINER_NAME}"; then
          echo "❌ Error: Failed to create toolbox container." >&2
          exit 1
      fi
      echo "✅ Container created successfully."
  else
      echo "✅ Container '${CONTAINER_NAME}' is ready."
  fi

  # 3. Enter the toolbox
  # Note: 'toolbox enter' will automatically create the container if it does not exist,
  # provided the image is already present.
  echo "🛠️  Entering toolbox: ${CONTAINER_NAME}..."
  exec toolbox enter "${CONTAINER_NAME}"

# Build the project in debug mode
build:
    cargo build

# Build a container image for the project
build-image target="remote-just-mcp-rs:latest":
    @podman build -t {{ target }} -f Containerfile . 

# Build the project in release mode
build-release:
    cargo build --release

# Build a static MUSL binary for distribution
# Note: Requires `rustup target add x86_64-unknown-linux-musl`
build-static:
    cargo build --release --target x86_64-unknown-linux-musl

# Run all tests in the workspace
test:
    @cargo llvm-cov clean --workspace
    @cargo llvm-cov --workspace

# Run clippy linting (fails on warnings)
lint:
    cargo clippy --workspace --all-targets -- -D warnings

# Format the code using rustfmt
fmt:
    cargo fmt --all

# Run all quality checks: formatting, linting, and testing
check: fmt lint test

# Remove all build artifacts
clean:
    cargo clean

# Help command to see documentation for recipes
help:
    @just --list
