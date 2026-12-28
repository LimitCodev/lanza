# CI on this machine: a clean Debian with the official stable Rust, the same packages as .github/workflows/ci.yml,
# and cargo-deny. lab/ci.sh runs scripts/check.sh in it on a copy of the working tree.
FROM docker.io/library/rust:1-slim-bookworm
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
        xvfb xdotool imagemagick libx11-dev libxdamage-dev libxtst-dev shellcheck strace python3-gi gir1.2-glib-2.0 \
        gcc libc6-dev git ca-certificates sway cage wtype grim foot libxkbcommon-dev libxkbcommon-tools \
    && rm -rf /var/lib/apt/lists/*
RUN rustup component add clippy rustfmt && cargo install --locked cargo-deny && rm -rf /usr/local/cargo/registry
WORKDIR /work
