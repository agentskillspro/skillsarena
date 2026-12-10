<!--
Thanks for opening a PR! Please fill in this template so reviewers can move fast.

For larger changes (a new game mode, another agent runner, a new sign-in
provider), please open a Discussion first to scope the design:
https://github.com/agentskillspro/skillsarena/discussions
-->

## Summary

<!-- One or two sentences: what does this change do and why? -->

## Type of change

<!-- Tick what applies. -->
- [ ] Bug fix
- [ ] New feature
- [ ] New or changed challenge
- [ ] Documentation
- [ ] Refactor / internal cleanup
- [ ] CI / build / release
- [ ] Breaking change (config, API, database or challenge format; include a migration note)

## Related issues

<!-- "Closes #123", "Relates to #456" -->

## Testing

<!-- How did you verify this works? Include exact commands if useful. -->

- [ ] `cargo test --workspace`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo fmt --all --check`
- [ ] `SKILLSARENA_TEST_DATABASE_URL=postgres://… cargo test -p skillsarena-server --test http` *(if queries or migrations changed)*
- [ ] `cd frontend && npm ci && npm run build` *(if the web app changed)*
- [ ] `skillsarena challenge validate packs/<pack>` and a `challenge run` *(if a challenge changed)*
- [ ] `docker build -f docker/Dockerfile .` *(if Docker or packaging changed)*
- [ ] `sh -n install.sh && shellcheck install.sh` *(if install.sh changed)*

## Checklist

- [ ] CHANGELOG entry added under `## [Unreleased]` (or this is a docs-only / chore change that doesn't need one)
- [ ] Documentation updated for user-visible changes (README, `docs/`, or the site repo)
- [ ] New settings are documented in `skillsarena.example.toml`, `.env.example` and `docs/self-hosting.md`
- [ ] Commits are focused; the message explains *why*, not just *what*
- [ ] No `Co-Authored-By:` AI trailer unless I actually paired with a person of that name
