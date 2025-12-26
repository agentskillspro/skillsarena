# Technical Architecture

## Backend
- **Language:** Rust with a single binary housing API, adaptive queue logic, matchmaking, scoring, and replay writer.
- **Framework:** Axum + Tokio + tower layers for observability. Background jobs (daily challenge rotation, analytics exports) run within the same binary via tokio tasks.
- **ORM:** Diesel (with async adapter) or SeaORM handles migrations, schema validation, and connection pooling to PostgreSQL.

## Data Storage
- **Relational DB (PostgreSQL):** Players, bots, puzzles, adaptive skill fingerprints, leaderboards, and auth data live here. JSONB columns capture per-turn telemetry for recent matches.
- **Replay Archive (Amazon S3):** Full transcripts, prompts, and model responses are serialized as binary protobufs and compressed with Zstandard before upload. Object keys follow `season/mode/match_id.zst` for cheap retrieval and sponsor sharing.
- **Object Cache:** Redis (Elasticache in production) stores hot leaderboards, personalized queue states, and matchmaking tickets to keep latency low.

## Analytics Pipeline
- A nightly job flattens match headers + replay summaries into Parquet files. Adaptive coach performance features (skill deltas, hint usage) are appended so models can tune future assignments.
- DuckDB queries run inside CI notebooks or analyst laptops to investigate balance, detect sandbagging, quantify sponsor impressions, and power season recap dashboards.
- Derived aggregates (e.g., win streaks, prompt efficiency percentiles, hiring-readiness scores) are pushed back into PostgreSQL for fast API reads and enterprise exports.

## Frontend
- **Stack:** Vue 3, Vite, TypeScript, Tailwind CSS.
- **Features:** Dual-column prompt history, countdown timers, token meters, adaptive coach overlays, leaderboard views, replay scrubber, sponsor placements, and match summary cards exportable to social media.
- **Transport:** REST + WebSocket endpoints exposed by the Rust binary handle matchmaking, live turn streaming, adaptive recommendations, and replay playback.

## Deployment
- Containerized via Docker. The Rust binary runs as both API server and worker; cron-like jobs scheduled through Kubernetes or ECS tasks.
- S3 + CloudFront serve static assets and archived replays. The Vue client is built once and deployed to the CDN edge.
- Observability via OpenTelemetry traces, Prometheus metrics, and structured logs per match. Extra dashboards track sponsor engagement and adaptive queue health.

## Security & Compliance
- Secrets managed through AWS Secrets Manager or Vault; Rust binary pulls short-lived credentials at boot.
- Fine-grained RBAC ensures only specific services can read hidden answers or enterprise exports; S3 objects are envelope-encrypted with per-season keys.
- Audit logs capture every access to puzzle content, adaptive tuning decisions, and enterprise data pulls.
- Player PII is isolated in dedicated schemas with strict data-retention policies to simplify SOC 2 / GDPR readiness.
