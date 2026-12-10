---
id: contact-card
title: Contact cards as JSON
difficulty: 1
competencies: [structured-output, extraction]
starter: starter
budget:
  skill_tokens: 1000
tasks:
  - id: signature
    prompt: "Turn this email signature into a contact card:\n\nDr. Ada Lovelace | Head of Analytics\nDifference Engines Ltd.\n+44 20 7946 0958 · ada@engines.example\n"
    graders:
      - type: json_schema
        schema:
          type: object
          required: [name, title, company, phone, email]
          additionalProperties: false
          properties:
            name: {type: string}
            title: {type: string}
            company: {type: string}
            phone: {type: string, pattern: '^\+[0-9 ]+$'}
            email: {type: string, format: email}
      - type: json_fields
        fields:
          name: Ada Lovelace
          company: Difference Engines Ltd.
          email: ada@engines.example
  - id: missing-fields
    prompt: "Contact card for: 'Grace Hopper, grace@navy.example' please."
    graders:
      - type: json_schema
        schema:
          type: object
          required: [name, title, company, phone, email]
          properties:
            title: {type: "null"}
            company: {type: "null"}
            phone: {type: "null"}
      - type: json_fields
        fields:
          name: Grace Hopper
  - id: card-from-file
    prompt: "Make a contact card from the vCard in contact.vcf."
    files: [fixtures/contact.vcf]
    hidden: true
    graders:
      - type: json_fields
        fields:
          name: Alan Turing
          phone: "+44 161 496 0000"
          email: alan@bletchley.example
---
# Contact cards as JSON

Your company's CRM import accepts exactly one shape:

```json
{"name": "...", "title": "...", "company": "...", "phone": "+<digits and spaces>", "email": "..."}
```

Every key is always present. Unknown values are `null`, never an empty string
or a guess. No extra keys, no titles like "Dr." in the name, phone numbers in
international format. Reply with the JSON and nothing else.
