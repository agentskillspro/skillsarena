# Game Modes

Prompt Arena launches with hybrid loops that teach, test, and entertain. Each mode borrows pacing ideas from successful competitive games while layering adaptive tutoring so every minute feels worthwhile.

## Adaptive Coach
- **Inspiration:** Duolingo’s personalized lessons and chess.com drills that focus on specific weaknesses.
- **Setup:** Solo queue against calibrated bots. The system analyzes recent matches and serves puzzles targeting underperforming skills (e.g., constraint following or multi-step reasoning) with optional micro-hints.
- **Scoring:** Sessions award mastery XP per skill plus streak bonuses for consistent improvements. Players can replay drills to cement new techniques.
- **Why it works:** Practitioners get a low-pressure environment that still captures telemetry attractive to recruiters.

## Blitz Reveal
- **Inspiration:** Online blitz chess and Jeopardy-style buzzer questions reward quick, confident moves.
- **Setup:** Two players (or a player plus a calibrated bot) receive the exact same hidden-answer puzzle. The round is capped at 60–120 seconds and usually two prompt submissions per side.
- **Scoring:** First correct reveal wins. If both solve, the tiebreak is the lower total token count, then the faster solve time.
- **Why it works:** Speed stresses prompt clarity. Limited turns prevent brute forcing and highlight players who can diagnose instructions instantly.

## Token Gauntlet
- **Inspiration:** Code golf, Wordle streaks, and asynchronous ladder games like Clash Royale’s seasonal leaderboards.
- **Setup:** Solo queue against a ladder of bot-authored puzzles. Each puzzle family targets a different prompt-engineering skill (extraction, reasoning, jailbreak defense, etc.).
- **Scoring:** Every match produces a token-efficiency score = correctness multiplier – (token usage penalty). Ratings adjust via an Elo-like system that encourages repeated climbs.
- **Why it works:** Even without live opponents, players compare efficiency on global leaderboards and replays. Companies can sponsor tiers or use the metrics as hiring signals.

## Daily Brief
- **Inspiration:** Wordle/Daily Mini crosswords that encourage short, habitual sessions.
- **Setup:** Everyone worldwide receives the same challenge once per day plus an optional sponsored twist. Replays are shareable, encouraging organic spread.
- **Scoring:** Completion unlocks cosmetics, sponsor perks, or leaderboard points. Efficient solves surface in highlight reels.
- **Why it works:** Keeps the community active, provides high-visibility inventory for advertisers, and feeds DuckDB analytics with comparable samples.

## Shared Constraints
- Strict timeboxes and small turn counts keep sessions snack-sized.
- Automatic replay capture enables post-game analysis, coaching overlays, and moderation.
- Bot fallbacks ensure every queue pops instantly, mirroring the always-on feel of puzzle hits like Duolingo leagues.
- Progression layers (skill XP, seasonal badges, cosmetic unlocks) sit on top of every mode to maintain long-term motivation without complicating rulesets.
