# remote-just-mcp-rs

A high-performance, memory-safe Model Context Protocol (MCP) server written in Rust. This server allows AI agents to dynamically discover and execute `justfile` recipes on a remote host via SSH.

Instead of hardcoding capabilities, this server introspects the target machine's `just` installation and exposes every public recipe as a unique MCP tool.

## 🚀 Features

* **Dynamic Tool Discovery**: Automatically converts `just --list` recipes into MCP tools. If you update your `justfile`, the agent sees the new tools immediately.
* **High Performance**: Built with Rust and `axum` for minimal latency and extremely low resource overhead.
* **Secure Authentication**: Protects remote execution via a mandatory `X-MCP-API-Key` header.
* **Containerized**: Production-ready `Containerfile` using multi-stage builds for tiny, secure images.
* **Flexible Connectivity**: Supports custom SSH ports and robust error reporting.

---

## 📋 Prerequisites

1. **Target Machine**: Must have `just` installed and an SSH server running.
2. **Authentication**: An SSH private key with access to the target machine.
3. **Deployment**: [Podman](https://podman.io/) or [Docker](https://www.docker.com/).
4. **Local Dev**: [Just](https://github.com/casey/just) (recommended).

---

## ⚙️ Configuration

The server is configured via environment variables.

| Variable | Description | Default |
| :--- | :--- | :--- |
| `SSH_HOST` | IP address or hostname of the remote server | *Required* |
| `SSH_USER` | SSH username for the remote server | *Required* |
| `SSH_KEY_PATH` | Absolute path to the private SSH key | *Required* |
| `SSH_PORT` | SSH service port | `22` |
| `MCP_API_KEY` | The secret key the AI Agent must provide | *Required* |
| `PORT` | The port the MCP server listens on | `8000` |

---

## 🛠️ Quick Start

### Option 1: Using Podman/Docker (Recommended)

1. **Build the image**:

   ```bash
   podman build -t remote-just-mcp .
   ```

2. **Run the container**:
   Note: We mount the SSH key as a read-only volume so the container can access it.

   ```bash
   podman run -p 8000:8000 \
     -e SSH_HOST="192.168.1.50" \
     -e SSH_USER="homelab" \
     -e SSH_KEY_PATH="/root/.ssh/id_rsa" \
     -e MCP_API_KEY="super-secret-token" \
     -v ~/.ssh/id_rsa:/root/.ssh/id_rsa:ro \
     remote-just-mcp
   ```

### Option 2: Native Development (Using `just`)

1. **Build and Run**:

   ```bash
   # Build the release binary
   just build-release

   # Run the binary
   ./target/release/remote-just-mcp-rs
   ```

2. **Development Workflow**:

   ```bash
   just test          # Run all tests
   just lint         # Run clippy
   just fmt          # Format code
   just check        # Run fmt, lint, and test in sequence
   ```

#### 💡 Pro Tip: Static Deployment

If you want to deploy a single, portable binary that doesn't require any dependencies on the target machine, use the MUSL build:

```bash
just build-static
# Your portable binary is in target/x86_64-unknown-linux-musl/release/
```

---

## 🤖 Agent Integration

To connect an AI agent to this server, configure the agent to use the SSE (Server-Sent Events) transport pointing to your server's URL, ensuring the following header is included in all requests:

`X-MCP-API-Key: <your_configured_api_key>`

### Example Tool Call

If your remote `justfile` contains a recipe named `deploy`, the agent will see a tool named `just_deploy` and can call it:

**Request:**

```json
{
  "method": "call_tool",
  "params": {
    "name": "just_deploy",
    "arguments": {
      "args": "--production"
    }
  }
}
```

---

## 🔒 Security Best Practices

**This tool allows remote code execution. Use extreme caution.**

1. **Principle of Least Privilege (PoLP)**: Create a dedicated SSH user on the target machine that only has permission to run specific commands or access specific directories.
2. **Key Restrictions**: Use an SSH key that is restricted via `authorized_keys` (e.g., using `command="just ..."` restrictions if possible).
3. **Network Isolation**: Run the MCP server within a private network/VPC. Do not expose port `8000` directly to the public internet.
4. **API Key Rotation**: Treat your `MCP_API_KEY` like a root password. Rotate it regularly.

---

## 🏗️ Architecture

* **Runtime**: `Tokio` (Async runtime)
* **Web Framework**: `Axum` (High-performance web routing)
* **SSH Protocol**: `ssh2` (Rust bindings for libssh2)
* **Serialization**: `Serde` (JSON-RPC 2.0 compliant)
