# Architecture

skillsarena is one Rust binary, `skillsarena`. `skillsarena serve` is the
web app, the HTTP API, the run queue and live matchmaking in one process,
with SQLite in a data folder by default. The same binary is the CLI
(`challenge run`, `lint`, `publish`, `install`, `login`).

```text
 browser ──┐                       ┌──────────────── skillsarena serve ─────────────────┐
 CLI ──────┼── HTTP / WebSocket ──▶│ axum router                                         │
           │                       │   auth middleware (caller, CSRF)                    │
           │                       │   /v1/...          API                              │
           │                       │   /v1/live/ws      head-to-head                     │
           │                       │   /internal/gateway  model gateway (agent runs)     │
           │                       │   /healthz /readyz                                  │
           │                       │   everything else: the embedded Vue app             │
           │                       │                                                     │
           │                       │ run queue ──▶ runners ──▶ graders ──▶ scoring       │
           │                       │   (N workers)  llm | agent | fake                   │
           │                       │ live hub (in memory)   result cache, ratings        │
           │                       └──────┬───────────────────────┬──────────────────────┘
           │                              │                       │
           │                     SQLite or Postgres        data dir: bundles/
           │                                                      │
           │       model providers ◀── llm runner, judge, router  │
           │       agent sandbox (docker/podman/bwrap) ──▶ /internal/gateway ──▶ Anthropic
```

## Crates

| Crate | What it owns |
|---|---|
| `skillsarena-core` | The `CHALLENGE.md` format and its validator, the graders, scoring, Elo, the adaptive coach, skill names and handles, skill bundles (`tar.zst`). No network and no async runtime, so the CLI, the server and the tests apply exactly the same rules. Uses `pruf-core` for SKILL.md parsing, lint and token counts. |
| `skillsarena-runner` | Running a skill on a challenge: the model API runner, the Claude Code agent runner and its sandboxes, the LLM judge, routing checks (through pruf's `SkillArena`), and `evaluate`, which runs every task and returns a scored `RunReport`. Model clients for Anthropic, OpenAI, any OpenAI-compatible server, and a `fake` model for tests and demos. |
| `skillsarena-server` | Configuration, the database and migrations, accounts and sign-in, the API, the run queue, the five game modes, the model gateway, bundle storage, and (with the `embedded-ui` feature) the built web app. |
| `skillsarena` | The CLI and the `skillsarena` binary. `serve` hands off to the server crate; `challenge run` calls the runner directly with no server. |

The built-in `core` challenge pack (`packs/core`) is compiled into the
binary. `SKILLSARENA_DISABLE_BUILTIN_CHALLENGES=1` turns it off.

## Requests

`skillsarena_server::app` builds one axum router:

- `/v1/...`: the JSON API (instance info, auth, challenges, runs, Daily,
  Ladder, Coach, leaderboards, skills, Showdown, admin).
- `/v1/live/ws`: the head-to-head WebSocket.
- `/internal/gateway/*`: the model gateway for sandboxed agent runs (below).
- `/healthz` returns `ok` while the process is up. `/readyz` runs `SELECT 1`
  and answers 503 if the database is unreachable.
- Anything else falls through to the web app. With `--features embedded-ui`
  the files from `frontend/dist` are compiled in; unknown paths get
  `index.html` (client-side routing), and hashed files under `assets/` are
  cached for a year. Without the feature the fallback is a short page
  saying the API is running. Unknown `/v1/` and `/internal/` paths always
  get a JSON 404, never the app.

Every request passes through, in order: tracing, `X-Content-Type-Options:
nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy: same-origin`, a 12 MiB
body limit, and the auth middleware. The middleware resolves the caller
(see [Accounts and sign-in](#accounts-and-sign-in)) and, in connected mode,
refuses state-changing requests authenticated by cookie unless they come
from the instance's own origin (`Sec-Fetch-Site`, else `Origin`). Requests
with a bearer API key are exempt, since browsers never attach one by
themselves.

## Runs

Every attempt in every mode is a row in `runs`, created by one shared
`submit` function. It checks that the challenge is in the mode, that a
runner can play it, that the SKILL.md is non-empty and at most 64 KB, that
the person has fewer than 4 runs queued or running, and that today's token
budget isn't spent. Then it stores the SKILL.md, the challenge's content
hash and the sample count, and enqueues the run id.

### The queue

`jobs.rs` runs a bounded worker pool in the server process:

- Run ids go through an in-process channel. A semaphore of
  `SKILLSARENA_MAX_CONCURRENT_RUNS` (default 4) limits how many runs are
  evaluated at once. Inside one run, up to 4 task samples run in parallel.
- At boot, runs left `running` by a restart go back to `queued`, and every
  `queued` run is enqueued again in creation order. Nothing submitted is
  lost on a restart; in-flight runs start over.
- A worker marks the run `running`, loads the challenge, and refuses to
  run it if the challenge's content hash changed since submission (the
  player is told to submit again).
- The skill is either the submitted SKILL.md or, for a published version,
  its bundle from storage.

### The result cache

Before running anything, the worker computes a key from the skill's SHA-256
(SKILL.md and every file), the challenge's content hash, the runner profile
(for example `llm:anthropic/claude-opus-5-5`), the judge model and the
sample count, and looks it up in `result_cache`. A hit reuses the stored
report and records 0 tokens, so it doesn't count against budgets.
Resubmitting an unchanged skill, or entering an unchanged skill in
Showdown again, costs no model calls.

Scored and rejected results are cached. Void results are not: the next
identical submission runs again.

### Outcomes

`evaluate` (in the runner crate) returns one of three outcomes:

- **rejected**: the skill failed the gate (pruf says it won't load, or it
  is over the challenge's `skill_tokens` budget). Nothing ran.
- **scored**: points from 0 to 1000, with the breakdown (correctness,
  routing, efficiency, quality).
- **void**: a runner or grader error (timeout, provider error, a judge that
  couldn't answer, a missing check file). Shown to the player with the
  reason; no points, and it never moves a rating.

The worker stores the outcome, points, report and token counts, adds the
tokens to today's budget totals, applies the mode's effects (ratings,
competencies, Showdown) and only then marks the run `done` and broadcasts
an event. Anyone polling `GET /v1/runs/:id` therefore sees the run's effects
as soon as they see it finished. If the worker itself fails, the run is
marked `error` with the message.

`GET /v1/runs/:id` shows the report to its owner with hidden tasks' grader
details and output removed; admins see everything.

## Runners

`Runners::pick` chooses per challenge. A challenge needs the agent runner if
its `runner.prefer` is `agent` or it has `command` graders. Otherwise
`prefer: llm` uses the model runner and `prefer: any` uses the model runner
if there is one, else the agent runner. If the needed runner isn't
configured, play endpoints answer 503 with the reason, and the challenge is
listed as not playable.

- **Model runner** (`SKILLSARENA_LLM`): puts the skill (SKILL.md and small
  text files) into the system prompt as the agent's one installed skill,
  attaches the task's files, and reads output files back from fenced
  `file:<path>` blocks. Providers: `anthropic/...`, `openai/...`,
  `openai-compatible/...` with `SKILLSARENA_LLM_BASE_URL` (vLLM, Ollama,
  LiteLLM, Azure OpenAI), and `fake/...`.
- **Judge** (`SKILLSARENA_JUDGE`, default: the same model): grades
  `llm_judge` checks. One retry, then the check is an error (the run is
  void). Routing checks use the judge model if set, else the main model.
- **Agent runner** (`SKILLSARENA_AGENT_RUNNER=claude-code`): for each task a
  throwaway workspace gets the task's files, the skill in
  `.claude/skills/<name>/`, any routing distractor skills and an empty
  `.claude/settings.json`. Claude Code runs the prompt with
  `-p --output-format stream-json --setting-sources project --tools <tools>
  --allowedTools <tools> --strict-mcp-config --no-session-persistence`
  (the challenge's tools plus `Skill`; never a permission bypass), with
  telemetry, error reporting and the auto-updater turned off. Afterwards the
  files it left (up to 1 MiB each, 8 MiB in total, `.claude/` excluded) are
  graded. `command` graders then run in the same sandbox, with their helper
  files copied in only after the agent has finished, and a 90 second limit.
  The report records whether the agent actually invoked the skill. The
  task's time limit is the challenge's `runner.timeout_secs`.
- **Fake** (`fake/demo`): a deterministic model for offline demos and tests.

Output that is stored or shown is scrubbed of the configured API keys and
anything shaped like a skillsarena, AgentSkillsPro or provider token.

### Sandboxes

`SKILLSARENA_SANDBOX` decides where Claude Code runs:

- `docker` (default) or `podman`: one container per task:

  ```text
  docker run --rm -i --name skillsarena-<run> --network <SKILLSARENA_SANDBOX_NETWORK>
    --read-only --tmpfs /tmp:rw,size=512m --tmpfs /home/agent:rw,size=512m
    --cap-drop ALL --security-opt no-new-privileges
    --pids-limit 256 --memory 2g --cpus 2
    --user <uid:gid of the workspace> -v <workspace>:/work -w /work -e HOME=/home/agent
    -e ANTHROPIC_BASE_URL=... -e ANTHROPIC_API_KEY=<one-run token> ...
    <SKILLSARENA_SANDBOX_IMAGE> claude -p ...
  ```

  Limits come from `SKILLSARENA_SANDBOX_MEMORY`, `_CPUS` and `_PIDS`; the
  image defaults to `skillsarena-agent:latest` (`docker/Dockerfile.agent`)
  and the network to `skillsarena-sandbox`. The network should be an
  `--internal` Docker network whose only other member is the skillsarena
  container, so the agent can reach the gateway and nothing else. The
  docker client gets only `PATH`, `DOCKER_HOST`, `DOCKER_CONFIG`,
  `XDG_RUNTIME_DIR` and `HOME` from the server's environment. On a timeout
  the container is killed by name.
- `bwrap`: bubblewrap namespaces on Linux. System folders are bound
  read-only (plus `SKILLSARENA_SANDBOX_RO_BINDS`), the workspace is bound at
  `/work`, the environment is cleared. The network is shared with the host,
  so this isolates the file system but not the network.
- `none`: Claude Code runs directly in a temporary folder with a cleared
  environment (only `PATH` is kept). Meant for one person on their own
  machine. Connected mode refuses it unless
  `SKILLSARENA_ALLOW_UNSANDBOXED=1`.

### The model gateway

When the agent runner is on with a sandbox (`docker`, `podman` or `bwrap`),
the server starts a gateway that keeps real API keys out of the sandbox:

1. For each task, the runner opens a lease sized to the challenge's
   `budget.run_tokens` and gets a random one-run token (`sarun_...`). Only its
   hash is kept, in memory, for at most 30 minutes.
2. The sandbox gets `ANTHROPIC_BASE_URL=<gateway>/internal/gateway` and the
   token as `ANTHROPIC_API_KEY`. The gateway URL is
   `SKILLSARENA_GATEWAY_URL`, by default `http://skillsarena:<port>` for
   docker/podman and `http://127.0.0.1:<port>` for bwrap.
3. The gateway accepts only `POST /internal/gateway/v1/messages` and
   `.../v1/messages/count_tokens`, swaps the token for the server's
   `ANTHROPIC_API_KEY`, and forwards to `ANTHROPIC_BASE_URL` (default
   `https://api.anthropic.com`), passing on only `anthropic-version`,
   `anthropic-beta` and `accept`.
4. It meters input, cache and output tokens from the response (streamed or
   not) and answers 429 once the lease's budget is used.
5. When the task ends the lease is closed; the run's tokens are the larger
   of what the gateway metered and what Claude Code reported.

Without `ANTHROPIC_API_KEY` the gateway refuses to open leases and agent
runs are void with that reason. With `SKILLSARENA_SANDBOX=none` there is no
gateway: the server's `ANTHROPIC_API_KEY` and `ANTHROPIC_BASE_URL` are
passed to Claude Code directly.

`skillsarena challenge run --runner agent` (the CLI, no server) has no
gateway either: it passes your `ANTHROPIC_API_KEY` to Claude Code, on your
machine with `--sandbox none` (the default) or in a container on Docker's
`bridge` network with `--sandbox docker`.

### Budgets

`token_usage` keeps a per-day (UTC) total for the instance and for each
person. `SKILLSARENA_BUDGET_TOKENS_PER_DAY` and
`SKILLSARENA_BUDGET_TOKENS_PER_USER_PER_DAY` are checked when a run is
submitted and when a skill is entered in Showdown through
`POST /v1/skills/:handle/:name/showdown` (entries made automatically by
`publish` are not checked); a run already queued still finishes. Tokens include the run, the judge and routing checks. Cache hits
count 0.

## Accounts and sign-in

**Solo mode** (`SKILLSARENA_AUTH_MODE=solo`, the default): every request is
the built-in `@local` user, an admin. There is no login, and device login is
disabled. The server refuses to listen on anything but localhost unless
`SKILLSARENA_INSECURE_SOLO=1` (inside a container it listens on `0.0.0.0`,
and publishing the port is up to you).

**Connected mode** needs `SKILLSARENA_PUBLIC_URL` and at least one provider:

- `oidc`: authorization code flow with PKCE and a nonce. The server checks
  that discovery's issuer matches the configured one, the ID token's
  signature against the issuer's JWKS (asymmetric algorithms only), `iss`,
  `aud`/`azp`, the time claims (60 s leeway) and the nonce, and requires an
  email. An explicit `email_verified: false` is refused unless
  `SKILLSARENA_OIDC_ALLOW_UNVERIFIED_EMAIL=1`; a missing claim (Entra ID) is
  accepted. IdP URLs must be https (http only for localhost). The redirect
  URI is `<PUBLIC_URL>/v1/auth/oidc/callback`.
- `agentskillspro`: the server runs AgentSkillsPro's device flow on the
  browser's behalf (`SKILLSARENA_ASP_URL`, default
  `https://api.agentskillspro.com`). The person approves a code at
  AgentSkillsPro; the server asks who approved it and immediately revokes
  the key it was given, so it never keeps an AgentSkillsPro credential.
  `SKILLSARENA_ASP_ALLOWED_WORKSPACES` limits which workspaces may sign in.

Accounts are created on first sign-in. An identity from another provider
with the same email joins the same account.
`SKILLSARENA_ALLOWED_EMAIL_DOMAINS` restricts sign-in for both providers.
People in `SKILLSARENA_ADMIN_EMAILS` become admins on every sign-in; if the
list is empty, the first person to sign in becomes an admin. Handles are
derived from the IdP's username or email, and can be changed until the
first publish.

A sign-in creates a session: a random `sas_...` token in an HttpOnly,
SameSite=Lax cookie (`__Host-skillsarena_session` over https), stored only
as a hash, with a sliding expiry of `SKILLSARENA_SESSION_TTL_DAYS` (30).

API keys (`sak_...`, stored hashed) are bearer tokens for the CLI and CI.
`skillsarena login` gets one through the device flow: the CLI calls
`POST /v1/auth/device/start`, you open `<instance>/device`, check the code
and approve, and the CLI's `POST /v1/auth/device/poll` returns the key.
Codes last 10 minutes, polling is every 5 seconds. People can also create
and revoke keys in the app (`/v1/auth/keys`), and operators can mint one
with `skillsarena admin create-key`. Device and AgentSkillsPro sign-in
starts are rate limited per client address.

The head-to-head WebSocket checks the `Origin` header itself in connected
mode, since browsers don't apply CORS to WebSockets.

## Data

The database is SQLite (`<data dir>/skillsarena.db`, WAL, one connection)
unless `SKILLSARENA_DATABASE_URL` is a `postgres://` URL (16 connections).
One set of portable migrations serves both and runs at boot. The tables:

| Area | Tables |
|---|---|
| Accounts | `users`, `identities` (provider, issuer, subject), `sessions`, `api_keys`, `device_codes`, `oidc_logins`, `asp_logins`, `audit_log`, `instance_meta` (the instance id) |
| Content | `challenges` (a mirror of the loaded packs, for joins), `skills`, `skill_versions` (version, sha256, storage key, the SKILL.md, lint results) |
| Play | `runs`, `result_cache`, `token_usage`, `daily_challenges` |
| Ratings | `ratings` (per subject and arena: `ladder`, `live`, `showdown:<suite>`), `rating_events` |
| Coach | `player_competencies` (Beta α/β per competency), `coach_sessions` |
| Head-to-head | `live_matches` |
| Showdown | `showdown_suites`, `showdown_entries`, `showdown_matches` |

Published skills are `tar.zst` bundles (the same format as the
AgentSkillsPro marketplace and pruf: deterministic, at most 10 MiB
compressed, 20 MiB unpacked, 1000 files; paths that escape the bundle or
look like secrets are refused). They are stored as files under
`SKILLSARENA_STORAGE_DIR` (default `<data dir>/bundles`), keyed
`<user id>/<skill name>/<version>.tar.zst`. Back up the data dir (and the
Postgres database, if you use one) together.

Challenges are not in the database: they are loaded from the binary and
from `SKILLSARENA_CHALLENGE_DIRS` at boot (and on an admin reload), and
mirrored into `challenges`. A challenge that fails validation is skipped
and reported to admins; it never stops the server.

## Head-to-head matchmaking

The live hub (`live.rs`) is in memory: open WebSocket connections, the
waiting queue, active matches and who is in which. A background task ticks
every 2 seconds to end matches whose clock ran out, pair waiting players
and offer ghosts. Finished `live` runs reach their match through the run
event broadcast. Matches are recorded in `live_matches`. See
[game_modes.md](game_modes.md#head-to-head) for the rules.

## One replica

Run exactly one `skillsarena serve` per database. This state lives in the
process and is not shared:

- the run queue's channel and worker pool. At boot each process re-queues
  every `queued` and `running` run, and claiming a run isn't atomic, so two
  processes would run the same work twice;
- the live hub: WebSocket connections, the matchmaking queue and active
  matches. Two replicas would split players, and a restart ends active
  matches without a result (their `live_matches` rows stay `active`);
- the model gateway's leases, which the sandbox must reach on the same
  process that opened them;
- rate-limit windows, OIDC discovery and JWKS caches, and the loaded
  challenge set (an admin reload only reloads the process that got it).

A single process handles an internal arena comfortably; scale it with
`SKILLSARENA_MAX_CONCURRENT_RUNS` and the size of the machine, and move to
Postgres if you want a managed database with its own backups.
