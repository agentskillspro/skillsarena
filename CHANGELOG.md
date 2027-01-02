# Changelog

All notable changes to skillsarena are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/), and this project adheres to [Semantic Versioning](https://semver.org/).

## [Unreleased]

Tracking changes towards 0.1.0.

### Fixed

- challenge validate rejects empty routing prompts and prompts listed as both should and shouldn't trigger (#67).

### Changed

- challenge run validates --runner and --sandbox up front and lists their values in --help (#69).

- docs: runner.prefer and command graders are described consistently (#68).
- **Prompt Arena is now skillsarena**, an AgentSkillsPro tool for agent skills (`SKILL.md`) instead of one-off prompts. It is a rewrite: players write skills, not prompts, and each run is graded by checks on real tasks instead of a hidden answer. The repository is a Cargo workspace (`skillsarena-core`, `skillsarena-runner`, `skillsarena-server`, `skillsarena`) that builds one binary, `skillsarena`. The npm package is `@agentskillspro/skillsarena` and the image is `ghcr.io/agentskillspro/skillsarena`.
- Settings are `SKILLSARENA_*` environment variables or `skillsarena.toml`; the old `DATABASE_URL`, `LLM_PROVIDER`, `JWT_SECRET`, `SERVER_HOST` and `SERVER_PORT` are gone. The default port is 8490.
- Removed the SaaS plans (sponsors, hiring analytics, DuckDB exports) and their docs. skillsarena runs on your laptop or your own server.

### Added

- **Packages**: tagging a release publishes the GitHub release (binaries for Linux, macOS and Windows, with checksums), `@agentskillspro/skillsarena` on npm, `ghcr.io/agentskillspro/skillsarena`, `agentskillspro/tap/skillsarena` on Homebrew, the Scoop bucket, a winget pull request (`AgentSkillsPro.skillsarena`) and `skillsarena-bin` on the AUR, then installs from each to check. `cargo binstall skillsarena` downloads the release binary. crates.io follows once pruf-core is published there; the crates are ready for it.
- The web app and the built-in challenge pack are compiled in by `build.rs` whenever the web app has been built, so no build flag is needed (`--features embedded-ui` still works and does nothing).
- **Challenges** as `CHALLENGE.md` files: YAML frontmatter (difficulty, competencies, modes, runner, token budgets, scoring weights, routing prompts and distractor skills, tasks with fixtures) and a brief. Graders: `contains`, `not_contains`, `regex`, `equals`, `json_valid`, `json_schema`, `json_fields`, `max_words`, `file_exists`, `command` (agent runner) and `llm_judge`. A built-in `core` pack of 10 challenges is compiled into the binary.
- **Scoring**: a gate (the skill must pass pruf's lint and fit the challenge's skill-token budget), then 1000 × a weighted mix of correctness, routing, efficiency and quality. Any runner or grader error makes the run void (no points, no rating change) instead of scoring it.
- **Game modes**: Daily (one challenge a day, 5 attempts, leaderboard), Ladder (Elo against challenge difficulty), Head-to-head (live 1v1 on a 10-minute clock, with ghost opponents when nobody else is around), Coach (adaptive practice by competency, Thompson sampling, hints) and Showdown (published skills compete on suites of challenges, with a rating per skill, 3 samples per task, and cached results).
- **Runners**: the model API (Anthropic, OpenAI, any OpenAI-compatible endpoint such as vLLM or Ollama, and `fake/demo` offline), an LLM judge, and Claude Code as an agent runner in a sandbox (`docker`, `podman`, `bwrap`, or `none` for solo use). A model gateway gives each sandboxed run a one-run token, meters its tokens and stops it at the challenge's budget, so real API keys never enter the sandbox.
- **Run queue** with a concurrency limit, a result cache keyed by skill content, challenge, model and samples, and daily token budgets per instance and per person.
- **Sign-in**: solo mode (one person, no login, localhost only) and connected mode with company SSO over OpenID Connect (PKCE, nonce, JWKS-verified ID tokens) and/or Sign in with AgentSkillsPro. Admin emails, allowed email domains, session cookies with CSRF checks, and API keys.
- **Publishing**: `skillsarena publish` puts a skill under `@handle/name` on your arena (versions, private skills, Showdown entries), refusing files that look like secrets; `--to agentskillspro` publishes to the marketplace instead. `skillsarena install @handle/name` installs into `.claude/skills/`.
- **CLI**: `serve`, `challenge list|validate|new|run`, `lint`, `login` (device code flow; reuses a pruf login for AgentSkillsPro), `logout`, `whoami`, `publish`, `install`, and break-glass `admin create-key|promote`.
- SQLite by default, Postgres supported. Health endpoints `/healthz` and `/readyz`; JSON logs.
- Release scaffolding: `install.sh` (checksum-verified), the npm wrapper with per-platform binaries, `docker/Dockerfile` (web app embedded), `docker/Dockerfile.agent` (the sandbox image), Docker Compose files for connected mode, Postgres and the agent runner, CI and release workflows, and `skill/skillsarena`, a skill that teaches agents to use skillsarena.
