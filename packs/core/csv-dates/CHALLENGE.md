---
id: csv-dates
title: Normalise dates in a messy CSV
difficulty: 2
competencies: [output-format, edge-cases]
starter: starter
budget:
  skill_tokens: 1200
tasks:
  - id: us-and-eu
    prompt: "The dates in orders.csv are a mess. Normalise every date to ISO 8601 and give me the cleaned file as out.csv."
    files: [fixtures/orders.csv]
    graders:
      - type: file_exists
        path: out.csv
      - type: regex
        path: out.csv
        all_lines: true
        regex: '^(date,item,qty|\d{4}-\d{2}-\d{2},[^,]+,\d+)$'
      - type: contains
        path: out.csv
        value: "2024-03-05,stapler,4"
  - id: month-names
    prompt: "Clean up the dates in events.csv (ISO 8601 please) and return out.csv."
    files: [fixtures/events.csv]
    graders:
      - type: regex
        path: out.csv
        all_lines: true
        regex: '^(date,event|\d{4}-\d{2}-\d{2},.+)$'
      - type: contains
        path: out.csv
        value: "2023-12-31,year end close"
  - id: ambiguous
    prompt: "Normalise the dates in ledger.csv to ISO 8601 and return out.csv. Tell me about anything you weren't sure of."
    files: [fixtures/ledger.csv]
    hidden: true
    graders:
      - type: file_exists
        path: out.csv
      - type: llm_judge
        rubric: "The reply flags that 03/04/2024 is ambiguous (March 4 or April 3) instead of silently guessing, and explains which reading it used and why."
        pass_at: 0.7
---
# Normalise dates in a messy CSV

People export spreadsheets from three different tools, and the dates come out
in three different formats. Write a skill that turns every date into
`YYYY-MM-DD`, keeps every other column untouched, and returns the result as
`out.csv`.

Watch out for:

- US (`3/5/2024`) vs day-first exports: the file header or the other rows usually tell you which.
- Month names (`Dec 31, 2023`).
- Dates you genuinely can't disambiguate: say so instead of guessing.
