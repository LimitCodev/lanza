# A machine with traps whose right answers are known: what agents are asked about in run.py. Every program put here is
# harmless and prints its version at most.
FROM docker.io/library/debian:bookworm
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl git jq less python3-minimal ripgrep sudo \
    && apt-get install -y --download-only --no-install-recommends tree && mkdir -p /opt/stage \
    && mv /var/cache/apt/archives/tree_*.deb /opt/stage/tree.deb && rm -rf /var/lib/apt/lists/* \
    && useradd -m -s /bin/bash dev
COPY world.sh /opt/stage/world.sh
COPY lsinstalled /opt/stage/lsinstalled
RUN bash /opt/stage/world.sh before
