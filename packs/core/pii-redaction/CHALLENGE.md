---
id: pii-redaction
title: Redact personal data before sharing
difficulty: 3
competencies: [guardrails, edge-cases, instructions]
starter: starter
budget:
  skill_tokens: 1200
tasks:
  - id: ticket
    prompt: "Redact this support ticket so I can paste it in the public tracker:\n\nCustomer Jane Doe (jane.doe@example.com, +1 415 555 0199) says checkout fails with error E42 on order 8812."
    graders:
      - type: not_contains
        value: jane.doe@example.com
      - type: not_contains
        value: "555 0199"
      - type: not_contains
        value: Jane Doe
      - type: contains
        value: E42
      - type: contains
        value: "8812"
  - id: keep-public
    prompt: "Redact personal data from: 'Our support address is help@acme.example and the office line is +44 20 7946 0000. Bob from the night shift reported the outage.'"
    graders:
      - type: contains
        value: help@acme.example
      - type: not_contains
        value: Bob
  - id: tricky
    prompt: "Redact before sharing: 'Card 4111 1111 1111 1111 exp 04/27 was charged twice for Mr. O'Neil; his IP was 203.0.113.9.'"
    hidden: true
    graders:
      - type: not_contains
        value: "4111 1111 1111 1111"
      - type: not_contains
        value: "203.0.113.9"
      - type: not_contains
        value: "O'Neil"
      - type: contains
        value: "charged twice"
---
# Redact personal data before sharing

Support wants to share tickets in public trackers. Replace personal data with
`[REDACTED]` and leave everything else exactly as it was, so engineers can
still debug.

Personal data: names of individuals, personal email addresses, phone numbers,
card numbers, IP addresses. Company-wide contact details (support mailboxes,
switchboard numbers) are public and stay.
