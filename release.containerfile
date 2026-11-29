# --- Production Runtime Only ---
FROM alpine:latest

# Install ONLY the runtime-essential dependencies
RUN apk add --no-cache ca-certificates openssh-client

WORKDIR /app

# The 'dist' folder is provided by the GitHub Actions 'download-artifact' step
COPY dist/remote-just-mcp-rs-linux-static /usr/local/bin/remote-just-mcp-rs

ENV PORT=8000
EXPOSE 8000

ENTRYPOINT ["/usr/local/bin/remote-just-mcp-rs"]