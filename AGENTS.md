# AGENTS.md

Notes for coding agents (and people) working in this repository. More detail for humans is in [CONTRIBUTING.md](CONTRIBUTING.md) and [docs/architecture.md](docs/architecture.md).

## Commands CI runs

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked --no-fail-fast              # Linux, macOS and Windows; SQLite in memory, no model, no network
cargo test -p skillsarena-server --test http --locked       # also against Postgres when SKILLSARENA_TEST_DATABASE_URL is set
(cd frontend && npm ci && npm run build)                    # vue-tsc type-check, then frontend/dist
cargo run -p skillsarena -- challenge validate packs/core   # every pack must validate
cargo run -p skillsarena -- lint skill/skillsarena          # the bundled agent skill must pass lint
shellcheck install.sh
```

Rust 1.94+, Node 22 for the web app. The first build fetches the pruf engine (`pruf-core`, `pruf-harness`), a git dependency pinned in the root `Cargo.toml`.

Exercise the whole pipeline offline with the fake model:

```bash
cargo run -p skillsarena -- challenge run core/csv-dates --runner fake
SKILLSARENA_LLM=fake/demo cargo run -p skillsarena -- serve      # http://127.0.0.1:8490
```

## Layout

- `crates/skillsarena-core`: challenge format and validator, graders, scoring, Elo, the Coach engine, bundles. No network, no async.
- `crates/skillsarena-runner`: model and agent runners, the sandbox, the LLM judge, routing checks. Offline tests in `tests/evaluate.rs` use `llm/fake.rs`.
- `crates/skillsarena-server`: config, HTTP API, sign-in (OIDC, AgentSkillsPro, device flow), run queue, game modes, model gateway. SQL migrations in `migrations/` (SQLite and Postgres share them). HTTP tests in `tests/http.rs`.
- `crates/skillsarena`: the CLI, one module per command in `src/commands/`.
- `packs/core`: the built-in challenges (`CHALLENGE.md` + `starter/`, `fixtures/`, `distractors/`).
- `frontend`: the Vue web app, embedded by `crates/skillsarena-server/build.rs` when `frontend/dist` exists.
- `docker/`, `packaging/`, `packages/npm/`, `install.sh`: release and packaging.

## Conventions

- CLI exit codes: 0 success; 1 when the result is a "no" (`challenge validate` finds errors, `lint` fails, `challenge run` is void or below `--min-points`, `whoami` while logged out); 2 for any other error.
- A runner or grader error makes a run void (no points, no rating change); never score it.
- New graders: follow "Adding a grader" in CONTRIBUTING.md (spec, evaluation and tests, validator, docs).
- New settings: an environment variable `SKILLSARENA_*` and a key in `skillsarena.toml`; document both in `skillsarena.example.toml`.
- Add a `CHANGELOG.md` entry under `## [Unreleased]` for user-visible changes.

## Don't touch

- `.github/workflows/release.yml`, `packaging/` and pinned action SHAs, unless the issue is about them.
- Existing migrations: add a new numbered file instead of editing `0001_init.sql`.
- Sign-in and session code (`crates/skillsarena-server/src/auth/`) without tests, and without running `scripts/asp-e2e.sh` when the AgentSkillsPro flow changes.

## Picking work

Issues labelled [`agent-ready`](https://github.com/agentskillspro/skillsarena/issues?q=is%3Aissue+is%3Aopen+label%3Aagent-ready) name the files involved and say when the work is done. Priorities and sizes are on the [AgentSkillsPro roadmap board](https://github.com/orgs/agentskillspro/projects/1). Comment on the issue before you start, and link it from your PR.
