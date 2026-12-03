# Use the latest Fedora base image to match your host OS
FROM fedora:latest

# Place rustup and cargo in /usr/local so all users in toolbox can access them
ENV RUSTUP_HOME=/usr/local/rustup \
    CARGO_HOME=/usr/local/cargo \
    PATH="/usr/local/cargo/bin:${PATH}"
    
# Install system dependencies
RUN dnf install -y \
    gcc \
    pkgconf-pkg-config \
    openssl-devel \
    libssh2-devel \
    musl-devel \
    musl-gcc \
    make \
    perl \
    perl-FindBin \
    perl-IPC-Cmd \
    git \
    openssh-clients \
    && dnf clean all

# Install Rust via rustup
RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --no-modify-path

# Install specific Rust components required by your AGENTS.md
RUN /usr/local/cargo/bin/rustup component add clippy rustfmt llvm-tools-preview
RUN /usr/local/cargo/bin/cargo install cargo-llvm-cov --locked

# Install target for static builds
RUN /usr/local/cargo/bin/rustup target add x86_64-unknown-linux-musl

# Unset CARGO_HOME so runtime cargo defaults to ~/.cargo.
ENV CARGO_HOME=

# Install the latest version of the just command runner
RUN curl --proto '=https' --tlsv1.2 -sSf https://just.systems/install.sh | bash -s -- --to /usr/local/bin

# Default command is a bash shell, perfect for an interactive toolbox
CMD ["/bin/bash"]