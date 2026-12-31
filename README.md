# lastsafeday

[![CI](https://github.com/sahil7882/lastsafeday/actions/workflows/ci.yml/badge.svg)](https://github.com/sahil7882/lastsafeday/actions/workflows/ci.yml)
[![Licence: MIT](https://img.shields.io/badge/licence-MIT-blue)](LICENSE)

Finds the last safe day to act in your paperwork: when to cancel a contract before it renews, when a warranty
ends, when a passport expires. Every date comes with the sentence it was based on.

![The start page: 7 days left to cancel the gym contract, a calendar of the next five weeks with the deadlines in it, and a list of everything there is to do](docs/images/open.png)

*Your deadlines in the browser. This page isn't in version 0.1.1 yet, see [Install](#install).*

For documents in English. It can also read German ones, but marks their dates CHECK, because German is new.

## How it works

1. An AI reports what a document **says**, such as "12 months from 1 March 2026", with the exact quote.
2. Code looks for that quote in the original file, and checks that the words support the claim.
3. Code calculates the deadline.

| Result | In the page | Meaning |
|---|---|---|
| **READY** | Confirmed | The document's own words confirm the date |
| **CHECK** | Check this date | Something couldn't be confirmed. Compare the date with the original |
| **ANSWER** | Your answer is needed | Something is missing or unclear, such as `03/04/2026` |

It reads PDF, Word (`.docx`), text files, photos and scans. Dates from photos and scans are never READY.

## Install

**Download 0.1.1** from the [releases page](https://github.com/sahil7882/lastsafeday/releases), unpack it, and move the
program to a folder on your `PATH`. It isn't signed, so Windows or macOS may warn you the first time.

| System | File |
|---|---|
| Windows | `lastsafeday-x86_64-pc-windows-msvc.zip` |
| Mac with an Apple chip | `lastsafeday-aarch64-apple-darwin.tar.gz` |
| Mac with an Intel chip | `lastsafeday-x86_64-apple-darwin.tar.gz` |
| Linux | `lastsafeday-x86_64-unknown-linux-musl.tar.gz` |

**Or build the newest version,** which has the page in the browser. You need [Rust](https://rustup.rs):

```bash
cargo install --locked --git https://github.com/sahil7882/lastsafeday lastsafeday
```

**Try it** on made-up documents, without an AI:

```bash
lastsafeday demo
```

## Read your documents

### With Claude Code

Type this in [Claude Code](https://code.claude.com):

```
/plugin marketplace add sahil7882/lastsafeday
/plugin install lastsafeday@lastsafeday
```

Then ask, for example: "What do I need to cancel in ~/Documents/contracts, and by when?" Claude Code sends the documents it
reads to Anthropic.

### With a model on your computer

Install [Ollama](https://ollama.com). Your documents never leave your computer.

```bash
ollama pull qwen3.5:4b
lastsafeday scan ~/Documents/contracts
```

### With Claude, OpenAI or Gemini and an API key

Needs the newest version. **The documents are sent to the service you choose,** and your key pays for it. Paste the key in
the page under Documents. Or, in the terminal, put it into the variable and add `--with`:

| Service | Get a key at | Variable | Option |
|---|---|---|---|
| Claude | [platform.claude.com](https://platform.claude.com) | `LASTSAFEDAY_ANTHROPIC_KEY` | `--with claude` |
| OpenAI | [platform.openai.com](https://platform.openai.com) | `LASTSAFEDAY_OPENAI_KEY` | `--with openai` |
| Gemini | [aistudio.google.com](https://aistudio.google.com) | `LASTSAFEDAY_GEMINI_KEY` | `--with gemini` |

For Gemini, turn on billing for your key first. With the free quota, Google may use your documents to improve its products,
and people there may read them.

```bash
lastsafeday scan ~/Documents/contracts --with claude
```

It lists the documents and asks before it sends them. For another model, add `--model`, such as `--model claude-opus-5-6`.

To read all documents again, add `--replace`. Save HEIC photos as JPEG first, and
other documents, such as `.doc` or `.odt`, as PDF.

## See the results

In the browser, with the newest version. Start the program with a double click or without a command, and choose your folder
in the page:

```bash
lastsafeday
```

There you can see each date next to its document, answer questions, add documents and read them,
add reminders, and download the calendar file and draft letters. Close the program's window to stop.

Or open the files in `lastsafeday/`, in the folder with your documents:

| File | What it is |
|---|---|
| `report.html` | The results, each with its quotes |
| `deadlines.ics` | Deadlines and reminders for your calendar app. Import it again after a change |
| `letters/` | Draft letters to give notice. Nothing is ever sent for you |

## In the terminal

Answer a question. The program prints the command for each one:

```bash
lastsafeday answer phone start_date 2026-04-03 --folder lastsafeday-demo
```

Add a date without a document:

```bash
lastsafeday add "Passport" 2031-05-02 --folder ~/Documents/contracts
```

To check facts that you or another AI wrote, see [`examples/`](examples).

## Good to know

- It isn't legal advice, and it doesn't know your local consumer law or public holidays.
- ID numbers are removed from the results by their form, so a very short one could be missed.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Report security problems [privately](SECURITY.md).

## Licence

[MIT](LICENSE)
