# skillsarena: the arena (web app, API and run queue) in one container.
#
#   docker build -f docker/Dockerfile -t skillsarena .
#   docker run -p 127.0.0.1:8490:8490 -v skillsarena:/data skillsarena
#   open http://localhost:8490
#
# That's solo mode: one person, no login. In a container skillsarena listens on
# 0.0.0.0, so publish the port on 127.0.0.1 as above, or switch to connected
# mode (SKILLSARENA_AUTH_MODE=connected; see docker/docker-compose.yml and
# docs/self-hosting.md) before anyone else can reach it.
#
# The build needs the network: npm packages, crates, and the pruf engine, which
# is a git dependency (github.com/agentskillspro/pruf) until it's on crates.io.

# ---------------------------------------------------------------- web app
FROM node:22-bookworm-slim AS ui
WORKDIR /src/frontend
COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY frontend/ ./
# vue-tsc type-checks, then vite writes frontend/dist
RUN npm run build

# ---------------------------------------------------------------- binary
FROM rust:1-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
# The built-in challenge pack and the web app are compiled into the binary.
COPY packs ./packs
COPY --from=ui /src/frontend/dist ./frontend/dist
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p skillsarena --features embedded-ui \
 && cp target/release/skillsarena /usr/local/bin/skillsarena

# ---------------------------------------------------------------- runtime
FROM debian:bookworm-slim

# ca-certificates: model APIs, your SSO provider and AgentSkillsPro over TLS.
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates \
 && rm -rf /var/lib/apt/lists/*

# The docker CLI, for the agent runner's sandbox (SKILLSARENA_SANDBOX=docker).
# It does nothing unless you also give the container a docker socket; see
# docker/docker-compose.agent.yml.
COPY --from=docker:28-cli /usr/local/bin/docker /usr/local/bin/docker

# Numeric UID so Kubernetes runAsNonRoot can verify it.
ARG UID=10001
RUN useradd --uid ${UID} --user-group --home-dir /data --no-create-home --shell /usr/sbin/nologin skillsarena \
 && mkdir -p /data \
 && chown skillsarena:skillsarena /data

COPY --from=build /usr/local/bin/skillsarena /usr/local/bin/skillsarena

USER ${UID}
WORKDIR /data

ENV SKILLSARENA_HOST=0.0.0.0 \
    SKILLSARENA_PORT=8490 \
    SKILLSARENA_DATA_DIR=/data

# Database (SQLite by default) and published skill bundles.
VOLUME ["/data"]
EXPOSE 8490

# No curl in the slim image: bash's /dev/tcp is enough for a GET /healthz.
HEALTHCHECK --interval=30s --timeout=5s --start-period=20s --retries=3 \
    CMD bash -c 'exec 3<>/dev/tcp/127.0.0.1/${SKILLSARENA_PORT:-8490} && printf "GET /healthz HTTP/1.0\r\nHost: localhost\r\n\r\n" >&3 && head -n 1 <&3 | grep -q " 200 "'

ENTRYPOINT ["skillsarena"]
CMD ["serve"]
