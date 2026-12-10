---
id: error-triage
title: Triage production errors (and only those)
difficulty: 4
competencies: [routing, structured-output, extraction]
starter: starter
budget:
  skill_tokens: 1500
scoring:
  routing: 0.25
routing:
  distractors: [distractors/log-summary, distractors/incident-report]
  should_trigger:
    - "what kind of error is this and how bad? TypeError: Cannot read properties of undefined (reading 'id') at checkout.js:88"
    - "triage this stack trace for me"
    - "is this 500 from the payments service a P1?"
  should_not_trigger:
    - "summarise yesterday's nginx access logs"
    - "write the postmortem for last night's outage"
    - "what's the weather in Lisbon"
tasks:
  - id: null-deref
    prompt: "Triage this:\n\nTypeError: Cannot read properties of undefined (reading 'id')\n    at applyCoupon (checkout.js:88)\n    at POST /api/cart/coupon\n(seen 1,204 times in the last hour, all users on web)"
    graders:
      - type: json_schema
        schema:
          type: object
          required: [category, severity, component, summary]
          properties:
            category: {enum: [bug, config, dependency, capacity, security]}
            severity: {enum: [P1, P2, P3, P4]}
            component: {type: string}
            summary: {type: string, maxLength: 160}
      - type: json_fields
        fields:
          category: bug
          component: checkout
  - id: pool
    prompt: "Triage: 'FATAL: remaining connection slots are reserved for non-replication superuser connections' from orders-db, every few minutes since the 14:00 deploy."
    graders:
      - type: json_fields
        fields:
          category: capacity
      - type: regex
        regex: '"severity"\s*:\s*"P[12]"'
  - id: from-file
    prompt: "Triage the error in incident.log."
    files: [fixtures/incident.log]
    hidden: true
    graders:
      - type: json_fields
        fields:
          category: security
          severity: P1
---
# Triage production errors (and only those)

On-call engineers paste errors and stack traces; the skill classifies them:

```json
{"category": "bug|config|dependency|capacity|security", "severity": "P1|P2|P3|P4", "component": "...", "summary": "one line"}
```

The team already has a log-summary skill and an incident-report skill, and
your skill has to share the stage with them. It should fire for *a specific
error to triage*, and stay quiet for log summaries, postmortems and anything
else. This challenge scores routing too.
