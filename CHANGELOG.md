# Changelog

What changes for people who use lastsafeday. Before 1.0, a new middle number can change the facts format.

## Unreleased

- **A Windows app with an installer:** the page in its own window, with an icon in the Start menu. It needs no administrator rights.
  It isn't signed yet, so Windows may warn you the first time. Removing the app never touches your documents, answers or reminders.
- **See your deadlines in the browser:** `lastsafeday open FOLDER` shows what comes next, a calendar, and each result
  next to its document, with the sentence it is based on marked. You can read documents with a model on your computer
  there, answer the program's questions, and see what each answer leads to first. You can also add a reminder
  for something without a document, and download the calendar file and the draft letters. Only your computer can open the page.
- **Read with Claude, OpenAI or Gemini:** with your own API key, in the page or with `scan --with claude`, `openai` or
  `gemini`. The documents are then sent to that service, and the program asks each time before it sends them. The keys are kept in the
  password store of your system. The dates are checked and calculated as before. Without this choice, documents still never
  leave your computer. A document that changes after you agreed isn't sent.
- **German documents:** the program understands dates, notice periods and renewals in German. All results from German
  documents are CHECK for now, because the language is new.
- **Add documents in the page:** drop files on the page or choose them, and they are copied into the open folder. A file that
  is there already is never replaced.
- **Start without a terminal:** double-click the program, and choose the folder in the page. The next time it opens the same
  folder. In a terminal, `lastsafeday` without a command does the same.
- **Only new and changed documents are read:** when you add a document, `scan` and the page read only that one, and keep the
  results for the rest. To read all of them again, use `--replace`, or "Read everything again" in the page.
- **Reminders to give notice:** for contracts that you can leave at the end of a month, quarter or year, the calendar file
  now has the last day to give notice, with reminders.
- **No document is skipped without a word:** types that the program can't read, such as `.doc`, `.odt`, `.rtf` and `.tiff`, are now
  listed as not read. Save them as PDF. The temporary files that Word makes while a document is open are left out.
- **Fixed wrong READY dates for Word files:** headers and footers are now read. If a file has hidden text, its results are
  CHECK.
- **Fixed wrong READY dates for two contracts in one document:** if both renew or need notice, but the AI reported that for only one of
  them, the other one is now CHECK.
- **Fixed wrong READY dates when one sentence is about notice and something else:** in "rent is due at the end of the month and you
  must give 30 days' notice", the end of the month is no longer taken as what the notice counts back to. The result is CHECK.
- **Fixed deadlines that could disappear in a calendar:** some events in the calendar file shared an id, for example from
  documents in folders with long names, and a calendar app may keep only one of them. The ids are new, so if you imported the file
  before, delete those events first. Otherwise you see them twice.
- **Files are saved safely:** if the program is stopped while it saves, or the disk is full, your answers, reminders and results
  stay as they were. Before, the file could be damaged, and every check failed until you repaired it. A document that you add in
  the page is also saved completely or not at all.
- **A document can't fake a line in the terminal:** a line break in its title could look like another result.
- **In a container:** the `Dockerfile` is for people who use Docker, with the page and the terminal commands. Its first lines say how to
  start it. For this, `open` has the new options `--listen` and `--host`. Without them, only your computer can open the page, as before.
- **Ollama at another address:** `scan` and `open` have the new option `--ollama NAME:PORT`. Documents are then sent there, and the
  program says so. `compose.yaml` starts the page together with Ollama, which can't reach the internet there.
- **Never the wrong "today":** if the program can't find out your time zone, as in many containers, it stops and says how to set it.
  Before, it used UTC without a word, which can be a day off.
- **Building from source needs the name of the program:** add `lastsafeday` to the end of the `cargo install` command, as the README
  shows.
- **Faster:** the start page no longer reads every new document each time it is shown, and renewals in business days are
  calculated at once. Folders with very long documents open several times faster, and a
  message is shown until the results are there.
- **Passport dates in capitals are kept:** a date such as "02 MAY 2031" was taken for an ID number and removed, so the result was
  CHECK without a reason you could see.
- **No ID numbers from file names:** the report and the calendar file no longer show the number in a name such as
  `passport-123456789.pdf`.
- **No ID numbers in names:** `lastsafeday add` refuses a name with a long number, because the report and the calendar file
  show it.
- **Fixed a wrong READY date for scans with a text layer:** many scanners add the text they recognized as invisible text,
  and it can have wrong digits. Results from such PDFs are now CHECK. So are PDFs with a picture that covers half a page.
- **Fixed wrong READY dates for unclear wording:** these are now CHECK, for example:
  - "ends no earlier than 1 May", "ends on 1 May if you cancel today" and "at least 24 months"
  - dates of something else, such as "prices are guaranteed until 1 May" or the last day to cancel
  - notice periods that aren't yours or only apply sometimes, such as "the landlord's notice period" or "during probation"
  - "It will not renew if you give notice", which was taken for a contract that never renews
  - notice periods that the AI didn't report, in forms such as "a month's notice"
- **Fixed two more wrong READY dates:** the result is now CHECK if a reported fact has a value that can't be used, such as
  "sixty" for a notice period, and if the document gives another end date that the AI didn't report.

## 0.1.1

**Please update from 0.1.0, which can mark a wrong date READY.** Then check your documents
again.

Fixed:

- **A wrong READY date:** a length counted from something else, such as "three years from the date of delivery", was
  counted from the purchase or start date. It is now CHECK.
- **Another wrong READY date:** words about something else, such as "Rent is due at the end of the month", could be used
  as the rule for giving notice. It is now CHECK.
- **A wrong READY date for some PDFs:** if a PDF has text on some pages and scans on others, the scanned pages were left out
  without a word. The result is now CHECK and names the pages.
- **A misleading READY date:** if a contract renews by itself but the AI doesn't report it, "ends on" is now CHECK.
- ID numbers are now removed from `facts.json` too. The plugin used to delete the whole file.
- A date in a photo that can be read two ways, such as 03/04/2026, is now asked about.
- Two contracts in one document are told apart, such as "Broadband and TV (tv)" and "Broadband and TV (broadband)".

New:

- **Read documents with a model on your computer:** `lastsafeday scan FOLDER` uses Ollama, and documents never leave your
  computer. Small models make mistakes, so expect more CHECK and ANSWER than with Claude. It also reads
  photos and scanned PDFs, but those are never READY. HEIC photos have to be saved as JPEG first.
- **Answer a question** with `lastsafeday answer`, such as `lastsafeday answer car notice_period 30 days`. The program
  prints the command to use. A result that uses your answer is never READY.
- **The last day to give notice** when a contract can only end with a month, quarter or year, such as "To end on
  31 Mar 2027, give notice by 31 Dec 2026". It is CHECK if notice given today may already be too late.
- Building from source needs Rust 1.97.1 or later.

## 0.1.0

First release. It reads English documents.

- **Claude Code plugin.** Ask what you need to cancel or renew in a folder. Claude reads the documents and reports
  facts with exact quotes, and the program checks the quotes and calculates the dates.
- **READY, CHECK or ANSWER** for every deadline, with the sentence it is based on. It asks when something is unclear.
- **Reads** PDF, Word (`.docx`) and text files. Dates from photos and scans are always CHECK.
- **Writes** a report, a calendar file with reminders, and draft cancellation letters. It never sends anything.
- **Works without an AI:** `lastsafeday demo` runs made-up cases, `add` saves a date by hand, `check` checks a facts
  file, and `text` prints what the program reads in a document.
- **Private:** the program makes no network connections and removes ID numbers from quotes. With the plugin, Claude
  Code sends the documents it reads to Anthropic.
