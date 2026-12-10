---
id: meeting-actions
title: Action items from meeting notes
difficulty: 2
competencies: [extraction, output-format]
starter: starter
budget:
  skill_tokens: 1000
tasks:
  - id: standup
    prompt: "Pull the action items out of standup.md."
    files: [fixtures/standup.md]
    graders:
      - type: regex
        case_sensitive: true
        all_lines: true
        regex: '^- \[ \] .+ \(@[a-z]+, due \d{4}-\d{2}-\d{2}\)$'
      - type: contains
        value: "(@priya, due 2024-05-10)"
      - type: contains
        value: "(@marco, due 2024-05-08)"
  - id: no-owner
    prompt: "Action items from planning.md, please."
    files: [fixtures/planning.md]
    graders:
      - type: regex
        case_sensitive: true
        all_lines: true
        regex: '^- \[ \] .+ \(@([a-z]+|unassigned), due (\d{4}-\d{2}-\d{2}|tbd)\)$'
      - type: contains
        value: "@unassigned"
---
# Action items from meeting notes

Turn rambling notes into a checklist the team pastes straight into their
tracker. Output only the list, one item per line:

```text
- [ ] <what, starting with a verb> (@<owner>, due <YYYY-MM-DD>)
```

No owner? `@unassigned`. No date? `due tbd`. Relative dates ("Friday") are
resolved against the meeting date at the top of the notes.
