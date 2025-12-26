# Bot & Question Content

Prompt Arena leans on a rich offline dataset of puzzles paired with calibrated bot personas. The content fuels adaptive coaching, competitive ladders, and sponsor-branded scenarios.

## Content Taxonomy
- **Skill families:** Extraction, constraint-following, jailbreak defense, multi-step reasoning, creative writing, summarization, adversarial obfuscation, and tooling orchestration.
- **Difficulty tiers:** Bronze through Mythic. Each tier specifies allowed vocabulary, trick frequency, hint unlock rules, and expected solve efficiency.
- **Hidden answers:** Stored separately from prompt templates to prevent leaks; referenced via IDs during runtime and encrypted at rest.

## Adaptive Metadata
- Each puzzle carries tags for skills, emotional tone, and corporate vertical (support, legal, marketing, etc.).
- The adaptive coach engine maintains a rolling skill profile per player and selects puzzles whose tags close the largest gaps.
- Daily Brief pulls from the same pool but adds sponsor constraints (e.g., “use compliance-safe language”).

## Bot Personas
- Every puzzle optionally links to a bot definition (system prompt + behavioral knobs).
- Bots emulate consistent play styles (speed runner, cautious analyst, adversarial trickster) so human players can prepare for real-world collaborator quirks.
- Calibration runs benchmark bot strength versus internal testers, producing rating ranges used for matchmaking and ensuring sponsor-branded bots behave on-message.

## Storage & Delivery
- Authoring happens in Markdown/JSON packs committed to the repo.
- A Rust ingestion script validates schemas, encrypts hidden answers, computes embeddings for retrieval, then writes canonical rows into PostgreSQL.
- Replay-grade prompt/response blobs are bundled per puzzle and uploaded to S3 alongside metadata for quick loading, adaptive analysis, and enterprise exports.

## Analytics Feedback Loop
- After every match, telemetry is appended to Parquet fact tables.
- DuckDB queries surface puzzles with outlier win/loss splits, sponsor impression counts, and under-trained skills, informing retuning or rotation.
- Token efficiency metrics determine whether bots require new prompts or throttled hints; coach models use the same metrics to adjust future assignments.

## Operational Safety
- All hidden-answer blobs are encrypted with per-season keys before S3 upload.
- Automated linting checks guard against prompt leakage, PII, or policy violations.
- Content reviewers receive replay links, not raw prompts, allowing human oversight without widening leak surface.
