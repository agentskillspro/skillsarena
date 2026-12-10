# Self-hosting

skillsarena is one binary (or one container) with SQLite built in. This page
covers running it for a team: sign-in through your SSO, your own models,
the sandboxed agent runner, Postgres, backups and upgrades.

For one person on a laptop you need none of it:

```sh
npx @agentskillspro/skillsarena serve      # http://127.0.0.1:8490, no login
```

## Pick a shape

| You want | Run |
|---|---|
| Just you, on your laptop | `skillsarena serve` (solo mode: no login, localhost only) |
| Your team or company, with your SSO | Docker Compose in connected mode (below) |
| Fully on-prem, nothing leaves your network | Connected mode with `SKILLSARENA_AUTH_PROVIDERS=oidc`, an internal IdP, and a local model through `openai-compatible/…` |

## Docker Compose

`docker/docker-compose.yml` runs connected mode: everyone signs in.

```sh
git clone https://github.com/agentskillspro/skillsarena.git
cd skillsarena/docker
cp ../.env.example .env
```

Edit `.env`. The minimum:

```sh
SKILLSARENA_PUBLIC_URL=https://arena.example.com   # the address people open
SKILLSARENA_ADMIN_EMAILS=you@example.com
SKILLSARENA_LLM=anthropic/claude-opus-5-5           # the model skills run on
ANTHROPIC_API_KEY=sk-ant-...
# Company SSO (see "Company SSO" below)
SKILLSARENA_OIDC_ISSUER=https://example.okta.com
SKILLSARENA_OIDC_CLIENT_ID=...
SKILLSARENA_OIDC_CLIENT_SECRET=...
```

Then:

```sh
docker compose up -d
docker compose logs -f skillsarena
```

Put TLS in front (Caddy, nginx, Traefik, your load balancer) and forward to
port 8490. `SKILLSARENA_PUBLIC_URL` must be the `https://` address people
use: it sets the cookie's security flags, the CSRF origin check and the SSO
redirect URI. Behind a proxy on the same host, publish the port on loopback
only (`127.0.0.1:8490:8490`, commented in the compose file).

If the server refuses to start, its log says exactly which setting is
missing or unsafe.

### Without Compose

```sh
docker run -d --name skillsarena -p 8490:8490 -v skillsarena:/data \
  -e SKILLSARENA_AUTH_MODE=connected \
  -e SKILLSARENA_PUBLIC_URL=https://arena.example.com \
  -e SKILLSARENA_LLM=anthropic/claude-opus-5-5 -e ANTHROPIC_API_KEY \
  ghcr.io/agentskillspro/skillsarena
```

Keep the secret key somewhere stable (a secret manager, or `.env`); don't
generate a new one on every start.

A plain `docker run -p 8490:8490 ghcr.io/agentskillspro/skillsarena` is solo
mode: no login, and everyone who can reach the port is the admin. Use
`-p 127.0.0.1:8490:8490` for that.

### Kubernetes and Podman

The image runs as uid 10001, listens on `0.0.0.0:8490`, keeps its data in
`/data`, and answers `GET /healthz` (process up) and `GET /readyz` (database
reachable) for probes. Use connected mode. Outside Docker (`/.dockerenv`
missing, as under Kubernetes or Podman), solo mode refuses to listen
beyond localhost unless you set `SKILLSARENA_INSECURE_SOLO=1`.

Run **one replica** with a `Recreate` (not rolling) update strategy; see
[One replica](#one-replica).

## Configuration

Every setting is an environment variable `SKILLSARENA_<NAME>`, and also a
key in `skillsarena.toml` (`skillsarena serve --config skillsarena.toml`,
or `SKILLSARENA_CONFIG`). The environment wins over the file. In the file,
the first word is the table: `SKILLSARENA_AUTH_MODE` is `mode` under
`[auth]`, `SKILLSARENA_OIDC_ISSUER` is `issuer` under `[oidc]`,
`SKILLSARENA_PORT` is a top-level `port`. A commented example of every key is
in [`skillsarena.example.toml`](../skillsarena.example.toml).

Secrets are read from the environment only. The server refuses to start if
`[oidc] client_secret` appears in the file, and model API
keys are only ever read from `ANTHROPIC_API_KEY`, `OPENAI_API_KEY` or the
variable named by `SKILLSARENA_LLM_API_KEY_ENV`.

### Server

| Setting | Default | |
|---|---|---|
| `SKILLSARENA_HOST` | `127.0.0.1` (`0.0.0.0` in Docker) | Address to listen on |
| `SKILLSARENA_PORT` | `8490` | |
| `SKILLSARENA_PUBLIC_URL` | | The address people open. Required in connected mode |
| `SKILLSARENA_INSTANCE_NAME` | `skillsarena` | Shown in the web app |
| `SKILLSARENA_DATA_DIR` | `~/.skillsarena/data` (`/data` in Docker) | Database and published skills |
| `SKILLSARENA_DATABASE_URL` | `sqlite://<data dir>/skillsarena.db` | Or `postgres://…` |
| `SKILLSARENA_STORAGE_DIR` | `<data dir>/bundles` | Published skill bundles |
| `SKILLSARENA_LOG` | `skillsarena=info,skillsarena_server=info,tower_http=warn` | Log filter (environment only) |
| `SKILLSARENA_LOG_FORMAT` | text | `json` for one JSON object per line (environment only) |

### Sign-in

| Setting | Default | |
|---|---|---|
| `SKILLSARENA_AUTH_MODE` | `solo` | `solo` (one person, no login) or `connected` |
| `SKILLSARENA_AUTH_PROVIDERS` | `oidc` if an issuer is set, plus `agentskillspro` | Comma-separated: `oidc`, `agentskillspro` |
| `SKILLSARENA_ADMIN_EMAILS` | | These people are admins when they sign in. If empty, the first person to sign in becomes an admin |
| `SKILLSARENA_ALLOWED_EMAIL_DOMAINS` | any | Only these email domains may sign in, through any provider |
| `SKILLSARENA_SESSION_TTL_DAYS` | `30` | Browser sessions |
| `SKILLSARENA_INSECURE_SOLO` | off | Let solo mode listen beyond localhost |
| `SKILLSARENA_TRUST_PROXY` | off | Take client addresses (for rate limits) from `X-Forwarded-For`; only behind a proxy you run |
| `SKILLSARENA_OIDC_ISSUER`, `_CLIENT_ID` | | Company SSO |
| `SKILLSARENA_OIDC_CLIENT_SECRET` | | Environment only |
| `SKILLSARENA_OIDC_SCOPES` | `openid email profile` | |
| `SKILLSARENA_OIDC_BUTTON_LABEL` | `Sign in with SSO` | |
| `SKILLSARENA_OIDC_ALLOW_UNVERIFIED_EMAIL` | off | Accept tokens that say `email_verified: false` |
| `SKILLSARENA_ASP_URL` | `https://api.agentskillspro.com` | |
| `SKILLSARENA_ASP_ALLOWED_WORKSPACES` | any | AgentSkillsPro workspace ids allowed to sign in |

### Models

| Setting | Default | |
|---|---|---|
| `SKILLSARENA_LLM` | | The model skills run on: `anthropic/<model>`, `openai/<model>`, `openai-compatible/<model>`, or `fake/demo` (offline, canned answers) |
| `SKILLSARENA_LLM_BASE_URL` | the provider's | For `openai-compatible`: vLLM, Ollama (`http://localhost:11434/v1`), a corporate gateway |
| `SKILLSARENA_LLM_API_KEY_ENV` | `ANTHROPIC_API_KEY` / `OPENAI_API_KEY` | Read the key from this variable instead |
| `SKILLSARENA_JUDGE` | `SKILLSARENA_LLM` | The model that grades `llm_judge` checks and routing, e.g. `anthropic/claude-haiku-4-5`. Also takes `_BASE_URL` and `_API_KEY_ENV` |

With no model, the arena still starts (browse challenges, write skills,
lint them) and tells you to set one before anyone can play.

### Agent runner

| Setting | Default | |
|---|---|---|
| `SKILLSARENA_AGENT_RUNNER` | `off` | `claude-code` to also run skills in Claude Code |
| `SKILLSARENA_AGENT_MODEL` | Claude Code's default | Claude Code `--model` |
| `SKILLSARENA_SANDBOX` | `docker` | `docker`, `podman`, `bwrap` or `none` |
| `SKILLSARENA_ALLOW_UNSANDBOXED` | off | Connected mode refuses `none` without it |
| `SKILLSARENA_SANDBOX_IMAGE` | `skillsarena-agent:latest` | Built from `docker/Dockerfile.agent` |
| `SKILLSARENA_SANDBOX_NETWORK` | `skillsarena-sandbox` | An internal Docker network |
| `SKILLSARENA_SANDBOX_MEMORY`, `_CPUS`, `_PIDS` | `2g`, `2`, `256` | Per task |
| `SKILLSARENA_SANDBOX_BINARY` | `docker` (`podman` for podman) | |
| `SKILLSARENA_SANDBOX_RO_BINDS` | | bwrap only: extra host paths bound read-only (where node and claude live) |
| `SKILLSARENA_GATEWAY_URL` | `http://skillsarena:<port>` (docker), `http://127.0.0.1:<port>` (bwrap) | How the sandbox reaches this server |

### Challenges, modes and limits

| Setting | Default | |
|---|---|---|
| `SKILLSARENA_CHALLENGE_DIRS` | | Extra packs, colon-separated (a pack folder, or a folder of packs) |
| `SKILLSARENA_DISABLE_BUILTIN_CHALLENGES` | off | Serve only your own packs |
| `SKILLSARENA_MAX_CONCURRENT_RUNS` | `4` | Runs executing at once; the rest wait in the queue |
| `SKILLSARENA_PLAY_SAMPLES` | `1` | Samples per task when someone plays |
| `SKILLSARENA_DAILY_ATTEMPTS` | `5` | Daily: attempts per person per day |
| `SKILLSARENA_LIVE_MINUTES` | `10` | Head-to-head: the match clock |
| `SKILLSARENA_SHOWDOWN_ENABLED` | on | |
| `SKILLSARENA_SHOWDOWN_SAMPLES` | `3` | Showdown: samples per task, per skill |
| `SKILLSARENA_BUDGET_TOKENS_PER_DAY` | no limit | Model tokens per day (UTC) for the whole instance |
| `SKILLSARENA_BUDGET_TOKENS_PER_USER_PER_DAY` | no limit | Per person |

[`crates/skillsarena-server/src/config.rs`](../crates/skillsarena-server/src/config.rs)
is the authoritative list.

## Connected mode

```sh
SKILLSARENA_AUTH_MODE=connected
SKILLSARENA_PUBLIC_URL=https://arena.example.com
```

- Accounts are created the first time someone signs in. Each person gets a
  `@handle` that their published skills live under.
- Admins: everyone in `SKILLSARENA_ADMIN_EMAILS` becomes an admin when they
  sign in. With no admin emails set, the first person to sign in becomes
  the admin. Admins manage users, reload challenges and set up Showdown
  suites (in the web app, or through `/v1/admin/…`).
- `SKILLSARENA_ALLOWED_EMAIL_DOMAINS=example.com` turns everyone else away,
  whichever provider they use. Accounts are matched by email, so the same
  person signing in through SSO and through AgentSkillsPro gets one account.
- Browser sessions are cookies (`__Host-skillsarena_session` over HTTPS),
  stored hashed, valid for `SKILLSARENA_SESSION_TTL_DAYS` and extended while
  in use. State-changing requests from the browser must come from
  `SKILLSARENA_PUBLIC_URL` (CSRF check).
- The CLI signs in with `skillsarena login --url https://arena.example.com`:
  it shows a code, the person approves it at `<PUBLIC_URL>/device` in the
  browser where they're signed in, and the CLI gets an API key (stored
  hashed on the server, and in `~/.skillsarena/credentials.json` with mode
  0600 on their machine). For CI, create a key in the web app and set
  `SKILLSARENA_API_KEY`.
- The auth endpoints are rate limited per client address. Behind a reverse
  proxy, set `SKILLSARENA_TRUST_PROXY=1` so the address comes from the first
  `X-Forwarded-For` hop your proxy sets; without it the proxy's address is used.

### Company SSO (OpenID Connect)

skillsarena uses the authorization code flow with PKCE. Register a web
application in your identity provider with:

- **Redirect URI:** `<PUBLIC_URL>/v1/auth/oidc/callback`, for example
  `https://arena.example.com/v1/auth/oidc/callback`
- **Scopes:** `openid email profile`
- **Grant type:** authorization code

and set:

```sh
SKILLSARENA_OIDC_ISSUER=...
SKILLSARENA_OIDC_CLIENT_ID=...
SKILLSARENA_OIDC_CLIENT_SECRET=...
SKILLSARENA_OIDC_BUTTON_LABEL="Sign in with Okta"
```

The issuer must be `https://` (plain `http://` only for localhost) and must
match the `issuer` in its `/.well-known/openid-configuration`. skillsarena
checks the ID token's signature against the issuer's keys, `iss`, `aud`,
expiry and nonce, and needs an `email` claim. A token that says
`email_verified: false` is refused (set
`SKILLSARENA_OIDC_ALLOW_UNVERIFIED_EMAIL=1` to accept it); a token without
the claim is accepted, since some providers never send it.

**Okta.** Applications, Create App Integration, OIDC, Web Application. Add
the redirect URI under "Sign-in redirect URIs" and assign the people or
groups who may use the arena. Issuer: `https://<your-org>.okta.com` (the org
authorization server), or `https://<your-org>.okta.com/oauth2/default` if
you use a custom authorization server.

**Microsoft Entra ID.** App registrations, New registration, platform
"Web", with the redirect URI. Create a client secret under Certificates &
secrets. Issuer: `https://login.microsoftonline.com/<tenant-id>/v2.0`. Entra
only puts `email` in the token for users with a mailbox or email
attribute: under Token configuration, add the optional claim `email` to the
ID token. To limit sign-in to some people, set "Assignment required" on the
enterprise application and assign them.

**Google Workspace.** Google Cloud console, APIs & Services, Credentials,
Create OAuth client ID, "Web application", with the redirect URI. Set the
OAuth consent screen's user type to **Internal** so only your Workspace can
sign in, and also set `SKILLSARENA_ALLOWED_EMAIL_DOMAINS=example.com`.
Issuer: `https://accounts.google.com`.

**Keycloak, Auth0, others.** Any OpenID Connect provider works. Keycloak's
issuer is `https://<host>/realms/<realm>`; Auth0's is
`https://<tenant>.auth0.com/`.

### Sign in with AgentSkillsPro

People who have an [AgentSkillsPro](https://www.agentskillspro.com) account
can sign in with it: the arena shows a code, they approve it at
console.agentskillspro.com, and the arena asks AgentSkillsPro who approved
it, then revokes the key at once. The arena never keeps an AgentSkillsPro
credential.

It is on by default in connected mode. To limit it to your AgentSkillsPro
workspaces, set `SKILLSARENA_ASP_ALLOWED_WORKSPACES=<workspace id>,…`. To
turn it off (for example, fully on-prem), list only SSO:
`SKILLSARENA_AUTH_PROVIDERS=oidc`.

### Break-glass admin

If nobody can sign in as an admin, run the CLI against the server's own
configuration and database:

```sh
docker compose exec skillsarena skillsarena admin promote you@example.com
docker compose exec skillsarena skillsarena admin create-key you@example.com   # prints an API key once
```

## Models

```sh
SKILLSARENA_LLM=anthropic/claude-opus-5-5          # ANTHROPIC_API_KEY
SKILLSARENA_LLM=openai/<model>                     # OPENAI_API_KEY
SKILLSARENA_LLM=openai-compatible/llama3.1         # any OpenAI-compatible API:
SKILLSARENA_LLM_BASE_URL=http://ollama:11434/v1    #   Ollama, vLLM, LiteLLM, a corporate gateway
SKILLSARENA_JUDGE=anthropic/claude-haiku-4-5       # grading; defaults to SKILLSARENA_LLM
```

For a fully on-prem arena, point both at a model you host and turn off
AgentSkillsPro sign-in. skillsarena then talks only to your model endpoint
and your identity provider.

## The agent runner

By default skills run against the model API: the skill, the task and the
fixtures go to the model, and its answer is graded. Some challenges are
about doing things (editing files, running commands; `command` checks), and
those need a real agent. With `SKILLSARENA_AGENT_RUNNER=claude-code`,
skillsarena runs Claude Code on each task, in a throwaway sandbox.

What the docker sandbox gets, per task: a fresh container from
`SKILLSARENA_SANDBOX_IMAGE`, the task's workspace mounted at `/work`, a
read-only root file system, no Linux capabilities, `no-new-privileges`,
memory, CPU and process limits, and the network in
`SKILLSARENA_SANDBOX_NETWORK`. Claude Code runs with only the challenge's
tools, project settings only and no MCP servers, and never with permission
checks skipped. The container is killed when the challenge's timeout runs
out.

**Real API keys never enter the sandbox.** The sandbox's
`ANTHROPIC_BASE_URL` points at skillsarena's model gateway
(`<SKILLSARENA_GATEWAY_URL>/internal/gateway`), and its `ANTHROPIC_API_KEY`
is a token that works for that one run. The gateway swaps in the real key,
forwards only the Messages API, counts tokens, and stops the run at the
challenge's `budget.run_tokens`. The agent runner needs
`ANTHROPIC_API_KEY` on the server.

### Set it up with Compose

```sh
cd docker
# 1. The sandbox image. Build it yourself: it contains Claude Code, which is
#    Anthropic's software under Anthropic's terms.
docker build -f Dockerfile.agent -t skillsarena-agent:latest .

# 2. A folder for run workspaces, at the same path on the host and in the
#    container (the host's Docker daemon mounts it into each sandbox).
sudo install -d -o 10001 -g 10001 /var/lib/skillsarena-runs

# 3. Let the skillsarena container use the Docker socket.
echo "DOCKER_GID=$(stat -c %g /var/run/docker.sock)" >> .env

docker compose -f docker-compose.yml -f docker-compose.agent.yml up -d
```

`docker-compose.agent.yml` mounts the Docker socket, sets `TMPDIR` to the
workspace folder, and creates `skillsarena-sandbox`: an `internal` network
(no route out) whose only other member is skillsarena, reachable on it as
`skillsarena`. Claude Code in a sandbox can reach the gateway and nothing
else.

**The Docker socket is root on that host.** Whoever controls the
skillsarena process can start any container. Prefer rootless Docker or
Podman: mount the rootless socket instead (for example
`/run/user/1000/docker.sock:/var/run/docker.sock`), or run skillsarena on
the host with `DOCKER_HOST` pointing at it. With Podman, set
`SKILLSARENA_SANDBOX=podman` (or `SKILLSARENA_SANDBOX_BINARY=podman`).

### Other sandboxes

- `bwrap` (Linux, bubblewrap): isolates the file system and environment,
  but shares the host's network. The gateway is reached on
  `http://127.0.0.1:<port>`. Add `SKILLSARENA_SANDBOX_RO_BINDS` for where
  `node` and `claude` are installed if that isn't under `/usr` or `/opt`.
- `none`: Claude Code runs directly on the server in a temporary folder,
  with the server's `ANTHROPIC_API_KEY`. Fine for solo mode on your own
  machine. Connected mode refuses it unless you set
  `SKILLSARENA_ALLOW_UNSANDBOXED=1`, because anyone who can submit a skill
  could then run commands on the server.

## Challenges

The built-in `core` pack (10 challenges) is compiled into the binary. Add
your own packs:

```sh
skillsarena challenge new refund-reply --dir packs/acme
skillsarena challenge validate packs/acme
```

Mount them and point the server at them:

```yaml
    volumes:
      - ./packs:/packs:ro
```
```sh
SKILLSARENA_CHALLENGE_DIRS=/packs          # a folder of packs, or a pack folder
SKILLSARENA_DISABLE_BUILTIN_CHALLENGES=1   # optional: only yours
```

Admins can reload challenges from the web app (or
`POST /v1/admin/challenges/reload`) without a restart. The format is in
[challenge-format.md](challenge-format.md).

## Budgets and capacity

Each run costs model tokens: the skill on every task and sample, plus the
judge. Two daily caps (UTC days) keep a busy week from producing a surprise
bill:

```sh
SKILLSARENA_BUDGET_TOKENS_PER_DAY=5000000            # the whole arena
SKILLSARENA_BUDGET_TOKENS_PER_USER_PER_DAY=200000    # each person
```

Once a cap is reached, new runs are refused until the next UTC day; runs
already queued finish. Identical runs (same skill files, challenge content,
model, judge and samples) are answered from a cache and cost nothing.

`SKILLSARENA_MAX_CONCURRENT_RUNS` (default 4) is how many runs execute at
once; the rest wait in the queue. With the agent runner each running task
is a container with up to `SKILLSARENA_SANDBOX_MEMORY` (2 GB) and
`SKILLSARENA_SANDBOX_CPUS` (2), so size the host for
`MAX_CONCURRENT_RUNS` of those.

## Postgres

SQLite in the data folder is fine for most teams. For Postgres:

```sh
SKILLSARENA_DATABASE_URL=postgres://skillsarena:<password>@db.example.com:5432/skillsarena
```

With Compose, the `postgres` profile runs one for you: add
`POSTGRES_PASSWORD=...` and
`SKILLSARENA_DATABASE_URL=postgres://skillsarena:<same password>@postgres:5432/skillsarena`
to `.env`, then `docker compose --profile postgres up -d`. The schema is
created and migrated automatically at start.

Published skill bundles stay on disk in `SKILLSARENA_STORAGE_DIR` (default
`<data dir>/bundles`) either way, so keep the data volume.

## Backups

Everything is in the data folder (`/data` in the container):

- `skillsarena.db` (plus `-wal` and `-shm` while running): the SQLite
  database, if you use SQLite;
- `bundles/`: every published skill version.

For a consistent SQLite copy while the server runs, use SQLite's backup
command, then copy the bundles:

```sh
docker run --rm -v skillsarena_skillsarena-data:/data -v "$PWD":/backup alpine \
  sh -c 'apk add --no-cache sqlite >/dev/null && sqlite3 /data/skillsarena.db ".backup /backup/skillsarena.db" && tar -czf /backup/bundles.tar.gz -C /data bundles'
```

Or stop the container and copy the volume. With Postgres, use `pg_dump`
and back up `bundles/`.

## Upgrades

```sh
docker compose pull
docker compose up -d
```

Back up first. Database migrations run when the new version starts. Read
the [changelog](../CHANGELOG.md) for anything that needs your attention.
Pin a version (`ghcr.io/agentskillspro/skillsarena:0.1.0`) to upgrade on
your schedule.

## One replica

Run exactly one skillsarena process per database. The run queue, live
head-to-head matches, the model gateway's one-run tokens and the rate
limiters live in that process's memory. At start, a process picks up every
unfinished run from the database, so two processes would run the same work
twice. For availability, rely on a fast restart (Compose
`restart: unless-stopped`, a Kubernetes Deployment with one replica and the
`Recreate` strategy); queued runs resume after a restart, and head-to-head
matches in progress at that moment are lost.

## Health and logs

- `GET /healthz`: `ok` while the process is up. The image's `HEALTHCHECK` uses it.
- `GET /readyz`: 200 when the database answers, 503 otherwise.
- `SKILLSARENA_LOG_FORMAT=json` (set in the compose file) for your log
  pipeline; `SKILLSARENA_LOG=debug` for more detail.
