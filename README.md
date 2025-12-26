# Prompt Arena

Prompt Arena is a hybrid training ground and competitive playground for prompt engineers. Inspired by Blitz chess, Wordle streaks, and asynchronous PvP puzzle ladders, it mixes fast matches with adaptive coaching so practitioners can learn, experiment, and show off. Rust powers the backend simulation server, Vue + Tailwind deliver responsive gameplay, and DuckDB analytics quantify real skill that hiring partners can trust.

## Player Value

- Build demonstrable prompt-engineering chops through adaptive drills that target real weaknesses.
- Earn public stats, certifications, and sharable replays that double as a living portfolio for job hunts.
- Explore sponsor-branded scenarios to preview what day-to-day prompting looks like inside hiring companies.

## Flagship Loops

1. **Adaptive Coach:** Personalized practice queue that learns each player’s weak spots (constraint following, jailbreak defense, etc.) and serves progressive puzzles with micro-hints. It feels like a sparring session rather than a ranked match.
2. **Blitz Reveal:** Classic head-to-head or player-vs-bot race with 60–120 seconds and a couple turns to surface the hidden answer. Fastest correct prompt wins; token efficiency and solve time break ties.
3. **Token Gauntlet:** Asynchronous ladder modeled after code-golf leaderboards. Players climb by solving curated bot puzzles with minimal tokens, giving analysts objective efficiency metrics.
4. **Daily Brief:** Wordle-style daily challenge and replay feed that keeps casual players engaged and provides bite-size content for social sharing and sponsor features.

## Progression & Rewards

- Skill XP tracks per competency and feeds into badges (e.g., “Constraint Surgeon”, “Jailbreak Shield”).
- Seasonal leagues reset each quarter, keeping leaderboards fresh while preserving historical stats in analytics exports.
- Cosmetic unlocks (UI themes, replay frames) and shareable match cards celebrate milestone wins without impacting competitive integrity.

## Technical Overview

- **Rust single binary:** Axum-based service hosting matchmaking, scoring, and replay ingestion. Diesel (or SeaORM) handles relational data and migrations.
- **Persistence:** PostgreSQL for transactional data with ORM migrations. Match transcripts stored as compressed blobs (Zstandard) in Amazon S3 for cheap archival and replay streaming.
- **Analytics:** Match events and scoring metrics exported as Parquet and queried locally via DuckDB for balance tuning, leaderboard validation, and anti-cheat sweeps.
- **Frontend:** Vue 3 + Vite + Tailwind CSS renders dual-column match UI, countdown timers, token meters, and replay viewer.

## Data + Bots

Because human concurrency will be low at launch, the service ships with a large curated database of puzzles mapped to calibrated bot personas. Bots emulate various prompt-engineering styles, and the adaptive queue selects puzzles that stretch specific competencies while keeping sessions fun.

## For Companies

- Sponsor daily challenges or seasonal events to reach a motivated practitioner base.
- License anonymized analytics (token efficiency, success rates, replay highlights) to identify talent or run hiring gauntlets.
- Embed branded puzzle packs that mirror internal workloads so applicants self-select into relevant scenarios.
- Receive signed replay bundles plus DuckDB notebooks to evaluate cohorts quickly while maintaining player privacy.

## Getting Started

1. Install Rust stable, Node.js LTS, PostgreSQL, DuckDB CLI, and the AWS CLI.
2. Clone the repository and run `cargo run --bin server` for the backend plus `pnpm dev` for the Vue client.
3. Use `cargo run --bin seed_bots` to load the puzzle/bot dataset, and `cargo run --bin export_analytics` to dump Parquet snapshots for DuckDB exploration.

See `docs/` for deeper dives into modes, architecture, and bot content.
