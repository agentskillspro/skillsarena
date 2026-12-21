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

Every build embeds the web app if `frontend/dist` exists (see
`crates/skillsarena-server/build.rs`); without it the binary serves the API
and a page saying how to build the web app:

```bash
(cd frontend && npm ci && npm run build) && cargo build --release -p skillsarena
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
- AI-assisted commits are welcome. A `Co-Authored-By:` trailer naming the assistant is fine, and you remain responsible for understanding and standing behind the change.

## Finding something to work on

Open work is on the [AgentSkillsPro roadmap board](https://github.com/orgs/agentskillspro/projects/1). Issues labelled `good first issue` are small and self-contained; `agent-ready` issues name the files and say exactly when the work is done (see [AGENTS.md](AGENTS.md)). Comment on an issue before you start so nobody duplicates the work. New challenges are welcome too: see "Adding a challenge" above.

Every PR gets a maintainer review, and contributors are credited in the release notes. See the [AgentSkillsPro call for contributors](https://github.com/agentskillspro/.github/discussions/3) and the [Open Source Mentorship Programme](https://github.com/agentskillspro/.github/discussions/2) if you would like more structured help. Questions go to [Q&A](https://github.com/agentskillspro/skillsarena/discussions/categories/q-a).

Please report security problems privately through the Security tab, "Report a vulnerability" (see [SECURITY.md](SECURITY.md)), not in a public issue.

## Releasing

### One-time setup

Each channel publishes only when its secret is set (repository settings,
Secrets and variables, Actions); a missing one is skipped with a warning and
the rest still release.

| Channel | What to set up | Secret |
|---|---|---|
| GitHub Release, ghcr.io | nothing | (automatic `GITHUB_TOKEN`) |
| npm | the `agentskillspro` organisation on npmjs.com, and an automation token that can publish to it. Trusted publishing can replace the token after the first release (npm can only trust packages that exist) | `NPM_TOKEN` |
| crates.io | a crates.io API token with publish-new and publish-update scopes, once `pruf-core` is on crates.io (see below) | `CARGO_REGISTRY_TOKEN` |
| Homebrew, Scoop | a fine-grained token with Contents read and write on `agentskillspro/homebrew-tap` and `agentskillspro/scoop-bucket` | `PACKAGE_REPOS_TOKEN` |
| winget | a classic token with `public_repo`, for an account that forks `microsoft/winget-pkgs` and opens the pull request | `WINGET_TOKEN` |
| AUR | an AUR account with an SSH key; the first push creates `skillsarena-bin` | `AUR_SSH_PRIVATE_KEY` |

**crates.io** waits for pruf: skillsarena depends on `pruf-core` from git,
and crates.io rejects git dependencies, so the release skips crates.io with a
warning until then. Once pruf publishes `pruf-core`, change its line in the
root `Cargo.toml` to `pruf-core = "=0.1.x"` and release; the crates go out in
dependency order (core, runner, server, then `skillsarena`).
`scripts/prepare-crates.sh` copies the built web app and `packs/core` into
`skillsarena-server` first, so `cargo install skillsarena` gets the web app
too. To check the packages locally: build the web app, run the script, then
`cargo package --list -p skillsarena-server --allow-dirty`.

### Every release

1. Bump `version` in the root `Cargo.toml` (`[workspace.package]`) and the
   internal crate versions under `[workspace.dependencies]`, then `cargo build`
   to update `Cargo.lock`.
2. Move the `## [Unreleased]` notes in `CHANGELOG.md` under `## [X.Y.Z] - YYYY-MM-DD`.
   That section becomes the GitHub release notes; without it the release
   stops before anything is published.
3. Dry run: Actions, Release, Run workflow (on any branch). It builds and
   tests everything that would ship, renders and validates the Homebrew,
   Scoop, winget and AUR manifests (the `package-manifests` artifact), and
   publishes nothing. `bash packaging/test-local.sh` does the manifest part
   locally.
4. Merge to `main`, then tag that commit and push the tag:
   `git tag vX.Y.Z && git push origin vX.Y.Z`.
5. `.github/workflows/release.yml` checks the tag is on `main` and matches the
   crate version, runs CI, builds the web app and the five binaries with it
   embedded, tests the exact archives, npm tarballs and manifests, then
   publishes: the GitHub release, npm, ghcr.io, crates.io, the Homebrew tap,
   the Scoop bucket, a winget pull request and the AUR, and finally installs
   from each registry to check. A tag with a `-` (`v0.2.0-rc.1`) is a
   prerelease: GitHub release and image only.

## License

Contributions are licensed under MIT, like the rest of the project.
