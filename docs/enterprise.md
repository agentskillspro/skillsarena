# Enterprise Playbook

Prompt Arena offers multiple on-ramps for companies that want to train, evaluate, or market to prompt engineers.

## Integration Options
- **Sponsored Daily Brief:** Provide a scenario + branding guidelines; we wrap it with hidden answers and deliver impression metrics plus anonymized performance stats.
- **Hiring Gauntlet:** Curate a pack of puzzles mirroring real workflows. Candidates opt in, complete the pack, and you receive replay bundles + analytics.
- **Training Tracks:** License access to adaptive drills targeting your internal tooling (e.g., retrieval-augmented prompts). Employees work through them in a private league.

## Data Deliverables
- DuckDB notebooks with aggregated metrics (token efficiency, solve rate, hint usage) sliced by skill family and region.
- Replay archives (Zstandard-compressed protobufs) with signed URLs so reviewers can audit real prompt attempts without touching production systems.
- Leaderboard exports with pseudonymous IDs; full identity is shared only when players consent.

## Privacy & Compliance
- Players explicitly opt into sharing data with each enterprise pack.
- Sponsor content runs in isolated namespaces so proprietary data never mixes with public puzzles.
- All exports are logged, encrypted, and expire automatically; companies must rotate credentials per engagement.

## Pricing Levers
- Flat fee for sponsored Daily Brief insertions (based on active users that day).
- Seat-based pricing for private training leagues.
- Usage-based pricing for hiring gauntlet exports (per candidate package delivered).
