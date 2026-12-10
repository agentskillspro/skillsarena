# Security

Please report vulnerabilities privately through GitHub's
[private vulnerability reporting](https://github.com/agentskillspro/skillsarena/security/advisories/new).
Don't open a public issue. Include the version (`skillsarena --version` or
the image tag), how it's configured (solo or connected, which sandbox), and
steps to reproduce. We aim to reply within a few working days.

## What skillsarena touches

### Network

- **Your model provider.** Running a skill sends the skill (`SKILL.md` and
  its files), the challenge's task prompts and fixtures to the model in
  `SKILLSARENA_LLM` (Anthropic, OpenAI, or the OpenAI-compatible endpoint
  you set), and the output to the judge model in `SKILLSARENA_JUDGE`. With
  a local model, nothing leaves your network.
- **Your identity provider**, in connected mode with SSO: discovery, keys
  and the token exchange with `SKILLSARENA_OIDC_ISSUER`, over HTTPS.
- **AgentSkillsPro**, only on sign-in with AgentSkillsPro, `skillsarena
  login --asp`, and `skillsarena publish --to agentskillspro`. The server
  asks AgentSkillsPro who approved a sign-in, then revokes the key at once,
  so it never keeps an AgentSkillsPro credential. Turn it off with
  `SKILLSARENA_AUTH_PROVIDERS=oidc`.
- Nothing else. No telemetry. `lint`, `challenge validate` and `challenge
  run --runner fake` make no network requests.

### The agent runner and its sandbox

With `SKILLSARENA_AGENT_RUNNER=claude-code`, skills (which can be written by
anyone who can sign in) run in Claude Code with the tools the challenge
allows, including shell commands. Treat every skill as untrusted code.

- `SKILLSARENA_SANDBOX=docker` (the default) runs each task in a new
  container: read-only root, no capabilities, `no-new-privileges`, memory,
  CPU and process limits, a timeout, and only the network you name in
  `SKILLSARENA_SANDBOX_NETWORK`. Make that an `internal` Docker network
  whose only other member is skillsarena (`docker/docker-compose.agent.yml`
  does), so the sandbox can reach the model gateway and nothing else.
- **The Docker socket is root-equivalent.** To start sandboxes,
  skillsarena needs a Docker (or Podman) socket. Anyone who takes over the
  skillsarena process can use it to control the host. Prefer rootless
  Docker or Podman (`DOCKER_HOST`), and don't mount the socket unless you
  use the agent runner.
- `bwrap` isolates the file system but shares the host's network.
- `none` runs Claude Code directly on the host with the server's
  `ANTHROPIC_API_KEY`. Connected mode refuses it unless
  `SKILLSARENA_ALLOW_UNSANDBOXED=1`.
- `skillsarena challenge run --runner agent` on your own machine has no
  gateway: it gives Claude Code your `ANTHROPIC_API_KEY`, and runs it
  directly (`--sandbox none`, the default) or in a container on Docker's
  default bridge network (`--sandbox docker`). Only run skills you trust
  that way.

### The model gateway

Sandboxed runs never see a real API key. Each run gets
`ANTHROPIC_BASE_URL=<SKILLSARENA_GATEWAY_URL>/internal/gateway` and a random
token that works for that run only (kept hashed, in memory, for at most 30
minutes). The gateway accepts only the Messages API, swaps in the server's
`ANTHROPIC_API_KEY`, forwards to `ANTHROPIC_BASE_URL`, counts tokens and
refuses further requests once the challenge's `budget.run_tokens` is spent.
`/internal/gateway` is served on the main port and only accepts those
tokens; if you put skillsarena behind a public proxy, you can block
`/internal/` there.

### Credentials

- Model API keys are read from the environment only (`ANTHROPIC_API_KEY`,
  `OPENAI_API_KEY`, or `SKILLSARENA_LLM_API_KEY_ENV`). The server refuses
  to start if `skillsarena.toml` contains an OIDC client secret. Keys are scrubbed from run output that is stored or shown.
- `skillsarena login` stores API keys in `~/.skillsarena/credentials.json`
  (or `$SKILLSARENA_HOME`) with mode 0600, one per server, and only ever
  sends a key to the server that issued it. It refuses plain `http://`
  except to localhost (override: `SKILLSARENA_ALLOW_INSECURE_HTTP=1`).
  `skillsarena logout` revokes the key `login` created.

### The data folder

`SKILLSARENA_DATA_DIR` (`~/.skillsarena/data`, `/data` in the container)
holds the SQLite database (accounts, emails, runs with their output,
ratings) and every published skill bundle. Session tokens and API keys are
stored as SHA-256 hashes. Restrict access to the folder and to its backups
as you would to any internal database.

## How sign-in works

- **Solo mode** (the default) has no login: whoever reaches the server is
  its admin. It listens on localhost only, and refuses `0.0.0.0` unless you
  set `SKILLSARENA_INSECURE_SOLO=1`. **In a Docker container it listens on
  `0.0.0.0`**, so publish the port on loopback
  (`-p 127.0.0.1:8490:8490`) or use connected mode.
- **Connected mode** needs `SKILLSARENA_PUBLIC_URL`. Accounts are created on
  first sign-in through:
  - **OpenID Connect** (your SSO): authorization code flow with PKCE and a
    nonce; the ID token's signature is checked against the issuer's keys,
    along with `iss`, `aud`, expiry and an email address. A token that says
    the email is unverified is refused unless you allow it. Identity
    provider URLs must be HTTPS.
  - **AgentSkillsPro**: a device code the person approves at
    console.agentskillspro.com; optionally limited to your workspaces.
- `SKILLSARENA_ALLOWED_EMAIL_DOMAINS` limits who can sign in through any
  provider. `SKILLSARENA_ADMIN_EMAILS` decides who is an admin; if it's
  empty, the first person to sign in becomes one.
- Browser sessions are cookies (`HttpOnly`; `Secure` and `__Host-` over
  HTTPS). State-changing requests from the browser must come from
  `SKILLSARENA_PUBLIC_URL` (CSRF check). The CLI and CI use bearer API keys
  (`skillsarena login` with a device code approved in the browser, or a key
  created in the web app).
- Sign-in endpoints are rate limited per client address: the connection's
  address, or the first `X-Forwarded-For` hop only when
  `SKILLSARENA_TRUST_PROXY=1` says a proxy you run sets that header
  (otherwise clients could choose their own address).

## Publishing and installing

- `skillsarena publish` refuses files that look like secrets (`.env`,
  private keys, credential files) unless you pass
  `--include-sensitive-files`, and skills that fail lint.
- `skillsarena install` writes the skill's files into `.claude/skills/<name>`
  (or `~/.claude/skills/` with `--user`), and won't replace an existing
  folder without `--force`. A skill is instructions your agent will follow:
  read what you install.
- `install.sh` verifies the SHA-256 checksum of the release archive and
  refuses archives with unsafe paths before installing.
