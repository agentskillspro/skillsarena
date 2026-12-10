---
id: invoice-fields
title: Pull the numbers out of an invoice
difficulty: 3
competencies: [extraction, structured-output, edge-cases]
starter: starter
budget:
  skill_tokens: 1500
tasks:
  - id: simple
    prompt: "Extract the invoice fields from invoice-1042.txt."
    files: [fixtures/invoice-1042.txt]
    graders:
      - type: json_fields
        fields:
          invoice_number: "1042"
          currency: EUR
          total: 1309
          due_date: "2024-07-31"
  - id: credit-note
    prompt: "Extract the invoice fields from cn-77.txt."
    files: [fixtures/cn-77.txt]
    graders:
      - type: json_fields
        fields:
          invoice_number: "CN-77"
          currency: GBP
          total: -250
  - id: thousands
    prompt: "Extract the invoice fields from us-889.txt."
    files: [fixtures/us-889.txt]
    hidden: true
    graders:
      - type: json_fields
        fields:
          invoice_number: "889"
          currency: USD
          total: 12480.5
          due_date: "2024-09-15"
---
# Pull the numbers out of an invoice

Accounts payable gets invoices as plain text. The skill returns exactly:

```json
{"invoice_number": "string", "currency": "ISO 4217 code", "total": number, "due_date": "YYYY-MM-DD or null"}
```

- `total` is the amount payable including tax, as a number (no symbols, no thousands separators).
- Credit notes are negative.
- `€`, `£` and `$` are EUR, GBP and USD unless the invoice says otherwise.
