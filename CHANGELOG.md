# Changelog

What changes for people who use lastsafeday. Before 1.0, a new middle number can change the facts format.

## 0.1.0

First release. It is experimental and has been tested only on made-up English documents, so compare every date with
the original.

- **Claude Code plugin.** Ask what you need to cancel or renew in a folder. Claude reads the documents and reports
  facts with exact quotes, and the program checks the quotes and calculates the dates.
- **READY, CHECK or ANSWER** for every deadline, with the sentence it is based on. It asks when something is unclear.
- **Reads** PDF, Word (`.docx`) and text files. Dates from photos and scans are always CHECK.
- **Writes** a report, a calendar file with reminders, and draft cancellation letters. It never sends anything.
- **Works without an AI:** `lastsafeday demo` runs made-up cases, `add` saves a date by hand, `check` checks a facts
  file, and `text` prints what the program reads in a document.
- **Private:** the program makes no network connections and removes ID numbers from quotes. With the plugin, Claude
  Code sends the documents it reads to Anthropic.
