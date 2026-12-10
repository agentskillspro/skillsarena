---
name: skillsarena
description: Test an Agent Skill (SKILL.md) against skillsarena challenges and get a score - scaffold and validate CHALLENGE.md files, run a skill on a challenge with a model, read the report, lint the skill and publish it to a skillsarena arena. Use when the user asks to benchmark, score, compare or improve a skill on real tasks, write or check a challenge, or publish or install a skill on their team's arena.
argument-hint: "[challenge id or folder] [skill path]"
allowed-tools: Bash(skillsarena *) Bash(npx -y @agentskillspro/skillsarena *) Read Edit
---

# skillsarena

skillsarena is a CLI (and a server) that runs a skill against challenges:
real tasks with automatic checks. Run it with Bash. If `skillsarena` isn't
installed, use `npx -y @agentskillspro/skillsarena` in its place. Linting,
validating and `--runner fake` need no account, no key and no network.

## Find a challenge

```sh
skillsarena challenge list
```

Ids look like `core/csv-dates` (pack/challenge). Add `--dir <pack folder>`
for the user's own packs. `--json` for machine-readable output; entries with
`"needs_agent": true` need `--runner agent`.

## Run a skill on a challenge

```sh
skillsarena challenge run <id or folder> --skill <SKILL.md or its folder> --json
```

- Without `--skill`, it runs the challenge's starter skill.
- The model comes from `--model` or `SKILLSARENA_LLM`, for example
  `anthropic/claude-opus-5-5` (needs `ANTHROPIC_API_KEY`), or
  `openai-compatible/<model>` with `--base-url` for a local model. Ask the
  user which to use: a real run sends the skill and the task files to that
  provider and costs tokens.
- `--runner fake` uses canned answers: free and offline, good for checking
  the setup and the report shape, meaningless as a score.
- `--runner agent` runs Claude Code (needs the `claude` CLI). It runs on
  this machine unless you add `--sandbox docker`; ask the user first.
- `--samples 3` for a steadier score; `--min-points 700` exits 1 below 700 (for CI).

Exit codes: 0 scored (and above `--min-points`), 1 rejected, void or below
the mark, 2 the command itself failed.

## Read the report

In the JSON, start with `outcome`:

- `outcome.status`: `scored`; `rejected` (the skill failed the gate: it
  doesn't load, or `skill.skill_tokens` is over the challenge's budget, so
  nothing ran; see `skill.errors`); or `void` (a runner or grader error, not
  the skill's fault: no points; see `notes`).
- `outcome.points`: 0 to 1000.
- `outcome.breakdown`: `correctness`, `routing`, `efficiency`, `quality`
  (each 0 to 1), `tasks_passed` of `tasks_total`, `skill_tokens`, `run_tokens`.

Then `tasks[]`: each task's `status`, its `graders[]` (each with `type`,
`status` and a `detail` that says what was wrong, for example "out.csv
wasn't produced" or the line that didn't match), and an `excerpt` of the
output. Hidden tasks count too.

To improve the skill, fix what the failing graders' `detail` points at,
and keep it short: tokens cost efficiency points and can break the budget
gate. If `routing` is low, the description doesn't make the skill load for
the right prompts (or loads for the wrong ones): rewrite it to say what the
skill does and when to use it. Change one thing at a time and rerun.

## Lint the skill

```sh
skillsarena lint <skill folder> --challenge <id>
```

Reports whether the skill will load, its description quality (0 to 100)
and its token count, and with `--challenge`, whether it fits that
challenge's `skill_tokens` budget. Exit 1 on errors.

## Write a challenge

```sh
skillsarena challenge new <id> --dir packs/<pack>
skillsarena challenge validate packs/<pack>
skillsarena challenge run <pack>/<id> --dir packs/<pack> --runner fake
```

`new` creates `CHALLENGE.md` (YAML frontmatter with the tasks and their
graders, then the brief), `starter/SKILL.md` and `fixtures/`. Edit them,
then `validate` until it prints no errors; it also runs the challenge with a
model that answers nothing, and a challenge that passes that is broken.
Grader types: `contains`, `not_contains`, `regex`, `equals`, `json_valid`,
`json_schema`, `json_fields`, `max_words`, `file_exists`, `command` (agent
runner only) and `llm_judge`. The format reference is at
https://skillsarena.agentskillspro.com/docs/challenge-format/.

## Publish and install

```sh
skillsarena whoami
skillsarena publish <skill folder> --json
skillsarena install @<handle>/<name>
```

`publish` uploads the skill to the arena the user is logged into (`login`
first if `whoami` says no; `login` opens a browser for the user to
approve, so let them run it). It refuses files that look like secrets
(`.env`, private keys); don't pass `--include-sensitive-files` unless the
user says so. `--private` hides it from everyone but them; `--showdown
<suite>` enters it in a Showdown. `install` puts a skill in
`.claude/skills/` (`--user` for `~/.claude/skills/`).

Always show the user the command you ran and the relevant lines of output.
