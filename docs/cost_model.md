# Cost Model

High-level monthly cost estimate for running Prompt Arena assuming cloud deployment on AWS and a mix of ad/sponsor revenue.

## Baseline Infrastructure (monthly)
- **Compute:**
  - Rust backend on ECS/Fargate or k8s: 2 containers × 4 vCPU / 8 GB for HA (~$350).
  - Background workers / analytics jobs: 1 container × 2 vCPU / 4 GB (~$90).
  - Frontend hosting (CloudFront + S3): ~$50.
- **Databases & Storage:**
  - PostgreSQL (RDS db.r6g.large with Multi-AZ): ~$600.
  - Redis cache (Elasticache r6g.large): ~$180.
  - S3 storage for replays/parquet (5 TB @ $0.023/GB): ~$115.
  - Data transfer + CloudFront egress: ~$200 (varies with replay traffic).
- **Observability:**
  - Managed Prometheus/Grafana or Datadog basic tier: ~$200.

**Subtotal:** ~$1.8k / month (before people costs).

## Content & Operations
- Puzzle authoring + review (contractors): assume 2 part-time creators @ $3k each = $6k.
- Moderation/community management: $3k.
- Sponsorship account management / sales ops: $4k.
- Total content & ops: ~$13k.

## Total Run Rate
~$15k / month (infra + ops). Headcount salaries for core team (engineers/design) excluded—treat as investment.

## Revenue Streams
- **Sponsored Daily Brief:** $2k per insertion (est. 4 per month) = $8k.
- **Hiring Gauntlet packages:** $500 per candidate batch, 10 batches/month = $5k.
- **Private training leagues:** $25 per seat/month, 200 seats = $5k.
- **Display ads / affiliate placements:** $1 CPM, 1M impressions = $1k.

**Estimated revenue:** ~$19k / month (variable).

## Breakeven Outlook
- With the above mix, monthly revenue (~$19k) covers operating costs (~$15k) leaving ~$4k margin for reinvestment.
- Upside levers: raise sponsor pricing as DAUs grow, introduce premium player subscriptions for advanced analytics, or bundle enterprise SLAs.

## Sensitivity Considerations
- Replay storage grows quickly; every 1 TB adds ~$23 storage + ~$5 Glacier backup. Consider lifecycle policies.
- Model API costs (if using paid LLM inference) are excluded; hosting an open-weight model or negotiating enterprise credits is key.
- Sponsorship revenue is lumpy—maintain 3-6 months runway.
