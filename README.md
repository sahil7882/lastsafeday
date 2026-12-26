# lastsafeday

[![CI](https://github.com/sahil7882/lastsafeday/actions/workflows/ci.yml/badge.svg)](https://github.com/sahil7882/lastsafeday/actions/workflows/ci.yml)
[![Licence: MIT](https://img.shields.io/badge/licence-MIT-blue)](LICENSE)

Finds the last safe day to act in your paperwork: when to cancel a contract before it renews, when a warranty
ends, when a passport expires. Every date comes with the sentence it was based on.

![The start page: 7 days left to cancel the gym contract, a calendar of the next five weeks with the deadlines in it, and a list of everything there is to do](docs/images/open.png)

*Your deadlines in the browser, with the made-up documents of the demo. This page isn't in version 0.1.1 yet. See
[Install](#install).*

**Language:** English documents for now. More languages are planned.

## How it works

An AI is good at reading a contract and bad at being trusted with a date. So the two jobs are separate:

1. The AI reports what a document **says**, such as "12 months from 1 March 2026", with the exact quote.
2. Code looks for that quote in the original file, and checks that the words support the claim.
3. Code calculates the deadline.

| Result | Meaning |
|---|---|
| **READY** | The quotes are in the document, their words fit, and nothing else in it competes |
| **CHECK** | A date was found, but something couldn't be confirmed. Compare it with the original |
| **ANSWER** | Something is missing or unclear, such as `03/04/2026`. It asks instead of guessing |

You get a report, a calendar file with reminders, and a draft letter for each READY contract that you can end by giving
notice. Nothing is ever sent for you.

It reads PDF, Word (`.docx`) and text files (`.txt`, `.md`), and photos and scans. Dates from photos and scans are never
READY.

## Install

There are two ways, and they don't give you the same version:

| | Version | What you need |
|---|---|---|
| [Download](#download) | 0.1.1, the latest release | Nothing else |
| [Build it](#build-it) | The newest one, with everything on this page | Rust, and a few minutes |

Only the newest version has the page in the browser. Its calendar file also has the last day to give notice for contracts
without a fixed end. The [changelog](CHANGELOG.md) lists every change under "Unreleased".

### Download

Take the file for your system from the [releases page](https://github.com/sahil7882/lastsafeday/releases):

| System | File |
|---|---|
| Windows | `lastsafeday-x86_64-pc-windows-msvc.zip` |
| Mac with an Apple chip | `lastsafeday-aarch64-apple-darwin.tar.gz` |
| Mac with an Intel chip | `lastsafeday-x86_64-apple-darwin.tar.gz` |
| Linux | `lastsafeday-x86_64-unknown-linux-musl.tar.gz` |

Unpack it, and move the program to a folder on your `PATH`. It isn't signed, so Windows or macOS may warn you the
first time. To check that a file was built from this repository, use the [GitHub CLI](https://cli.github.com):
`gh attestation verify FILE --repo sahil7882/lastsafeday`.

### Build it

With [Rust](https://rustup.rs):

```bash
cargo install --locked --git https://github.com/sahil7882/lastsafeday
```

## Try it first

See it work on ten made-up cases, with no AI and no documents of your own:

```bash
lastsafeday demo
```

It writes the samples and their results to `lastsafeday-demo/` in the current folder. [`examples/`](examples) has the same
documents, and the answers they should give. To see them in the browser as in the picture above, with the newest version:

```bash
lastsafeday open lastsafeday-demo --today 2026-12-23
```

Then use it with your own documents: with [Claude Code](#use-it-with-claude-code), or with
[a model on your computer](#use-it-with-a-model-on-your-computer).

## Use it with Claude Code

The plugin lets Claude read your documents and write the facts, which the program then checks. Type this in
[Claude Code](https://code.claude.com):

```
/plugin marketplace add sahil7882/lastsafeday
/plugin install lastsafeday@lastsafeday
```

Then ask in your own words, such as "What do I need to cancel in ~/Documents/contracts, and by when?", or run
`/lastsafeday:lastsafeday ~/Documents/contracts`. It needs no API key. Claude Code sends the documents it reads to
Anthropic.

In our test with Claude Sonnet on the ten made-up cases in [`examples/`](examples), all 11 deadlines were as expected
and no wrong date was READY. That is a small test on clean documents, not proof that it's always right.

## Use it with a model on your computer

`scan` reads the documents with [Ollama](https://ollama.com), so they never leave your computer.

```bash
ollama pull qwen3.5:4b
lastsafeday scan ~/Documents/contracts
```

To read the documents again, add `--replace`. To try another model, add `--model NAME`. Photos and scans need a model that
can see pictures, as this one can. HEIC photos have to be saved as JPEG first. If it isn't clear which contract a letter
changes, `scan` asks.

Small models make more mistakes than Claude, so expect more CHECK and ANSWER. In our test with `qwen3.5:4b` on the
ten made-up cases in [`examples/`](examples), 8 of 11 deadlines were as expected and no wrong date was READY. One
result was a wrong date marked CHECK: the model followed a false note planted in the document. Reading took about 20
seconds for each document on a laptop with a 4 GB graphics card.

## See the results in the browser

Not in version 0.1.1 yet. [Build the newest version](#build-it) to use it.

```bash
lastsafeday open ~/Documents/contracts
```

The page uses plain words for the three results:

| In the page | Result | Looks like |
|---|---|---|
| Confirmed | READY | Solid amber |
| Check this date | CHECK | A dashed frame or a hollow number |
| Your answer is needed | ANSWER | Blue |

What you can do there:

- **See what comes next,** in a calendar and a list. The shaded days are the time that is left.
- **See the reasons.** Choose a deadline to see its document, with the sentences marked.
- **Answer questions.** Some choices show the date they lead to before you pick one.
- **Read documents** with the model on your computer, as `scan` does. The results are replaced only when every document
  is read.
- **Add a reminder** for something without a document, such as a passport. You can change or remove it later.
- **Download files:** the calendar file and the draft letters. The page names every result that isn't in the calendar file,
  and says why.

Only your computer can open the page, and it closes when you press Ctrl+C.

## Answer a question

When a result is ANSWER, the program prints the command to answer it. You can try it in the demo:

```bash
lastsafeday answer phone start_date 2026-04-03 --folder lastsafeday-demo
```

It keeps your answer and checks again. A result that uses your answer is never READY, because the document doesn't
confirm it.

## Add a date by hand

For something without a document:

```bash
lastsafeday add "Passport" 2031-05-02 --folder ~/Documents/contracts
```

The same name again replaces the date. Leave ID numbers out of the name, because the report and the calendar file show
it.

## The files it writes

Everything stays in the folder with your documents:

| File | What it is |
|---|---|
| `facts.json` | What the AI reported, with the quotes |
| `lastsafeday/report.html` | The results, each with its quotes |
| `lastsafeday/deadlines.ics` | Deadlines and reminders for your calendar app |
| `lastsafeday/letters/` | Draft letters. It never overwrites one, so you can edit them |
| `lastsafeday/answers.json`, `added.json` | Your answers, and the dates you added |
| `lastsafeday/facts-before.json` | The facts from before you last read the documents in the page |

This is one result in `report.html`. Under the date are the sentences it comes from:

![One result in the report: cancel the gym contract by 30 December 2026, with the quotes for the notice period, the length, the start date and the renewal, and the page each one is on](docs/images/report.png)

Reminders come 30 and 7 days before a deadline. A passport gets one 9 months before instead, because many countries want
it to be valid for another 6 months. Import the calendar file again after a change.

Not in the calendar file: questions without an answer, dates that have passed, and contracts that you can end on any day.

## Check your own facts file

Any AI or script can write the facts, and you can write them yourself. Put this next to a `gym.txt` that says *"The membership begins on 1 March 2026 for a term
of 12 months. You may cancel by giving 60 days' notice before the end of the term."*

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

Quotes must match the document. `lastsafeday text gym.txt` prints the text the program sees, so you can copy them.

## Privacy

- The program works on your computer. It connects only to Ollama on the same computer, when it reads documents. It refuses
  models that Ollama runs on its own servers.
- `open` shows a page that only your computer can reach, at an address with a new secret each time.
- With the plugin, Claude Code sends the documents it reads to Anthropic, under the terms of your Claude account.
  Leave out anything you don't want to send.
- ID numbers are removed from `facts.json` when you check it, and from reports, calendars and letters. They are found
  by their form, so a very short number could be missed.

## Limits

- It has been tested only on made-up documents.
- Dates from documents that aren't in English are never READY.
- It isn't legal advice, and it doesn't know your local consumer law or public holidays.
- It can be wrong. Before you rely on a date, read the quote next to it.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Report security problems [privately](SECURITY.md).

## Licence

[MIT](LICENSE)
