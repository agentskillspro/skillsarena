# Contributing to skillsarena

Thanks for helping. This is the fast path.

## Build and test

```bash
git clone https://github.com/agentskillspro/skillsarena.git
cd skillsarena

cargo build --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
```

Rust 1.94+. The pruf engine (`pruf-core`, `pruf-harness`) is a git
dependency pinned to a commit in `Cargo.toml`, so the first build fetches
it from GitHub.

The tests use SQLite in memory and need no model and no network. To run
the HTTP tests against Postgres too (each test creates its own database):

```bash
docker run -d --name sa-pg -e POSTGRES_PASSWORD=postgres -p 5432:5432 postgres:16
SKILLSARENA_TEST_DATABASE_URL=postgres://postgres:postgres@localhost:5432/postgres \
  cargo test -p skillsarena-server --test http
```

## The web app

```bash
cd frontend
npm ci
npm run dev       # Vite dev server; run `cargo run -p skillsarena -- serve` alongside
npm run build     # type-checks with vue-tsc, then writes frontend/dist
```

Release builds embed `frontend/dist` into the binary:

```bash
cargo build --release -p skillsarena --features embedded-ui   # needs frontend/dist
```

The Docker image does both: `docker build -f docker/Dockerfile -t skillsarena:dev .`

## Try your change

```bash
cargo run -p skillsarena -- serve                                   # http://127.0.0.1:8490
cargo run -p skillsarena -- challenge run core/csv-dates --runner fake
SKILLSARENA_LLM=anthropic/claude-opus-5-5 cargo run -p skillsarena -- \
  challenge run core/csv-dates --skill path/to/skill
```

`--runner fake` (and `SKILLSARENA_LLM=fake/demo` for the server) answers
with canned replies, so you can exercise the whole pipeline offline.

## Against AgentSkillsPro

`scripts/asp-e2e.sh` tests the parts that talk to AgentSkillsPro against a
local copy of its API (dev mode, its own Postgres and MinIO): `login --asp`,
`whoami --asp`, `publish --to agentskillspro`, `logout --asp` (the key must be
revoked), "Sign in with AgentSkillsPro" on a connected arena (the account must
be the person who approved, and no AgentSkillsPro key is kept), and the CLI
logging in to that arena to publish and install. The script's header has the
setup commands. Run it when you change sign-in, `client.rs`, `publish` or
`account.rs`. It never talks to production.

## Where things live

- `crates/skillsarena-core`: the challenge format and validator, graders, scoring, Elo, the Coach engine, bundles. No network, no async. Most rule changes start here.
- `crates/skillsarena-runner`: the model and agent runners, the sandbox, the LLM judge, routing checks.
- `crates/skillsarena-server`: config, the API, sign-in, the run queue, game modes, the model gateway. Migrations are in `crates/skillsarena-server/migrations`.
- `crates/skillsarena`: the CLI (one module per command in `src/commands/`).
- `packs/core`: the built-in challenges.
- `frontend`: the Vue web app.

See [docs/architecture.md](docs/architecture.md).

## Adding a challenge

1. `cargo run -p skillsarena -- challenge new my-challenge --dir packs/core`
2. Write the brief, the tasks, the fixtures and a weak but valid starter
   skill. Prefer checks a script can decide (`regex`, `json_fields`,
   `file_exists`) over `llm_judge`, and keep at least one task hidden.
3. `cargo run -p skillsarena -- challenge validate packs/core` until it's clean.
4. Run it with a real model, with the starter and with a good skill: the
   good skill should clearly beat the starter, and neither should be void.
5. Mention in the pull request which models you tried and what they scored.

The format is in [docs/challenge-format.md](docs/challenge-format.md).

## Adding a grader

1. Add the type to `GraderType` and its fields to `GraderSpec` in
   `crates/skillsarena-core/src/challenge/spec.rs`, then its evaluation and
   unit tests in `crates/skillsarena-core/src/grader.rs` (pass, fail, and
   the error case, which must make the run void rather than score it).
2. Teach `challenge validate` (`crates/skillsarena-core/src/challenge/validate.rs`)
   to reject bad configurations of it.
3. If it needs the agent's workspace or a model, wire it in
   `crates/skillsarena-runner/src/evaluate.rs`.
4. Document it in `docs/challenge-format.md`.

## What we look for in a PR

- Tests for new behaviour.
- A `CHANGELOG.md` entry under `## [Unreleased]`.
- Docs updated if the change is user-visible (README, `docs/`, the example
  config files, or the site at skillsarena-agentskillspro-com).
- One logical change per commit.
- No `Co-Authored-By:` AI trailers unless you've actually paired with a person of that name.

## Releasing

1. Bump `version` in the root `Cargo.toml` (`[workspace.package]`) and the
   internal crate versions under `[workspace.dependencies]`, then `cargo build` to update `Cargo.lock`.
2. Move the `## [Unreleased]` notes in `CHANGELOG.md` under `## [X.Y.Z] - YYYY-MM-DD`.
3. Merge to `main`, then tag that commit and push the tag:
   `git tag vX.Y.Z && git push origin vX.Y.Z`.
4. `.github/workflows/release.yml` checks the tag matches the crate version,
   runs CI, builds the web app and the five binaries with it embedded, tests
   the archives and npm tarballs, then publishes the GitHub release,
   `@agentskillspro/skillsarena` on npm and `ghcr.io/agentskillspro/skillsarena`.
   A tag with a `-` (`v0.2.0-rc.1`) is a prerelease: GitHub release and
   image only.

The crates aren't published to crates.io while `pruf-core` is a git dependency.

## License

Contributions are licensed under MIT, like the rest of the project.
