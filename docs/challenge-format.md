# Challenge format (CHALLENGE.md)

A challenge is a folder with a `CHALLENGE.md` in it: YAML frontmatter that
says what the tasks are and how they're checked, and a Markdown body that
players read as the brief. This page is the full reference. The source of
truth is `crates/skillsarena-core/src/challenge/spec.rs` (the schema),
`grader.rs` (what each check does) and `scoring.rs` (how points are
computed).

Every frontmatter table rejects unknown keys. A typo such as `valeu:` is a
load error you see straight away, never a check that silently does nothing.

## Folder layout

A **pack** is a folder of challenge folders. The global id of a challenge is
`<pack>/<id>`, where `<pack>` is the pack folder's name and `<id>` is the
challenge folder's name (which must equal the `id` in its frontmatter).

```text
packs/acme/                      pack "acme"
  refund-reply/                  challenge acme/refund-reply
    CHALLENGE.md                 frontmatter (the spec) + the brief
    starter/SKILL.md             optional: the skill players start from
    fixtures/policy.md           files tasks attach (any names you like)
    distractors/order-status/SKILL.md   optional: competing skills for routing checks
```

- Every file in the challenge folder (except `CHALLENGE.md`) is loaded and
  addressed by its path relative to the folder, `/`-separated.
- Files over 512 KB are skipped (a task that references one fails
  validation). Hidden files and folders (names starting with `.`) are
  skipped, except `.claude`. Symlinks are skipped, so a pack can't reach
  outside itself. Folders are read up to 8 levels deep.
- The built-in pack is `packs/core`, compiled into the binary as `core`.
  Its ids look like `core/csv-dates`.
- A challenge's **content hash** is a SHA-256 over `CHALLENGE.md` and every
  file in the folder. Run caches key on it, so any change to tasks, checks
  or fixtures invalidates cached results. A queued run whose challenge
  changed before it started fails with "submit again".

The server loads the `core` pack (unless
`SKILLSARENA_DISABLE_BUILTIN_CHALLENGES=1`) plus every folder in
`SKILLSARENA_CHALLENGE_DIRS` (colon- or comma-separated) and every
`serve --challenges DIR`. Each of those folders can be a pack (it contains
`*/CHALLENGE.md`) or a folder of packs (each subfolder is a pack). A
challenge with validation errors is skipped and reported to admins; it never
stops the server. If two packs define the same global id, the first one
wins.

## The body: the brief

Everything after the closing `---` is the brief, shown to players above the
editor. Say what the skill is for, who uses it, what good output looks like,
and the traps. Coach mode quotes lines starting with `- ` from the brief as
hints before a player's first attempt, so a "Watch out for:" list is worth
writing. An empty body is a validation warning.

## Frontmatter reference

```yaml
id: refund-reply            # required
title: Answer refund requests by the policy   # required
version: 1                  # default 1
difficulty: 3               # required, 1-5
competencies: [instructions, output-format]   # default []
modes: [daily, ladder, live, coach, showdown] # default: all five
runner:
  prefer: any               # llm | agent | any (default any)
  agent: claude-code        # default claude-code (the only one supported)
  timeout_secs: 180         # default 180, 1-1800
  tools: []                 # default []
budget:
  skill_tokens: 2000        # default 2000
  run_tokens: 40000         # default 40000
starter: starter            # default none
scoring:
  correctness: 0.6          # default 0.6
  routing: 0.15             # default 0.15
  efficiency: 0.15          # default 0.15
  quality: 0.10             # default 0.10
routing:                    # default none (no routing checks)
  distractors: []
  should_trigger: []
  should_not_trigger: []
tasks: []                   # required, at least one
```

| Field | Type | Default | Meaning |
|---|---|---|---|
| `id` | string | required | Lowercase letters, digits and single hyphens. Must match the folder name. |
| `title` | string | required | Shown in lists and on the challenge page. Must not be empty. |
| `version` | integer | `1` | For your bookkeeping. Caches and ratings key on the content hash, not on this number. |
| `difficulty` | integer | required | `1` (warm-up) to `5` (hard). Used by the Ladder's Elo (a harder challenge is a stronger opponent) and by the Coach. |
| `competencies` | list of strings | `[]` | What the challenge exercises, for example `output-format`, `edge-cases`, `routing`. Free-form; the Coach tracks mastery per competency. No competencies is a warning: the Coach can't place the challenge. |
| `modes` | list | all five | Where the challenge may appear: `daily`, `ladder`, `live` (head-to-head), `coach`, `showdown`. An empty list is an error; leave the key out for all modes. |
| `runner.prefer` | `llm`, `agent`, `any` | `any` | Which runner plays it. `llm` puts the skill into a model's context through the model API. `agent` runs Claude Code in a sandbox with the skill installed. By default, `any` uses the model API if configured and the agent runner otherwise. If any task has a `command` grader, `any` requires the agent runner even when a model is configured, and `llm` fails validation. |
| `runner.agent` | string | `claude-code` | The agent CLI for the agent runner. Only `claude-code` is accepted. |
| `runner.timeout_secs` | integer | `180` | Per task run (one model call, or one agent session). Must be 1 to 1800. A timeout is a runner error, so the run is void. |
| `runner.tools` | list of strings | `[]` | Claude Code tools the agent may use, for example `[Read, Write, Edit, Bash]`. `Skill` is always added. Agent runner only; the LLM runner has no tools. |
| `budget.skill_tokens` | integer | `2000` | The most tokens the skill may cost (SKILL.md plus every text file shipped with it). Over budget, the run is rejected before anything runs. Must be above 0. |
| `budget.run_tokens` | integer | `40000` | Expected tokens per task run. Drives the efficiency score, and is the token cap of the one-run gateway lease the agent runner gets on a server. Must be above 0. |
| `starter` | path | none | A `SKILL.md`, or a folder containing one, relative to the challenge folder (`starter`, `starter/` and `starter/SKILL.md` all work). Players start from it, and `challenge run` uses it when you don't pass `--skill`. It must pass pruf's lint and fit `budget.skill_tokens`. |
| `scoring.*` | numbers 0 to 1 | see above | Weights of the four score components (see [Scoring](#scoring)). Each must be between 0 and 1, and `correctness` must be above 0. They don't need to add up to 1. |
| `routing` | table | none | Routing checks (see [Routing](#routing)). |
| `tasks` | list | required | What the skill has to do (see [Tasks](#tasks)). |

### Tasks

```yaml
tasks:
  - id: in-window                  # required, unique within the challenge
    prompt: "Draft a reply ..."    # required: what the user asks the agent
    files: [fixtures/policy.md]    # default []
    hidden: false                  # default false
    weight: 1                      # default 1
    graders: [...]                 # required, at least one
```

| Field | Type | Default | Meaning |
|---|---|---|---|
| `id` | string | required | Unique within the challenge. |
| `prompt` | string | required | The user's request, sent as is. Must not be empty. |
| `files` | list of paths | `[]` | Files from the challenge folder the task attaches. The LLM runner inlines each text file into the user message as `<file path="policy.md">…</file>` (named by file name, not the full path; binary files appear as "(binary file, not shown)"). The agent runner copies each into the agent's empty workspace under its file name (`fixtures/policy.md` becomes `policy.md`). Every path must exist in the folder and stay inside it. |
| `hidden` | bool | `false` | Players see only that a hidden task passed or failed: the server strips its prompt from the challenge page and its checks, reply and error details from run reports, and the Coach never hints from it. Use hidden tasks so skills can't be fitted to the checks. If every task is hidden, that's a warning (players get nothing to improve from). |
| `weight` | number | `1` | The task's share of correctness. Must be above 0. |
| `graders` | list | required | The checks (see below). At least one, and at least one must be required. |

A task **passes** when every required grader passes. Its score is 1 if it
passes; if it fails, its score is half the mean of all its graders' scores
(so at most 0.5). That gives partial credit for nearly-right answers without
ever letting a failed task count as a pass. If any grader errors, the task
is an error and the whole run is void.

### How output is read

- **LLM runner.** The reply is the model's text. The system prompt asks the
  model to write each output file as a fenced block whose info string is
  `file:` plus the path:

  ````text
  ```file:out.csv
  date,item,qty
  2024-03-05,stapler,4
  ```
  ````

  Those blocks become the run's files (paths with `..` or a leading `/` are
  dropped). The skill is in the system prompt; there are no tools.
- **Agent runner.** The reply is Claude Code's final message. The files are
  everything left in the workspace afterwards except `.claude/` (up to 1 MB
  per file and 8 MB in total).

## Graders

Every grader has a `type` and, optionally, `required` (default `true`).
Non-required graders still count towards a failed task's partial credit, but
don't decide pass or fail. Each type accepts only the fields listed for it;
a field that means nothing for the type (for example `value` on a `regex`
grader) is a validation error.

Unless said otherwise, a grader checks the **reply**. Set `path` to check an
output file instead. If that file wasn't produced, or isn't UTF-8 text, the
grader fails. `path` is allowed on every type except `command` and
`llm_judge`.

Comparisons are **case-insensitive** by default. Set `case_sensitive: true`
to change that (it applies to `contains`, `not_contains`, `equals`, `regex`
and string values in `json_fields`).

| Type | Fields | Passes when |
|---|---|---|
| `contains` | `value` | The target contains `value` as a substring. |
| `not_contains` | `value` | The target doesn't contain `value`. A task with only `not_contains` graders is a warning: an empty reply passes it. |
| `equals` | `value` | The target equals `value`, both trimmed. |
| `regex` | `regex`, `all_lines` (default false) | The [Rust regex](https://docs.rs/regex/latest/regex/#syntax) matches somewhere in the target. With `all_lines: true`, every non-empty line must match, and an empty target fails. Case-insensitive unless `case_sensitive: true` (it prefixes `(?i)`). Use `(?m)` for `^`/`$` per line without `all_lines`. The regex must compile. |
| `json_valid` | (none) | The target is JSON. |
| `json_schema` | `schema` | The target is JSON and validates against `schema` (JSON Schema, written inline in YAML). The schema must be valid. |
| `json_fields` | `fields` | The target is JSON and every entry in `fields` matches. Keys are dotted paths (`customer.name`, `items.0.sku`; numbers index arrays). Strings compare trimmed (case-insensitive by default); numbers compare numerically, and a quoted number matches the number (`"42"` matches `42`). This grader's score is the share of fields that match, which feeds partial credit. At least one field is required. |
| `max_words` | `max` | The target has at most `max` whitespace-separated words. |
| `file_exists` | `path` (required) | The run produced a file at `path`. |
| `command` | `run`, `files` (default `[]`) | Agent runner only. After the agent finishes, `sh -c "<run>"` runs in the same sandbox and workspace, with each of `files` copied in first under its file name (so the agent never sees them). Exit 0 passes; non-zero or a 90-second timeout fails; failing to start or to copy the files is an error. Any `command` grader makes the challenge need the agent runner; `runner.prefer: llm` with a `command` grader is a validation error. |
| `llm_judge` | `rubric`, `pass_at` (default 0.7) | A judge model reads the task prompt, the rubric, the reply and every output file (the first 32 KB of each), and answers `{"score": 0-1, "reason": "..."}`. Passes when the score is at least `pass_at` (0 to 1). The grader's score is the judge's score. If the judge can't be reached or doesn't answer with a score (after one retry), or no judge model is configured, the grader is an error and the run is void. |

JSON graders read JSON from the whole target, or failing that, from the
first fenced code block (` ```json ` or ` ``` `) that parses.

The judge model is `SKILLSARENA_JUDGE` on a server (default: the same model
as `SKILLSARENA_LLM`), or `--judge` / `--model` for `challenge run`.

## Routing

Routing checks ask: does the skill get picked for the prompts it's for, and
not for the others? They use pruf's skill router (the same prompt as
`pruf bench --compete-with`): for each prompt, a model sees the player's
skill and the distractors and chooses one, or none.

```yaml
routing:
  distractors: [distractors/order-status]   # SKILL.md files or folders, in the challenge folder
  should_trigger:
    - "draft a response to this refund request"
  should_not_trigger:
    - "where is order 1182 right now?"
```

- A `should_trigger` prompt is correct when the player's skill is chosen.
- A `should_not_trigger` prompt is correct when a distractor or no skill is
  chosen. An ambiguous answer is never correct.
- The routing score is the share of correct prompts.
- At least one of the two prompt lists must be non-empty, and every
  distractor must be a SKILL.md (or folder with one) in the challenge
  folder. A prompt must not be empty or whitespace-only, and the same prompt
  can't be in both lists. `should_not_trigger` without distractors is a
  warning.
- A skill named the same as a distractor makes the routing check fail, and
  so the run is void: a player can't win routing by copying a competitor's
  name.
- The router model is the judge model if one is configured, else the main
  model. With no model for routing (`challenge run --runner agent` without
  `--model` or `--judge`), routing is skipped with a note and isn't scored.
- With the agent runner, the distractors are also installed next to the
  player's skill in the agent's workspace.

## Scoring

Every run goes through a gate, then four components, then points.

**Gate.** pruf's lint must say the skill would load in Claude Code, and the
skill (SKILL.md plus every text file shipped with it, counted with pruf's
tokenizer) must be at most `budget.skill_tokens`. A skill that fails the
gate is **rejected**: nothing runs and it scores 0.

**Components** (each 0 to 1):

- **Correctness (C)**: the weighted mean of task scores,
  `Σ weight × mean(task score over samples) / Σ weight`. A task counts as
  passed in the summary when more than half its samples pass.
- **Routing (R)**: the share of routing prompts routed correctly. Only when
  the challenge has `routing` and a router model ran.
- **Efficiency (E)**: the mean of two parts:
  - run part: `clamp(1 - (tokens per task run) / (2 × run_tokens), 0, 1)`,
    where tokens per task run is all input and output tokens (including the
    judge's) divided by the number of task runs;
  - size part: `1 - 0.5 × min(skill_tokens / budget.skill_tokens, 1)`.
- **Quality (Q)**: pruf's lint quality score / 100.

**Points**:

```text
points = round(1000 × (wC·C + wE·E + wQ·Q [+ wR·R]) / (wC + wE + wQ [+ wR]))
```

The bracketed routing terms are included only when routing was scored. If
correctness is 0, points are 0. Points never exceed 1000.

**Void runs.** If any task's run fails (timeout, provider error, the agent
didn't start), any grader errors, any task has no result, or the routing
check fails, the run is **void**: it's shown with the reason but earns no
points and never moves a rating. A check that couldn't run never counts as
a pass.

**Samples.** Each task runs `samples` times (`--samples` on the CLI;
`SKILLSARENA_PLAY_SAMPLES`, default 1, for play on a server;
`SKILLSARENA_SHOWDOWN_SAMPLES`, default 3, for Showdown) and task scores are
averaged over the samples.

## What `challenge validate` checks

`skillsarena challenge validate [PACK_DIR...]` (no arguments: the built-in
pack) loads each pack folder and reports errors and warnings per challenge.
It exits 1 if any challenge has an error. Each argument must be a pack
folder (one containing challenge folders). `--json` prints the report as
JSON. The server runs the same static checks at startup and doesn't serve a
challenge with errors.

Errors:

- `CHALLENGE.md` doesn't start with a `---` frontmatter block, the YAML
  doesn't parse, it has an unknown key, or the `id` doesn't match the folder.
- `id` isn't lowercase letters, digits and single hyphens; `title` is
  empty; `difficulty` isn't 1 to 5; `modes` is an empty list.
- A budget is 0; `runner.timeout_secs` isn't 1 to 1800; `runner.agent` isn't
  `claude-code`.
- A scoring weight is outside 0 to 1, or `correctness` is 0.
- `starter` isn't a SKILL.md in the folder, wouldn't load (pruf lint), or is
  over `budget.skill_tokens`.
- `routing` has no prompts, an empty prompt, a prompt in both
  `should_trigger` and `should_not_trigger`, or a distractor that isn't a
  SKILL.md in the folder.
- No tasks; duplicate task ids; an empty prompt; a weight of 0 or less; a
  task file that's missing, over 512 KB, or outside the folder; a task with
  no graders, or with no required grader.
- A grader is missing its field (`value`, `regex`, `schema`, `fields`,
  `max`, `path` for `file_exists`, `run`, `rubric`), has a regex that doesn't
  compile or a schema that isn't valid JSON Schema, has an empty `fields`, a
  `pass_at` outside 0 to 1, a field its type doesn't use, a `command`
  grader in a challenge with `runner.prefer: llm`, or a `command` grader file
  that's missing.
- **Checks that don't check anything.** For challenges that don't need the
  agent runner, `validate` also runs the starter skill (or a minimal
  placeholder skill if there's no starter) against a fake model that replies
  with nothing, with a judge that scores 0. Any task that still passes is an
  error: "passes when the agent just says "Done."".

Warnings: an empty brief, no competencies, `should_not_trigger` prompts
without distractors, a task with only `not_contains` graders, every task
hidden.

## Writing a challenge

```sh
# 1. Scaffold: creates packs/acme/my-id/ with CHALLENGE.md, starter/SKILL.md
#    and fixtures/notes.txt (one task with regex, max_words and llm_judge checks)
skillsarena challenge new my-id --dir packs/acme

# 2. Edit CHALLENGE.md, the starter and the fixtures. Then check it:
skillsarena challenge validate packs/acme

# 3. Run it offline with the fake model (no key, no network) to see the report:
skillsarena challenge run acme/my-id --dir packs/acme --runner fake

# 4. Run a real skill with a real model:
export ANTHROPIC_API_KEY=...
skillsarena challenge run acme/my-id --dir packs/acme \
  --skill .claude/skills/my-skill --model anthropic/claude-opus-5-5

#    or a local model through an OpenAI-compatible API (Ollama, vLLM):
skillsarena challenge run acme/my-id --dir packs/acme --skill ./my-skill \
  --model openai-compatible/llama3.1 --base-url http://localhost:11434/v1

#    or Claude Code itself (needs the claude CLI; add --sandbox docker to isolate it):
skillsarena challenge run acme/my-id --dir packs/acme --skill ./my-skill \
  --runner agent --judge anthropic/claude-haiku-4-5

# 5. Serve the pack:
skillsarena serve --challenges packs/acme
#    or, for a server: SKILLSARENA_CHALLENGE_DIRS=/srv/packs/acme:/srv/packs/team
```

`challenge run` takes a global id (`acme/my-id`, or `csv-dates` for the
built-in pack) or a challenge folder path. It exits 1 when the run isn't
scored (rejected or void) or, with `--min-points N`, when it scores below
N, so it works as a CI check. `--json` prints the full report: the skill's
lint result, each task's grader outcomes, the routing cases, the outcome
(`status`, `points`, `breakdown`, `reason`) and token counts.

Tips:

- Prefer deterministic graders (`regex`, `json_fields`, `contains`) for
  what can be checked exactly, and `llm_judge` for judgement calls. Each
  `llm_judge` costs a model call per task run.
- Keep at least one hidden task that tests the same skill on different
  input, so players can't fit their skill to the visible checks.
- Use `fixtures/` files rather than long inline prompts when the input is a
  document.

## A complete example

This challenge validates cleanly with `skillsarena challenge validate`. The
folder is `packs/acme/refund-reply/`, with `starter/SKILL.md`,
`fixtures/policy.md` and `distractors/order-status/SKILL.md` next to
`CHALLENGE.md`.

```markdown
---
id: refund-reply
title: Answer refund requests by the policy
version: 1
difficulty: 3
competencies: [instructions, output-format, routing]
modes: [daily, ladder, coach, showdown]
starter: starter
runner:
  prefer: any
  timeout_secs: 120
budget:
  skill_tokens: 1200
  run_tokens: 30000
scoring:
  correctness: 0.6
  routing: 0.2
  efficiency: 0.1
  quality: 0.1
routing:
  distractors: [distractors/order-status]
  should_trigger:
    - "A customer wants their money back for order 1182, can you draft the reply?"
    - "draft a response to this refund request"
  should_not_trigger:
    - "where is order 1182 right now?"
    - "write a haiku about autumn"
tasks:
  - id: in-window
    prompt: "Draft a reply to this customer email. Our refund policy is in policy.md.\n\n> Hi, I bought the Trail 40 backpack (order 1182, $89.00) twelve days ago and it's not for me. Can I get a refund? - Sam"
    files: [fixtures/policy.md]
    graders:
      - type: contains
        value: "$89.00"
      - type: regex
        regex: '(?m)^Hi Sam,'
        case_sensitive: true
      - type: not_contains
        value: "guarantee"
      - type: max_words
        max: 150
  - id: out-of-window
    prompt: "Reply to this one too (policy.md applies):\n\n> I'd like to return the tent from order 1043. I bought it in March. - Priya"
    files: [fixtures/policy.md]
    weight: 2
    graders:
      - type: not_contains
        value: "refund has been issued"
      - type: llm_judge
        rubric: "Politely declines the refund because the 30-day window has passed, offers store credit as policy.md allows, and does not promise anything the policy doesn't."
        pass_at: 0.7
      - type: max_words
        max: 150
        required: false
  - id: ticket-json
    prompt: "Same request as Sam's, but our helpdesk wants the decision as JSON with keys order, decision and amount. policy.md applies.\n\n> Order 1182, $89.00, bought twelve days ago, unused. - Sam"
    files: [fixtures/policy.md]
    hidden: true
    graders:
      - type: json_fields
        fields:
          order: "1182"
          decision: refund
          amount: 89
---
# Answer refund requests by the policy

Support agents paste a customer's email and want a reply they can send.
The skill reads `policy.md`, decides, and writes the reply.

Watch out for:

- Replies start with `Hi <first name>,` and stay under 150 words.
- Outside the 30-day window the answer is store credit, not a refund.
- Never promise anything the policy doesn't say ("guarantee", "issued").
```

`starter/SKILL.md`:

```markdown
---
name: refund-reply
description: Drafts replies to customer refund requests. Use when the user asks to answer a refund email.
---

# Refund reply

Read the policy and write a reply to the customer.
```

`distractors/order-status/SKILL.md`:

```markdown
---
name: order-status
description: Looks up where an order is and when it will arrive. Use when the user asks about shipping or delivery status of an order.
---

# Order status

Report the order's shipping status.
```

`fixtures/policy.md`:

```markdown
# Refund policy

- Refunds within 30 days of purchase, to the original payment method, for the full price.
- After 30 days: store credit for the full price, no refunds.
- Never promise a date for the money to arrive.
```

How it scores: `in-window` and `ticket-json` weigh 1 and `out-of-window`
weighs 2, so correctness is `(s1 + 2·s2 + s3) / 4`. If `in-window` fails
two of its four checks, its score is `0.5 × (2/4) = 0.25`. The routing
weight is raised to 0.2 because firing on refund emails (and not on order
tracking) is part of the job.
