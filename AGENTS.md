# Agent Instructions: remote-just-mcp-rs

This document defines the standards and procedures for contributing to the `remote-just-mcp-rs` repository.

## Commands

For convenience, use the provided `justfile` to manage development tasks. All commands must pass with zero warnings before a change is considered complete.

- **Build**: `just build` (Wraps `cargo build`)
- **Release Build**: `just build-release` (Wraps `cargo build --release`)
- **Static Build**: `just build-static` (Builds a MUSL binary for distribution. Requires `rustup target add x86_64-unknown-linux-musl`)
- **Test**: `just test` (Wraps `cargo test --workspace`)
- **Linting**: `just lint` (Wraps `cargo clippy --workspace --all-targets -- -D warnings`)
- **Formatting**: `just fmt` (Wraps `cargo fmt --all`)
- **Full Check**: `just check` (Runs `fmt`, `lint`, and `test` in sequence)

## Code Quality

To maintain the high-performance and memory-safe standards of this MCP server:

- **Formatting**: MUST use `rustfmt`. Run `just fmt` before any commit.
- **Linting**: MUST pass `cargo clippy --workspace --all-targets -- -D warnings`. Run `just lint` to verify.
- **Compilation**: MUST compile with no errors: `cargo build --workspace` must succeed.
- **Type System**:
  - Leverage Rust's type system: use newtypes for domain-specific identifiers.
  - Prefer `Option<T>` over sentinel values (e.g., in `src/mcp.rs` for `params` or `arguments`).
  - Use `thiserror` for defining custom error types.

- **Error Handling**:
  - NEVER use `.unwrap()` in library code.
  - Use `.expect("descriptive message")` only for invariant violations where failure implies a fundamental logic error.
- **Pattern Matching**: Prefer exhaustive `match` statements; avoid wildcard (`_`) arms unless the type is intentionally open-ended and the logic requires it.
- **API Design**: Avoid using `bool` parameters in new APIs. Instead, use enums, named methods, or newtypes to improve readability and prevent parameter swapping errors.

## Testing

- **Unit Testing**: MUST write unit tests for all new public functions and types.
- **Structure**: Use the built-in `#[test]` attribute and place tests within `#[cfg(test)]` modules.
- **Pattern**: Follow the **Arrange-Act-Assert** pattern for all tests.
- **Mocking**: Mock external dependencies (such as SSH connections or filesystem access) to ensure tests are deterministic and fast.
- **Validation**: Run `just test` and ensure all tests pass before reporting a change as complete.

## Security

As this server handles remote execution and API keys (see `src/auth.rs`), security is paramount:

- **Secret Management**: NEVER store secrets, API keys (like `mcp_api_key`), or passwords in source code.
- **Configuration**: Use environment variables (via `std::env` or `dotenvy`) for all sensitive configuration.
- **Git Hygiene**: Ensure `.env` is included in `.gitignore`.
- **Logging**: NEVER log sensitive information, such as the `X-MCP-API-Key` header or SSH private keys.
- **Data Protection**: Use the `secrecy` crate for sensitive data types to prevent accidental exposure in debug logs or memory dumps.
- **Dependency Management**: Audit dependencies for known vulnerabilities before adding new ones to `Cargo.toml`.

## Boundaries

- **Destructive Actions**: Never run destructive commands (e.g., `rm -rf`, `git push --force`) without explicit human confirmation.
- **Dependencies**: Do not add new workspace dependencies without checking the root `Cargo.toml` to ensure compatibility and prevent bloat.
- **Generated Code**: Do not edit generated code; edit the source and regenerate as necessary.
