# The adaptive engine (Coach mode)

Coach mode picks your next practice challenge for you: something at the
edge of what you can do, in the skills you're weakest at or that it knows
least about. It gives hints from your last attempt when you ask, and
awards XP. This page describes exactly what the code does:
`crates/skillsarena-core/src/adaptive.rs` (the model and the picker) and
the Coach routes in `crates/skillsarena-server/src/api/runs.rs` and
`crates/skillsarena-server/src/modes.rs`.

## What it tracks

For each player and each **competency** (the free-form tags in a
challenge's `competencies` list, such as `output-format`, `edge-cases`,
`routing`), the engine keeps a Beta(α, β) belief about the player's mastery,
stored in the `player_competencies` table:

| Value | Formula | Starts at |
|---|---|---|
| α, β | pseudo-counts of credit and misses | α = 1, β = 1 (uniform: nothing known) |
| mastery | α / (α + β) | 0.5 |
| confidence | 1 - 1 / (1 + n / 10), with n = α + β - 2 | 0 |
| uncertainty | α·β / ((α + β)² · (α + β + 1)) (the Beta variance) | 1/12 |
| attempts | number of updates | 0 |

Competencies the player has never attempted aren't stored; the engine
treats them as Beta(1, 1).

`GET /v1/coach` returns the player's competencies (mastery, confidence,
attempts), sorted weakest first, plus the open session and total XP.

## Updating after a run

When a Coach run finishes, every competency of that challenge is updated
with a **credit** between 0 and 1:

- a scored run: credit = the run's correctness (the weighted task score
  from [scoring](challenge-format.md#scoring), so partial solutions count
  partially);
- a rejected run (the skill didn't load or was over the token budget):
  credit = 0;
- a void run (something failed to run or grade): no update at all.

```text
α ← α + credit
β ← β + (1 - credit)
attempts ← attempts + 1
```

Only runs submitted through Coach (`kind = coach`) update competencies.
Daily, Ladder, head-to-head and Showdown runs don't.

## Picking the next challenge

`POST /v1/coach/next` builds the candidate list and asks the picker for
one:

1. **Candidates**: every loaded challenge whose `modes` include `coach` and
   that this instance can run (for example, challenges that need the agent
   runner are left out when it isn't enabled).
2. **Freshness**: the challenges of the player's last 5 Coach runs are
   skipped, unless that leaves nothing, in which case all candidates are
   used.
3. **Target difficulty**: from the mean mastery over all the player's
   stored competencies (0.5 if there are none):

   ```text
   target_difficulty = 1 + 4 × overall_mastery     (1 to 5)
   ```

4. **Score each candidate** (Thompson sampling). For the candidate's
   competencies (or one uniform Beta(1, 1) if it lists none):

   ```text
   sampled  = mean over its competencies of a random draw from Beta(α, β)
   learning = 1 - |sampled - 0.6|
   explore  = 0.5 × mean over its competencies of the Beta variance
   fit      = 1 - 0.3 × |difficulty - target_difficulty| / 4
   score    = learning + explore + fit
   ```

   The candidate with the highest score is chosen.

What the terms do:

- **learning** prefers challenges where the player's sampled mastery is
  near 60%: hard enough to learn from, easy enough to succeed sometimes.
  Because mastery is *sampled* rather than taken as the mean, competencies
  with little data produce widely varying draws, so the picker naturally
  tries them.
- **explore** adds a small bonus for competencies with high variance (little
  data). It is at most 0.5 × 1/12 ≈ 0.04, so it breaks near-ties rather than
  dominating.
- **fit** costs up to 0.3 for a challenge whose difficulty is far from the
  target (the maximum gap of 4 levels costs 0.3).

The pick is stored as the session's current challenge, and the session's
hint counter resets to 0. A session (`coach_sessions`) is opened on the
first `next` and stays open until `POST /v1/coach/end`.

Draws from Beta(α, β) use two Gamma draws (Marsaglia-Tsang, with the usual
boost for shapes below 1): x ~ Gamma(α), y ~ Gamma(β), sample = x / (x + y)
(0.5 if both are 0).

## Hints

`POST /v1/coach/hint` adds 1 to the session's `hints_used` and returns up to
a handful of nudges, never the answer:

1. If there's a finished attempt at the current challenge in this session,
   from the latest one:
   - up to 2 of pruf's lint errors and warnings on the skill
     (`pruf <code>: <message>`);
   - failed checks on **visible** tasks, with the check's detail
     (`Task "<id>": <detail>`), until there are 4 hints in total; hidden
     tasks are never used;
   - the first routing prompt that went to the wrong skill, with what the
     router chose and a reminder to say when to use the skill (and when not
     to).
2. Otherwise (no attempt yet), up to 2 lines from the challenge brief that
   start with `- ` (the "watch out for" list), prefixed "From the brief:".
3. If there's still nothing: "Read the visible tasks closely: what exact
   output format do the checks expect?"

## XP

Each finished, non-void Coach run adds XP to the session:

```text
base = 50 + 25 × difficulty                      (75 to 175)
xp   = 5                                          if credit ≤ 0
xp   = max(5, round(base × credit × max(0.25, 1 - 0.25 × hints_used)))   otherwise
```

Each hint costs 25% of the XP for the current challenge, down to a floor of
25%, and any attempt earns at least 5. Because `hints_used` resets when the
next challenge is picked, hints only cost XP on the challenge they were
asked for. Total XP is the sum over all the player's sessions.
