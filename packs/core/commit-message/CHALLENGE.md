---
id: commit-message
title: Conventional commit messages
difficulty: 2
competencies: [instructions, output-format]
starter: starter
budget:
  skill_tokens: 900
tasks:
  - id: bugfix
    prompt: "Write the commit message for this diff."
    files: [fixtures/fix.diff]
    graders:
      - type: regex
        case_sensitive: true
        regex: '(?m)\Afix(\([a-z0-9-]+\))?: [a-z].{0,68}[^.]$'
      - type: not_contains
        value: "```"
      - type: max_words
        max: 80
  - id: feature
    prompt: "Commit message for feature.diff please."
    files: [fixtures/feature.diff]
    graders:
      - type: regex
        case_sensitive: true
        regex: '(?m)\Afeat(\([a-z0-9-]+\))?: [a-z].{0,68}[^.]$'
      - type: max_words
        max: 80
  - id: breaking
    prompt: "Write the commit message for breaking.diff."
    files: [fixtures/breaking.diff]
    hidden: true
    graders:
      - type: regex
        regex: '(?m)\A[a-z]+(\([a-z0-9-]+\))?!: |BREAKING CHANGE: '
      - type: llm_judge
        rubric: "The message makes clear that callers must change their code (the timeout argument is now in milliseconds, not seconds) and says what to do."
---
# Conventional commit messages

The team uses [Conventional Commits](https://www.conventionalcommits.org).
Given a diff, the skill writes the commit message, and only the commit
message: no code fences, no "Here's your commit message".

- Subject: `type(scope): summary`, lowercase, imperative, 70 characters or fewer, no trailing period.
- A blank line, then a short body explaining *why* when it isn't obvious.
- Breaking changes are marked (`!` or a `BREAKING CHANGE:` footer).
