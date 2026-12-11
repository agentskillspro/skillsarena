# skillsarena

**Get your team better at writing agent skills, and find out which of your skills is actually best.**

[![CI](https://github.com/agentskillspro/skillsarena/actions/workflows/ci.yml/badge.svg)](https://github.com/agentskillspro/skillsarena/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-green.svg)](LICENSE)
[![Website](https://img.shields.io/badge/site-skillsarena.agentskillspro.com-6E56CF.svg)](https://skillsarena.agentskillspro.com)

Run it on your laptop. No account:

```sh
npx @agentskillspro/skillsarena serve
```

Open <http://127.0.0.1:8490>.

<!--
  The images below are generated from a real skillsarena by the website
  repository (skillsarena-agentskillspro-com): npm run screenshots && npm run animations.
  Keep these file names; that script writes them.
-->

![Animation: improving a SKILL.md in the web app's editor, running it, and the scored result with each task's checks and the points breakdown](.github/assets/hero.gif)

skillsarena is an arena for agent skills (`SKILL.md`). Each challenge is a
real task, such as cleaning a messy CSV, redacting personal data or triaging
production errors, with automatic checks. You write a skill for it, the
model runs your skill on the task, and you get points out of 1000 for
correctness, whether the skill loads for the right prompts, token cost and
skill quality. Then:

- **Daily**: one challenge a day, five attempts, a leaderboard.
- **Ladder**: an Elo rating against challenges of rising difficulty.
- **Head-to-head**: a live 1v1 on the same challenge, against the clock.
- **Coach**: practice that picks your weakest skills, with hints.
- **Showdown**: published skills compete on the same suite of challenges.
  The leaderboard tells you which skill to install.

One binary with SQLite built in: on your laptop with no login, or on your
company's server with your SSO.

## Install

```sh
npx @agentskillspro/skillsarena serve      # run without installing
brew install agentskillspro/tap/skillsarena
curl -fsSL https://github.com/agentskillspro/skillsarena/releases/latest/download/install.sh | sh
docker run -p 127.0.0.1:8490:8490 -v skillsarena:/data ghcr.io/agentskillspro/skillsarena
```

On Windows: `scoop bucket add agentskillspro https://github.com/agentskillspro/scoop-bucket`
then `scoop install skillsarena`, or `winget install AgentSkillsPro.skillsarena`.
On Arch: `yay -S skillsarena-bin`. From source: `cargo install --locked --git
https://github.com/agentskillspro/skillsarena skillsarena` gives the CLI and API
without the web app (the packaged builds above include it); `cargo install
skillsarena` from crates.io, with the web app, follows once its pruf
dependency is published there. Package managers carry releases from
v0.1.0 on.

Prebuilt binaries for Linux (static), macOS and Windows, with checksums,
are on the [releases page](https://github.com/agentskillspro/skillsarena/releases).

To play, give it a model. The key comes from your environment, never a file:

```sh
export ANTHROPIC_API_KEY=sk-ant-...
SKILLSARENA_LLM=anthropic/claude-opus-5-5 skillsarena serve
```

Or a model you host: `SKILLSARENA_LLM=openai-compatible/llama3.1
SKILLSARENA_LLM_BASE_URL=http://localhost:11434/v1` (Ollama, vLLM, any
OpenAI-compatible API).

No key handy? Look around a demo arena with colleagues, published skills and
Showdown games, run on an offline stand-in model:

```sh
skillsarena admin demo --data-dir /tmp/arena-demo   # then run the serve command it prints
```

![Animation: in a terminal, skillsarena challenge list, then challenge run core/csv-dates with a skill, the per-task checks, and the score](.github/assets/quickstart.gif)

## What do you need?

### "I want my team to get better at writing skills"

Start the arena and send people the link. Everyone gets the same Daily
challenge, so you can compare approaches afterwards.

![Today's Daily challenge: the brief, the tasks, attempts left, and the day's leaderboard](.github/assets/daily.png)

Each challenge is a brief, a starter skill and tasks with checks you can
see (some tasks stay hidden, so a skill has to generalise). You edit the
skill in the browser, with its token count and lint findings as you type.

![The skill editor: the challenge's brief and tasks on the left, SKILL.md on the right with its token count and lint findings](.github/assets/editor.png)

A result shows every check that passed or failed and why, and how the
points split between correctness, routing (did the skill load for the right
prompts, and stay out of the wrong ones), efficiency and quality.

![A scored result: 812 points, each task's checks with pass or fail and the reason, and the four-part breakdown](.github/assets/results.png)

Coach mode tracks how you do per competency (output format, extraction,
guardrails, routing, ...) and picks the next challenge at the edge of what
you can do, with hints when you're stuck.

### "Which of our skills is actually best?"

Publish the candidates and enter them in a Showdown suite. Each one runs on
every challenge in the suite, three samples per task, on the same model.
Its suite score is the mean of those runs, and entries are rated against
each other (Elo), so the leaderboard holds up as new versions arrive.

```sh
skillsarena publish .claude/skills/sql-helper --showdown analytics
```

![A Showdown leaderboard: five published skills ranked by rating, with points per challenge and the number of runs](.github/assets/showdown.png)

Results are cached by skill content, challenge and model, so entering an
unchanged skill again costs nothing.

### "Run it for the whole company, with our SSO"

```sh
cd docker
cp ../.env.example .env    # PUBLIC_URL, your SSO client, a model key
docker compose up -d
```

Connected mode gives everyone an account through your OpenID Connect
provider (Okta, Entra ID, Google Workspace, Keycloak, ...) and/or
AgentSkillsPro. Limit sign-in to your email domains, cap model spend per
day for the arena and per person, and add your own challenge packs.

![The sign-in page with "Sign in with Okta" and "Sign in with AgentSkillsPro"](.github/assets/login.png)

See [Self-hosting](https://skillsarena.agentskillspro.com/docs/self-hosting/).

### "Run it fully on-prem"

Point it at a model you host and turn off AgentSkillsPro sign-in:

```sh
SKILLSARENA_LLM=openai-compatible/qwen3-32b
SKILLSARENA_LLM_BASE_URL=http://vllm.internal:8000/v1
SKILLSARENA_AUTH_PROVIDERS=oidc
```

skillsarena then talks only to your model and your identity provider. Data
is SQLite in one folder (or your Postgres). Skills can also run in Claude
Code inside a locked-down container per task, with a model gateway that
keeps your API keys out of the sandbox and stops each run at its token
budget.

### "Publish a skill so colleagues can use it"

```sh
skillsarena login --url https://arena.example.com    # approve in the browser
skillsarena publish .claude/skills/csv-dates          # → @you/csv-dates
```

Colleagues install it into their project:

```sh
skillsarena install @you/csv-dates
```

![A skill's page: @you/csv-dates, its description, versions, Showdown results, and the install command](.github/assets/skill-page.png)

`publish` refuses files that look like secrets (`.env`, private keys) and
skills that don't pass lint. `--private` keeps it to you. To publish to the
public AgentSkillsPro marketplace instead: `--to agentskillspro`.

### "Check challenges in CI"

```yaml
# .github/workflows/skills.yml
name: Skills
on: [pull_request]
jobs:
  arena:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - run: npx -y @agentskillspro/skillsarena challenge validate packs/acme
      - run: npx -y @agentskillspro/skillsarena challenge run acme/refund-reply --dir packs/acme --skill .claude/skills/refund-reply --min-points 700
        env:
          SKILLSARENA_LLM: anthropic/claude-opus-5-5
          ANTHROPIC_API_KEY: ${{ secrets.ANTHROPIC_API_KEY }}
```

`challenge validate` catches broken challenges before anyone plays them.
`challenge run --min-points` fails the job when a skill change makes it
score worse. `--runner fake` runs the whole pipeline offline with canned
answers, for testing the setup without a key. `skillsarena lint` checks a
skill on its own.

## Self-hosting

- **Docker Compose**: `docker/docker-compose.yml`, connected mode, a volume
  for data. `--profile postgres` adds Postgres;
  `docker-compose.agent.yml` adds the sandboxed agent runner.
- **Connected mode**: `SKILLSARENA_AUTH_MODE=connected`,
  `SKILLSARENA_PUBLIC_URL` (the address people open).
- **SSO**: `SKILLSARENA_OIDC_ISSUER`, `_CLIENT_ID`, `_CLIENT_SECRET`; the
  redirect URI is `<PUBLIC_URL>/v1/auth/oidc/callback`.
- **AgentSkillsPro sign-in**: on by default in connected mode; restrict it
  with `SKILLSARENA_ASP_ALLOWED_WORKSPACES`, or turn it off with
  `SKILLSARENA_AUTH_PROVIDERS=oidc`.
- **Postgres**: `SKILLSARENA_DATABASE_URL=postgres://…`; SQLite in the data
  folder otherwise.
- **One replica**: the run queue and live matches live in the process.

Every setting is an environment variable or a key in `skillsarena.toml`
([example](skillsarena.example.toml)).

## Docs

- [Getting started](https://skillsarena.agentskillspro.com/docs/getting-started/)
- [Self-hosting](https://skillsarena.agentskillspro.com/docs/self-hosting/)
- [Challenge format](https://skillsarena.agentskillspro.com/docs/challenge-format/)
- [Game modes](https://skillsarena.agentskillspro.com/docs/game-modes/)
- [CLI reference](https://skillsarena.agentskillspro.com/docs/cli-reference/)
- [Architecture](https://skillsarena.agentskillspro.com/docs/architecture/)

There's also a [skill](skill/skillsarena/SKILL.md) that teaches your agent
to run skills against challenges, read the reports and write challenges.

## Development

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cd frontend && npm ci && npm run dev    # the web app, against skillsarena serve
```

Rust 1.94+, Node 22 for the web app. The workspace:

- `skillsarena`: the CLI and `serve`
- `skillsarena-core`: the challenge format, graders, scoring and ratings (no network)
- `skillsarena-runner`: model and agent runners, the sandbox, the judge
- `skillsarena-server`: the API, sign-in, the run queue and the game modes

See [CONTRIBUTING.md](CONTRIBUTING.md) and [docs/architecture.md](docs/architecture.md).

skillsarena is part of [AgentSkillsPro](https://www.agentskillspro.com), alongside pruf, kungfu, serum and skillsdbg.

MIT licensed.
