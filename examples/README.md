# Examples

`documents/` has the made-up documents of `lastsafeday demo`. `expected.json` has the results they should give, and
`demo-facts.json` the facts.

## Check your own facts file

Any AI or script can write the facts, and you can write them yourself. Put this next to a
`gym.txt` that says *"The membership begins on 1 March 2026 for a term of 12 months.
You may cancel by giving 60 days' notice before the end of the term."*

```json
{
  "documents": [{
    "file": "gym.txt", "kind": "contract", "title": "Gym contract", "language": "en",
    "facts": [
      {"obligation_id": "gym", "type": "start_date", "value": "2026-03-01", "quote": "The membership begins on 1 March 2026"},
      {"obligation_id": "gym", "type": "duration", "value": "12", "unit": "months", "quote": "a term of 12 months"},
      {"obligation_id": "gym", "type": "notice_period", "value": "60", "unit": "days", "quote": "60 days' notice before the end of the term"},
      {"obligation_id": "gym", "type": "notice_anchor", "value": "end_of_term", "quote": "before the end of the term"}
    ]
  }]
}
```

```console
$ lastsafeday check facts.json --today 2026-12-10
READY   Gym contract  cancel by 30 Dec 2026
        gym.txt: "60 days' notice before the end of the term"

Report: ./lastsafeday/report.html
```

Quotes must match the document. `lastsafeday text gym.txt` prints the text the program sees, so you can copy them. All
fields are described in the [plugin](../skills/lastsafeday/SKILL.md).
