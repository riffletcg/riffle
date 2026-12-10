# The codespace's image: Ubuntu with the dev container tools, and uv from Astral's image. Both are
# named by tag, since pinning them by digest needs a pull; Renovate pins them on its first run.
FROM mcr.microsoft.com/devcontainers/base:ubuntu-24.04
COPY --from=ghcr.io/astral-sh/uv:0.13.13 /uv /uvx /usr/local/bin/

# The workspace and uv's cache are on different file systems, where uv can't hard-link.
ENV UV_LINK_MODE=copy
