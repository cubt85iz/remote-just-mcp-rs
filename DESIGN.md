# Design Document: remote-just-mcp-rs

## 1. System Overview & Goals

`remote-just-mcp-rs` is a Model Context Protocol (MCP) server that acts as a secure bridge between an AI agent and a remote development environment. It leverages the `just` command runner to expose remote tasks (recipes) as executable tools for the agent.

### Mental Model

Think of this server as a **translator**. An AI agent speaks "JSON-RPC". The remote machine speaks "Shell/Just". This server sits in the middle: it receives a JSON request, validates the user's identity, sanitizes the requested command to ensure it's safe, and then executes it via SSH.

### Core Goals

- **Task Abstraction**: Transform arbitrary `just` recipes into structured MCP tools.
- **Security**: Prevent command injection via strict argument tokenization and escaping.
- **Simplicity**: Minimize local state; the "source of truth" for available tools is the remote `justfile`.

---

## 2. High-Level Architecture & Data Flow

The system follows a layered architecture. Because this is an asynchronous web server, it uses a "thread-per-request" model managed by the `tokio` runtime.

```mermaid
sequenceDiagram
    participant Agent as MCP Agent (Client)
    participant API as Axum Handler (main.rs)
    participant Auth as Auth Middleware (auth.rs)
    participant SSH as SSH Client (ssh.rs / traits.rs)
    participant Remote as Remote Host (just)

    Agent->>API: POST /mcp/call_tool (JSON-RPC)
    API->>Auth: Validate X-MCP-API-Key
    Auth-->>API: Authorized
    API->>SSH: run_recipe(name, args)
    SSH->>SSH: build_run_command (Sanitize & Escape)
    SSH->>Remote: SSH Exec: just --command-dir ...
    Remote-->>SSH: stdout / stderr
    SSH-->>API: Result<String, SshError>
    API-->>Agent: JSON-RPC Response (stdout)
```

### The Lifecycle of a Request

1. **Ingress**: An HTTP POST request arrives. The `auth.rs` middleware intercepts it to verify the `X-MCP-API-Key`.
2. **Translation**: The `main.rs` handler parses the JSON body into a `McpRequest` struct.
3. **Sanitization**: The `ssh.rs` module takes the raw string arguments, splits them into individual tokens, and applies shell-escaping to every single token. This prevents an attacker from passing `; rm -rf /` as an argument.
4. **Execution**: The sanitized command is sent over an SSH channel.
5. **Egress**: The output is wrapped in a `McpResponse` and sent back as JSON.

---

## 3. Understanding the Rust Patterns Used

If you are coming from languages like Python, Java, or Go, several patterns in this codebase may look unfamiliar. These are intentional design choices to ensure performance and safety.

### Ownership & Shared State (`Arc`)

In Rust, there is no Garbage Collector (GC). To avoid expensive copies of configuration or database connections, we use `Arc` (Atomic Reference Counter).

- In `src/main.rs`, you will see `Arc<AppState>`. This allows multiple threads to safely hold a pointer to the same data in memory without fear of one thread deleting it while another is using it.

### Interfaces via Traits (`traits.rs`)

Rust uses **Traits** instead of traditional Class Inheritance.

- The `SshClientTrait` defines *what* an SSH client can do (e.g., `run_recipe`) without specifying *how* it does it.
- This is crucial for testing. In `src/main.rs_tests`, we don't actually connect to a real server; we inject a `MockSshClient` that implements this trait.

### Error Handling (`Result<T, E>`)

We do not use "Exceptions" that can be thrown and caught anywhere. Instead, we use the `Result` type.

- A function returns either `Ok(Value)` or `Err(Error)`.
- The compiler **forces** you to acknowledge the error case. You cannot access the `Value` without first checking if the result was an `Err`. This eliminates the "Null Pointer Exception" or "Unhandled Exception" class of bugs.

### The `Option<T>` Pattern

To avoid the "Billion Dollar Mistake" (null references), we use `Option<T>`. If a value might be missing (like a tool's input schema), it is wrapped in `Some(value)` or `None`. You must explicitly handle the `None` case.

### Async vs. Sync (The `spawn_blocking` Bridge)

The `ssh2` crate used here is **synchronous** (it blocks the thread it is running on). However, our web server is **asynchronous** (it needs threads to remain free to handle other requests).

- To prevent the SSH work from "freezing" the web server, we use `tokio::task::spawn_blocking` in `src/traits.rs`. This offloads the heavy, blocking SSH work to a separate pool of threads dedicated to long-running tasks.

---

## 4. Module Boundaries & Responsibilities

| Module | Responsibility | Safety Note |
| :--- | :--- | :--- |
| `main.rs` | Server entry, routing, and request orchestration. | Orchestrates the flow between Auth and SSH. |
| `auth.rs` | API Key authentication and extraction. | Uses constant-time comparison to prevent timing attacks. |
| `mcp.rs` | JSON-RPC domain models. | Uses `serde` for high-performance serialization. |
| `ssh.rs` | SSH session management and command building. | **Critical**: Performs all shell-escaping/sanitization. |
| `traits.rs` | Abstraction for SSH operations. | Enables dependency injection for unit testing. |
| `config.rs` | Environment-based configuration. | Loads sensitive data from environment variables. |

---

## 5. Key Abstractions

### `AppState`

The "Global Context" of the application. It is initialized in `main.rs` and passed to every HTTP handler. It contains the read-only `Config` and the `SshClient`.

### `SshClientTrait`

The primary abstraction for all remote interactions. If you want to add a new way to run commands (e.g., via a local process instead of SSH), you would implement this trait.

### `Serde`

You will see `#[derive(Serialize, Deserialize)]` on many structs. This is the `serde` crate, which automatically generates the code to convert Rust objects to JSON and vice-versa.

---

## 6. System Invariants & Failure Modes

### Critical Invariants

1. **No Injection**: No raw string from a user should ever reach the shell. Everything must pass through `build_run_command` in `ssh.rs`.
2. **Auth Everywhere**: No endpoint is accessible without a valid `X-MCP-API-Key`.
3. **Prefixing**: All tools must start with `just_`.

### Failure Modes

- **SSH Timeout/Failure**: The system returns a `500 Internal Server Error`.
- **Invalid Command Syntax**: If a user provides arguments that cannot be parsed into shell tokens, the system returns a `400 Bad Request`.
- **Remote Command Failure**: If the `just` command itself fails on the remote host, the error message from the remote host is captured and returned to the agent via the MCP error field.

---

## 7. Where to Make Common Changes

| Task | Target Path | Pro-Tip for Rust Beginners |
| :--- | :--- | :--- |
| **Add a new MCP method** | `src/main.rs` | If you get a "borrow checker" error, you might need to `.clone()` your state. |
| **Change Auth Logic** | `src/auth.rs` | Ensure you implement `FromRequestParts` for your new type. |
| **Add SSH capability** | `src/ssh.rs` | Remember to update the `SshClientTrait` in `src/traits.rs` as well. |
| **Modify JSON-RPC Schema** | `src/mcp.rs` | Use `#[serde(skip_serializing_if = "...")]` to keep JSON payloads clean. |

## 8. Trade-offs & Technical Debt

- **Sync-over-Async**: We use `spawn_blocking` to wrap the synchronous `ssh2` crate. While this is safe and efficient for the expected load, it adds a layer of complexity in error mapping.
- **Tightly Coupled to `just`**: The server's primary value is its deep integration with `just`. Changing the task runner would require a significant rewrite of `ssh.rs`.
- **[Needs confirmation]**: The current architecture assumes a single remote host per server instance. Supporting multiple remote hosts would require moving `ssh_client` from `AppState` into a connection pool or a registry.
