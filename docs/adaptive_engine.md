# Adaptive Engine

The adaptive coach tailors puzzles to each player’s strengths and weaknesses while keeping sessions fun and varied. This document outlines the data inputs, scoring, and safeguards.

## Data Inputs
- **Skill telemetry:** Per match we log accuracy, token usage, solve time, hint consumption, and failure causes grouped by skill tag.
- **Player context:** Current streaks, fatigue (sessions per day), and preferred difficulty.
- **Content metadata:** Puzzle skill tags, sponsor flags, verticals, expected difficulty, and hint availability.

## Processing Loop
1. **Ingest:** After every round, telemetry is appended to PostgreSQL. A streaming task updates rolling averages and confidence intervals per skill. Nightly batch jobs export data to Parquet for analytics.
2. **Diagnose:** The engine computes a mastery score (0–100) per skill using exponential moving averages plus Bayesian uncertainty so the system keeps probing under-sampled areas.
3. **Select:** When the player requests a new drill, a bandit algorithm (contextual Thompson Sampling) picks a puzzle whose skill tags maximize expected learning gain under the time budget.
4. **Assist:** Micro-hints unlock based on live performance (e.g., after two failed turns). Hints scale from gentle nudges to full strategy breakdowns.
5. **Review:** Post-match, the engine suggests follow-up content (replays, articles, sponsor case studies) matching the skills exercised.

## Safeguards
- **Variety constraints:** Hard caps prevent the engine from spamming a single puzzle family even if the model thinks it is the weakest area.
- **Difficulty ramps:** The system gradually increases difficulty when mastery scores stay high for multiple sessions but will instantly drop if the player shows fatigue.
- **Fairness:** Enterprise-branded scenarios are tagged so they never influence public leaderboards unless the player opts in, avoiding bias in hiring metrics.
- **Manual overrides:** Designers can pin specific puzzle packs during events or for QA, and these overrides are logged for auditability.

## Outputs
- Updated skill vector stored in PostgreSQL for fast retrieval.
- Coach recommendations surfaced via WebSocket API for real-time UI updates.
- DuckDB-ready snapshots that let analysts examine adaptive efficacy (e.g., average mastery delta per session).
