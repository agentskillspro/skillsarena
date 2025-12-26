# Analytics & Exports

DuckDB + Parquet snapshots capture every match, enabling balance analysis, retention tracking, and enterprise exports.

## Data Products
- **match_fact.parquet:** One row per round with player_id, mode, puzzle_id, token_usage, correctness, hint_count, sponsor_id.
- **skill_snapshot.parquet:** Nightly mastery vector per player (skill -> score, confidence).
- **engagement_daily.parquet:** Aggregated DAU/WAU, streak counts, Daily Brief participation, sponsor impressions.

## Example Queries
```sql
-- Identify puzzles that over-index on failures
SELECT puzzle_id, mode, COUNT(*) AS attempts,
       AVG(correct::INT) AS success_rate
FROM match_fact
GROUP BY 1,2
HAVING attempts > 200 AND success_rate < 0.35
ORDER BY success_rate ASC;

-- Compute hiring readiness scores
SELECT player_id,
       AVG(CASE WHEN skill = 'constraint' THEN score END) AS constraint_score,
       AVG(CASE WHEN skill = 'reasoning' THEN score END) AS reasoning_score,
       AVG(score) AS composite
FROM skill_snapshot
WHERE updated_at >= DATE '2024-01-01'
GROUP BY 1
HAVING composite > 80;
```

## Export Workflow
1. Nightly job writes Parquet files to S3 with deterministic partitioning (`dt=YYYY-MM-DD/mode=...`).
2. DuckDB queries run inside CI or analyst notebooks; results can be materialized as CSV/JSON.
3. Enterprise exports bundle query output + relevant replays into encrypted archives with signed download links.
4. Audit logs map every export to requester, time, filters, and expiration date.

## KPI Dashboard Ideas
- Adaptive coach mastery delta per session.
- Leaderboard churn across seasons.
- Sponsor conversion funnel: impressions → starts → completions → follow-up clicks.
