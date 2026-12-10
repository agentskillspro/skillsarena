# Game modes

skillsarena has five ways to play. In every one of them you write a SKILL.md
for a challenge, skillsarena runs it on the challenge's tasks and scores it
from 0 to 1000 (see [challenge-format.md](challenge-format.md) for how a
challenge is graded). The modes differ in which challenge you get, how many
tries you have, and what your score moves.

A challenge appears in a mode only if its `modes` list includes it (no
`modes` means all five) and the instance has a runner that can play it.
Daily and Head-to-head also leave out challenges that need the agent runner,
so they always run on the model API.

Some rules apply everywhere:

- A run is **scored**, **rejected** (the skill failed the gate: pruf says it
  won't load, or it's over the challenge's `skill_tokens` budget) or
  **void** (something failed to run or grade). Void runs earn nothing and
  never change a rating.
- You can have at most 4 runs queued or running at once.
- Runs use `SKILLSARENA_PLAY_SAMPLES` samples per task (default 1); scores
  average over samples.
- Daily token budgets (`SKILLSARENA_BUDGET_TOKENS_PER_DAY`,
  `SKILLSARENA_BUDGET_TOKENS_PER_USER_PER_DAY`) stop new runs until midnight
  UTC once spent.
- Ratings use Elo. Everyone starts at **1200** and nobody drops below 100.
  The K factor is 40 for your first 10 rated games, 20 up to 100 games, then
  10. Tiers: Bronze (below 1000), Silver (1000), Gold (1200), Platinum
  (1400), Diamond (1600), Master (1800), Grandmaster (2000).
- Leaderboards on a challenge page show each person's best scored run in
  any mode except Showdown.

## Daily

One challenge a day for everyone on the instance, a few attempts each, and a
leaderboard for the day.

- **Which challenge:** the first time anyone opens the Daily on a given UTC
  day, the server picks one from the Daily pool (playable challenges that
  don't need the agent runner), using a hash of the instance's id and the
  date, and stores it. Everyone gets the same challenge all day, and it
  doesn't change if challenges are reloaded later that day.
- **Attempts:** `SKILLSARENA_DAILY_ATTEMPTS` per person per day (default 5).
  Every submission counts, including rejected and void ones. A new Daily
  starts at midnight UTC.
- **Leaderboard:** your best scored run of the day. Ties go to whoever got a
  scored run in first. `GET /v1/daily/leaderboard?day=YYYY-MM-DD` shows any
  past day.
- **Ratings:** none. The Daily is for the leaderboard.

API: `GET /v1/daily`, `POST /v1/daily/submit`, `GET /v1/daily/leaderboard`.

## Ladder

A rating that goes up when your skills beat what the challenge's difficulty
predicts, and down when they don't.

- **Which challenge:** `GET /v1/ladder` suggests one at your level: the
  difficulty closest to `round((rating - 800) / 200) + 1` (clamped to 1-5),
  skipping your last 3 Ladder challenges when possible, chosen at random
  among equally close ones. You can submit to any Ladder challenge.
- **How the rating moves:** each challenge plays at a fixed rating from its
  difficulty: 800, 1000, 1200, 1400 or 1600 for difficulty 1 to 5. Your
  result is your points divided by 1000, so it is graded, not win or lose:

  ```text
  expected = 1 / (1 + 10^((challenge_rating - your_rating) / 400))
  change   = round(K × (points / 1000 - expected))
  ```

  A near-perfect run on a hard challenge moves you more than a scrape on an
  easy one. A run that raised your rating counts as a win in your record,
  one that lowered it as a loss.
- **What counts:** every scored Ladder run, including repeats of the same
  challenge. Rejected and void runs don't change your rating.

API: `GET /v1/ladder` (your rating, tier, peak, the suggested challenge and
your last 30 changes), `POST /v1/ladder/submit`,
`GET /v1/leaderboards/ladder`.

## Head-to-head

Two people get the same challenge and a clock. Submit as often as you like;
your best run counts. When time is up, the better best wins.

- **Matchmaking:** join the queue over the WebSocket (`/v1/live/ws`). Every 2
  seconds the server pairs people whose head-to-head ratings are within a
  window that starts at 100 points and widens by 50 for every 5 seconds
  they've waited. The challenge is picked at random from the playable Live
  challenges that don't need the agent runner.
- **Ghosts:** internal arenas are small, so after 20 seconds with nobody to
  play you get a ghost (unless you joined with `ghost_ok: false`): someone
  else's best scored run on a Live challenge, shown as `@handle (ghost)`.
  Its points are fixed; you're racing them. If there are no stored runs to
  replay yet, you're told to play a Daily or Ladder challenge first.
- **The clock:** `SKILLSARENA_LIVE_MINUTES` (default 10). You see your
  opponent's attempt count and best score as they happen, not their skill.
- **The end:** the match ends when the clock runs out, when both players
  lock in (`lock_in`), or as soon as either player leaves. The higher best
  score wins; equal bests are a draw. Runs still in progress when the match
  ends don't count for it.
- **Ratings:** matches between two people are rated: a separate `live`
  rating, updated with the pairwise Elo rule, each side with its own K.
  Ghost matches are unrated.

Matches are kept in memory while they run (one server process; see
[architecture.md](architecture.md#one-replica)) and recorded in
`live_matches`. A server restart ends active matches without a result.

API: `GET /v1/live` (queue size, active matches, the head-to-head
leaderboard and recent matches), `GET /v1/leaderboards/live`, and the
WebSocket messages `join_queue`, `leave_queue`, `submit`, `lock_in`,
`leave` (client) and `queued`, `match_found`, `run_started`, `run_result`,
`opponent_progress`, `no_opponent`, `match_ended`, `error` (server).

## Coach

Practice that adapts: the coach picks the challenge most likely to teach you
something, and gives hints when you're stuck.

- **Which challenge:** `POST /v1/coach/next` starts a session (or continues
  your open one) and picks the next Coach challenge with the adaptive engine:
  a Thompson-sampling draw over your mastery of each competency, aiming for
  challenges you'd pass about 60% of the time, with a bonus for
  competencies it knows little about and a preference for difficulty that
  matches your overall mastery. Your last 5 Coach challenges are skipped
  when possible. See [adaptive_engine.md](adaptive_engine.md).
- **What it learns:** after each Coach run, every competency the challenge
  exercises is updated with your run's correctness (0 to 1, so partial
  solutions count partially). A rejected run counts as 0; a void run is
  ignored.
- **Hints:** `POST /v1/coach/hint` gives up to 4 nudges built from your last
  attempt on the current challenge: the first pruf lint problems in your
  SKILL.md, the checks that failed on visible tasks (never hidden ones), and
  a routing prompt that went to the wrong skill. Before your first attempt it
  quotes the brief's bullet points. It never shows the answer.
- **XP:** each attempt earns `(50 + 25 × difficulty) × correctness`, minus
  25% per hint used on that challenge (never below a quarter), and at least
  5. A run with no correctness earns 5 for trying. Hints reset when you move
  to the next challenge.
- **Ratings:** none. Your competency map and total XP are on your profile.

API: `GET /v1/coach` (your competencies from weakest to strongest, the open
session and total XP), `POST /v1/coach/next`, `POST /v1/coach/submit`,
`POST /v1/coach/hint`, `POST /v1/coach/end`.

## Showdown

Which of our skills is actually best? Published skills compete on suites of
challenges, and each skill gets its own rating per suite.

- **Suites:** at first boot the server creates one suite per Showdown
  challenge, with id `<pack>.<challenge>` (for example `core.unit-tests`).
  Admins can add suites of several challenges
  (`POST /v1/admin/showdown/suites`) and close or rename any
  (`PATCH /v1/admin/showdown/suites/:id`).
- **Entering:** publish with `skillsarena publish --showdown <suite>,...`,
  or enter an already-published skill (`POST
  /v1/skills/@handle/name/showdown`). Only internal skills can enter (not
  private ones), and the latest non-yanked version is the one that plays.
  Publishing an internal skill also enters it, automatically, in every
  suite an earlier version was in (the new version takes over the entry)
  and in an open suite named after the skill (a skill named `unit-tests`
  enters `core.unit-tests`).
  Entering runs that version on every challenge in the suite with
  `SKILLSARENA_SHOWDOWN_SAMPLES` samples per task (default 3), so one lucky
  reply doesn't decide anything. Entering a new version replaces your
  skill's previous entry in that suite.
- **Score:** when all of the entry's runs are in, its suite score is the
  mean of their points. If any run errored or was void, the entry is void
  and plays no games.
- **Games:** a scored entry then plays one rated game against each of up to
  8 other scored entries in the suite, the ones closest to it in rating.
  Games compare the stored suite scores, so they cost no model calls.
  Scores within 2% of each other are a draw. Both skills' ratings move by
  the pairwise Elo rule, each with its own K.
- **Ratings belong to the skill** (`@handle/name`) in that suite, not to a
  version, so a new version carries the skill's rating forward and plays
  new games.
- **Caching:** results are cached by skill content, challenge, runner, judge
  and sample count, so re-entering an unchanged skill reuses its results.
- **Leaderboard:** by rating, then suite score.

`SKILLSARENA_SHOWDOWN_ENABLED=false` turns Showdown off.

API: `GET /v1/showdown` (suites), `GET /v1/showdown/:suite` (leaderboard and
the last 25 games), `POST /v1/skills/:handle/:name/showdown`.

## Practice

Outside the five modes, `POST /v1/runs` runs a skill on any challenge with
no limits beyond the shared ones above. It doesn't touch ratings, but a
scored practice run does appear on the challenge's leaderboard.
`skillsarena challenge run` does the same on your machine without a server.
