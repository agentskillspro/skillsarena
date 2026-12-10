---
id: release-notes
title: Release notes customers actually read
difficulty: 2
competencies: [audience, summarisation]
starter: starter
budget:
  skill_tokens: 1200
tasks:
  - id: v2-4
    prompt: "Write the customer-facing release notes for v2.4 from commits.txt."
    files: [fixtures/commits.txt]
    graders:
      - type: max_words
        max: 180
      - type: not_contains
        value: "refactor"
      - type: not_contains
        value: "ci:"
      - type: contains
        value: "dark mode"
      - type: llm_judge
        rubric: "Written for customers, not engineers: benefits first, plain language, no internal jargon, ticket ids or commit hashes. Groups changes under short headings (e.g. New, Improved, Fixed). Mentions the CSV export fix and dark mode."
  - id: security
    prompt: "Release notes for v2.4.1 please. The only change: 'fix(auth): invalidate sessions on password reset (SEC-212)'."
    graders:
      - type: not_contains
        value: SEC-212
      - type: contains
        value: password
      - type: llm_judge
        rubric: "Tells customers sessions are now signed out when a password is reset, and that no action is needed, without alarming language or exploit details."
---
# Release notes customers actually read

Engineers write commits; customers read release notes. The skill turns a list
of commits into short, friendly notes: what's new, what's better, what's
fixed. Internal work (refactors, CI, dependency bumps) doesn't appear.
