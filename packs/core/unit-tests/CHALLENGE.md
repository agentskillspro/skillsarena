---
id: unit-tests
title: Tests that catch the bug
difficulty: 4
competencies: [code, edge-cases]
starter: starter
modes: [ladder, coach, showdown]
runner:
  prefer: agent
  tools: [Read, Write, Edit, Bash]
  timeout_secs: 240
budget:
  skill_tokens: 1500
  run_tokens: 80000
tasks:
  - id: slugify
    prompt: "Write unit tests for slugify.py in test_slugify.py (plain asserts in functions named test_*, no extra packages)."
    files: [fixtures/slugify.py]
    graders:
      - type: file_exists
        path: test_slugify.py
      - type: command
        run: "python3 check.py"
        files: [fixtures/check.py]
---
# Tests that catch the bug

A skill for writing unit tests. Good tests pass on correct code and fail on
broken code. This challenge runs a real agent (Claude Code) in a sandbox with
your skill installed, then checks the tests it wrote twice: against the real
`slugify.py`, where they must pass, and against a subtly broken one, where at
least one must fail.

Needs the agent runner. On instances without it, the challenge is hidden.
