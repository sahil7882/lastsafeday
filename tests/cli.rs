//! Runs the real program on real files.

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A new folder that is removed at the end of the test.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        // Tests run at the same time, so two must never share a folder.
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let p = std::env::temp_dir().join(format!(
            "lastsafeday-{name}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&p).unwrap();
        Self(p)
    }
    fn sample(&self, name: &str) -> &Self {
        let from = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("examples/documents")
            .join(name);
        std::fs::copy(from, self.0.join(name)).unwrap();
        self
    }
    fn file(&self, name: &str, text: &str) -> &Self {
        std::fs::write(self.0.join(name), text).unwrap();
        self
    }
    fn facts(&self, documents: Value) -> &Self {
        self.file("facts.json", &json!({ "documents": documents }).to_string())
    }
    fn output(&self, name: &str) -> String {
        std::fs::read_to_string(self.0.join("lastsafeday").join(name)).unwrap()
    }
    fn run(&self, args: &[&str]) -> (bool, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_lastsafeday"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap();
        let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
        text.push_str(&String::from_utf8_lossy(&out.stderr));
        (out.status.success(), text)
    }
    fn check(&self, today: &str) -> String {
        let (ok, text) = self.run(&["check", "facts.json", "--today", today]);
        assert!(ok, "{text}");
        text
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn gym() -> Value {
    let f = |t: &str, v: &str, u: Option<&str>, q: &str, p: u32| json!({"obligation_id": "gym-membership", "type": t, "value": v, "unit": u, "quote": q, "page": p});
    json!([{
        "file": "gym.pdf", "kind": "contract", "title": "Gym contract", "language": "en",
        "other_party": "Riverside Fitness Ltd",
        "facts": [
            f("start_date", "2026-03-01", None, "The membership begins on 1 March 2026", 2),
            f("duration", "12", Some("months"), "an initial term of twelve (12) months", 2),
            f("auto_renews", "true", None, "the membership renews automatically", 2),
            f("renewal_length", "12", Some("months"), "renews automatically for further periods of 12 months", 2),
            f("notice_period", "60", Some("days"), "not less than 60 days' written notice before the end of the term", 3),
            f("notice_anchor", "end_of_term", None, "before the end of the term", 3),
            f("received_by_rule", "true", None, "must be received by the Club's office", 3)
        ]
    }])
}

#[test]
fn pdf_contract_end_to_end() {
    let f = Folder::new("gym");
    let text = f.sample("gym.pdf").facts(gym()).check("2026-12-10");
    assert!(
        text.contains("READY") && text.contains("cancel by 30 Dec 2026"),
        "{text}"
    );
    assert!(text.contains("gym.pdf, page 3"), "{text}");
    assert!(text.contains("must be received"), "{text}");

    assert!(f.output("report.html").contains("cancel by 30 Dec 2026"));
    let ics = f.output("deadlines.ics");
    let events: Vec<_> = ics.lines().filter(|l| l.starts_with("DTSTART")).collect();
    assert_eq!(
        events,
        [
            "DTSTART;VALUE=DATE:20261230",
            "DTSTART;VALUE=DATE:20261210",
            "DTSTART;VALUE=DATE:20261223"
        ],
        "{ics}"
    );
    let letter = f.output("letters/gym-contract-gym-membership-2026-12-30.txt");
    assert!(
        letter.contains("Riverside Fitness Ltd") && letter.contains("28 Feb 2027"),
        "{letter}"
    );
}

#[test]
fn edited_letters_are_kept() {
    let f = Folder::new("letters");
    f.sample("gym.pdf").facts(gym()).check("2026-12-10");
    let name = "lastsafeday/letters/gym-contract-gym-membership-2026-12-30.txt";
    f.file(name, "my version");
    f.check("2026-12-11");
    assert_eq!(
        std::fs::read_to_string(f.0.join(name)).unwrap(),
        "my version"
    );
}

#[test]
fn word_warranty() {
    let f = Folder::new("word");
    f.sample("warranty.docx").facts(json!([{
        "file": "warranty.docx", "kind": "warranty", "title": "Laptop warranty", "language": "en",
        "facts": [
            {"obligation_id": "w", "type": "purchase_date", "value": "2025-05-14", "quote": "Purchased on 14 May 2025"},
            {"obligation_id": "w", "type": "duration", "value": "24", "unit": "months", "quote": "The warranty lasts for 24 months"}
        ]
    }]));
    let text = f.check("2026-12-23");
    assert!(
        text.contains("READY") && text.contains("ends 13 May 2027"),
        "{text}"
    );
    assert!(!text.contains("page"), "{text}");
}

#[test]
fn passport_number_never_reaches_the_output() {
    let f = Folder::new("passport");
    let line = "Passport No. 533380006 Date of expiry 2 May 2031";
    f.file("passport.txt", line).facts(json!([{
        "file": "passport.txt", "kind": "id", "title": "Passport 533380006", "language": "en",
        "facts": [{"obligation_id": "p533380006", "type": "expiry_date", "value": "2031-05-02", "quote": line}],
        "unclear": []
    }]));
    let text = f.check("2026-12-23");
    assert!(
        text.contains("READY") && text.contains("expires 2 May 2031"),
        "{text}"
    );
    let all = [text, f.output("report.html"), f.output("deadlines.ics")].concat();
    assert!(!all.contains("533380006"), "{all}");
    assert!(f.output("deadlines.ics").contains("20300802"));
    assert!(!f.0.join("lastsafeday/letters").exists());
}

#[test]
fn document_text_cannot_inject_html_or_terminal_codes() {
    let f = Folder::new("inject");
    f.file("a.txt", "x").facts(json!([{
        "file": "a.txt", "kind": "other", "title": "<script>alert(1)</script>\u{1b}[31m", "language": "en", "facts": []
    }]));
    assert!(!f.check("2026-12-23").contains('\u{1b}'));
    assert!(!f.output("report.html").contains("<script>"));
}

#[test]
fn files_outside_the_folder_are_refused() {
    let f = Folder::new("outside");
    let doc = |file: &str| json!({"file": file, "kind": "other", "title": "t", "language": "en", "facts": []});
    // "C:/..." is absolute only on Windows. Elsewhere it is an ordinary file name.
    let absolute = if cfg!(windows) {
        "C:/Windows/win.ini"
    } else {
        "/etc/hosts"
    };
    let outside = ["../secret.txt", "a/../../secret.txt", absolute];
    f.facts(json!(outside.map(doc)));
    let text = f.check("2026-12-23");
    assert_eq!(
        text.matches("isn't inside the folder").count(),
        outside.len(),
        "{text}"
    );
}

#[test]
fn damaged_files_do_not_stop_the_others() {
    let f = Folder::new("damaged");
    let mut docs = gym();
    docs.as_array_mut().unwrap().extend([
        json!({"file": "bad.pdf", "kind": "other", "title": "Bad PDF", "language": "en", "facts": []}),
        json!({"file": "bad.docx", "kind": "other", "title": "Bad Word", "language": "en", "facts": []}),
    ]);
    f.sample("gym.pdf")
        .file("bad.pdf", "not a pdf")
        .file("bad.docx", "not word")
        .facts(docs);
    let text = f.check("2026-12-10");
    assert!(text.contains("cancel by 30 Dec 2026"), "{text}");
    assert_eq!(text.matches("couldn't read this file").count(), 2, "{text}");
}

#[test]
fn add_by_hand_and_keep_after_a_check() {
    let f = Folder::new("add");
    let (ok, text) = f.run(&["add", "Passport", "2031-05-02", "--today", "2026-12-23"]);
    assert!(ok && text.contains("2 May 2031"), "{text}");
    assert!(f.output("deadlines.ics").contains("20300802"));
    f.sample("gym.pdf").facts(gym());
    let text = f.check("2026-12-10");
    assert!(
        text.contains("Passport") && text.contains("Gym contract"),
        "{text}"
    );
    // The same title replaces the date.
    f.run(&["add", "passport", "2032-05-02", "--today", "2026-12-23"]);
    let report = f.output("report.html");
    assert!(
        report.contains("2 May 2032")
            && !report.contains("2 May 2031")
            && report.contains("Gym contract")
    );
}

#[test]
fn a_name_never_has_an_id_number() {
    let f = Folder::new("add-number");
    for name in ["Passport 533380006", "Passport HX 4471 2290", " "] {
        let (ok, text) = f.run(&["add", name, "2031-05-02", "--today", "2026-12-23"]);
        assert!(!ok && !text.contains("533380006"), "{text}");
    }
    assert!(!f.0.join("lastsafeday").exists());
    // Short numbers and years are fine.
    for name in ["iPhone 15 Pro", "Car tax 2027"] {
        assert!(
            f.run(&["add", name, "2031-05-02", "--today", "2026-12-23"])
                .0
        );
    }
}

#[test]
fn add_never_wipes_a_report_when_facts_are_gone() {
    let f = Folder::new("gone");
    f.sample("gym.pdf").facts(gym()).check("2026-12-10");
    std::fs::remove_file(f.0.join("facts.json")).unwrap();
    let (ok, text) = f.run(&["add", "Passport", "2031-05-02", "--today", "2026-12-23"]);
    assert!(ok && text.contains("Saved"), "{text}");
    assert!(f.output("report.html").contains("Gym contract"));
}

#[test]
fn wrong_format_is_a_clear_error() {
    let f = Folder::new("format");
    f.file(
        "facts.json",
        r#"{"documents": [{"deadline": "2026-12-30"}]}"#,
    );
    let (ok, text) = f.run(&["check", "facts.json"]);
    assert!(
        !ok && text.contains("doesn't follow the facts format"),
        "{text}"
    );
}

#[test]
fn schema_has_no_maps_and_no_deadline() {
    let s = lastsafeday::facts::schema().to_string();
    assert!(s.contains("obligation_id") && !s.contains("deadline_date"));
    assert!(!s.contains(r#""additionalProperties":{"#));
}

#[test]
fn demo_gives_the_expected_answers() {
    let f = Folder::new("demo");
    let (ok, text) = f.run(&["demo"]);
    assert!(ok, "{text}");
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    let load = |name: &str| -> Value {
        serde_json::from_str(&std::fs::read_to_string(examples.join(name)).unwrap()).unwrap()
    };
    let (facts, expected) = (load("demo-facts.json"), load("expected.json"));
    let documents = facts["documents"].as_array().unwrap();
    let deadlines = expected["deadlines"].as_array().unwrap();
    for e in deadlines {
        let doc = documents.iter().find(|d| d["file"] == e["file"]).unwrap();
        let (status, title) = (
            e["status"].as_str().unwrap(),
            doc["title"].as_str().unwrap(),
        );
        let result = e["result"].as_str().unwrap_or_default();
        let found = text
            .lines()
            .any(|l| l.starts_with(status) && l[8..].starts_with(title) && l.ends_with(result));
        assert!(found, "{e}\n{text}");
    }
    let results = text.lines().filter(|l| {
        ["READY", "CHECK", "ANSWER"]
            .iter()
            .any(|s| l.starts_with(s))
    });
    assert_eq!(results.count(), deadlines.len(), "{text}");
    // Every sample is covered by the facts and shipped with the program.
    let samples = std::fs::read_dir(examples.join("documents")).unwrap();
    for s in samples {
        let name = s.unwrap().file_name().into_string().unwrap();
        assert!(documents.iter().any(|d| d["file"] == *name), "{name}");
        assert!(f.0.join("lastsafeday-demo").join(&name).exists(), "{name}");
    }
}

#[test]
fn demo_runs_again_but_never_overwrites_changes() {
    let f = Folder::new("demo-again");
    assert!(f.run(&["demo"]).0);
    assert!(f.run(&["demo"]).0);
    f.file("lastsafeday-demo/phone.txt", "my notes");
    std::fs::remove_file(f.0.join("lastsafeday-demo/flat.txt")).unwrap();
    let (ok, text) = f.run(&["demo"]);
    assert!(!ok && text.contains("was changed"), "{text}");
    let kept = std::fs::read_to_string(f.0.join("lastsafeday-demo/phone.txt")).unwrap();
    assert_eq!(kept, "my notes");
    assert!(!f.0.join("lastsafeday-demo/flat.txt").exists());
}

const PHONE: &str = "Contract start date: 03/04/2026\nMinimum period: 24 months\n\
You can cancel by giving 30 days' notice before the end of the minimum period.\n";

fn phone(file: &str, id: &str) -> Value {
    let f = |t: &str, v: &str, u: Option<&str>, q: &str| json!({"obligation_id": id, "type": t, "value": v, "unit": u, "quote": q});
    json!({"file": file, "kind": "contract", "title": "Phone", "language": "en", "facts": [
        f("start_date", "2026-04-03", None, "Contract start date: 03/04/2026"),
        f("duration", "24", Some("months"), "Minimum period: 24 months"),
        f("notice_period", "30", Some("days"), "30 days' notice before the end of the minimum period"),
        f("notice_anchor", "end_of_term", None, "before the end of the minimum period")
    ]})
}

#[test]
fn a_question_can_be_answered() {
    let f = Folder::new("answer");
    f.file("phone.txt", PHONE)
        .facts(json!([phone("phone.txt", "phone")]));
    let text = f.check("2026-12-10");
    assert!(
        text.contains("Answer with: lastsafeday answer phone start_date YYYY-MM-DD\n"),
        "{text}"
    );
    let today = ["--today", "2026-12-10"];
    let answer = |args: &[&str]| f.run(&[&["answer"], args, &today].concat());
    let (ok, text) = answer(&["phone", "start_date", "2026-04-03"]);
    assert!(ok && text.contains("CHECK"), "{text}");
    assert!(text.contains("cancel by 3 Mar 2028"), "{text}");
    assert!(!text.contains("Answer with"), "{text}");
    // Kept for the next check, and replaced by a new answer.
    assert!(f.check("2026-12-10").contains("cancel by 3 Mar 2028"));
    let (_, text) = answer(&["phone", "start-date", "2026-03-04"]);
    assert!(text.contains("cancel by 2 Feb 2028"), "{text}");
    assert!(!f.0.join("lastsafeday/letters").exists());

    let (ok, text) = answer(&["tablet", "start_date", "2026-04-03"]);
    assert!(!ok && text.contains("No result has this id"), "{text}");
    f.facts(json!([phone("phone.txt", "mobile")]));
    let text = f.check("2026-12-10");
    assert!(
        text.contains("Not used: your answer for the start date of phone in phone.txt."),
        "{text}"
    );
}

#[test]
fn the_same_id_in_two_documents_needs_the_file() {
    let f = Folder::new("answer-file");
    f.file("a.txt", PHONE)
        .file("b.txt", PHONE)
        .facts(json!([phone("a.txt", "phone"), phone("b.txt", "phone")]));
    let text = f.check("2026-12-10");
    assert!(text.contains("YYYY-MM-DD --file \"b.txt\""), "{text}");
    let args = ["answer", "phone", "start_date", "2026-04-03"];
    let (ok, text) = f.run(&args);
    assert!(!ok && text.contains("a.txt, b.txt"), "{text}");
    assert!(!f.0.join("lastsafeday/answers.json").exists());
    let (ok, text) = f.run(&[&args[..], &["--file", "b.txt", "--today", "2026-12-10"]].concat());
    assert!(ok, "{text}");
    assert_eq!(text.matches("ANSWER").count(), 1, "{text}");
    assert_eq!(text.matches("cancel by 3 Mar 2028").count(), 1, "{text}");
}

#[test]
fn no_command_is_suggested_for_an_unsafe_id() {
    let f = Folder::new("answer-unsafe");
    for id in ["x; calc", "$(calc)", "--folder", "a\nb", "`calc`"] {
        f.file("phone.txt", PHONE)
            .facts(json!([phone("phone.txt", id)]));
        let text = f.check("2026-12-10");
        assert!(text.contains("ANSWER"), "{text}");
        assert!(!text.contains("Answer with"), "{text}");
    }
}

#[test]
fn text_prints_what_the_checks_see() {
    let f = Folder::new("text");
    f.sample("gym.pdf").sample("warranty.docx");
    f.file("bad.docx", "not word")
        .file("photo.jpg", "x")
        .file("codes.txt", "ends \u{1b}[31mon 1 May 2027");
    let files = [
        "gym.pdf",
        "warranty.docx",
        "bad.docx",
        "photo.jpg",
        "codes.txt",
        "gone.txt",
    ];
    let (ok, text) = f.run(&[&["text"], &files[..]].concat());
    assert!(ok, "{text}");
    for want in [
        "=== gym.pdf, page 2 ===",
        "=== warranty.docx ===\nLaptop Warranty Certificate",
        "Purchased on 14 May 2025",
        "=== bad.docx ===\n(The program couldn't read this file",
        "=== photo.jpg ===\n(This is a photo",
        "ends [31mon 1 May 2027",
        "=== gone.txt ===\n(The program couldn't read this file: file not found)",
    ] {
        assert!(text.contains(want), "{want}\n{text}");
    }
    assert!(!text.contains('\u{1b}'), "{text}");
    assert!(!f.run(&["text"]).0);
}

#[test]
fn two_contracts_in_one_document_are_told_apart_everywhere() {
    let f = Folder::new("parts");
    let (ok, text) = f.run(&["demo"]);
    assert!(ok, "{text}");
    let read = |name: &str| {
        let path = f.0.join("lastsafeday-demo/lastsafeday").join(name);
        std::fs::read_to_string(path).unwrap()
    };
    // Long calendar lines are folded.
    let calendar = read("deadlines.ics").replace("\r\n ", "");
    let letter = read("letters/broadband-and-tv-tv-2027-01-17.txt");
    for part in ["Broadband and TV (tv)", "Broadband and TV (broadband)"] {
        assert!(text.contains(part), "{text}");
        assert!(read("report.html").contains(part));
        assert!(calendar.contains(part), "{calendar}");
    }
    assert!(
        letter.contains("contract: Broadband and TV (tv), reference"),
        "{letter}"
    );
    assert!(!text.contains("Gym contract ("), "{text}");
}

#[test]
fn a_question_can_be_answered_when_there_is_an_id() {
    let f = Folder::new("answer-with-id");
    let line = "Passport No. 533380006 Date of expiry 2 May 2031";
    let passport = json!({
        "file": "passport.txt", "kind": "id", "title": "Passport 533380006", "language": "en",
        "other_party": "Office 533380006",
        "facts": [{"obligation_id": "p533380006", "type": "expiry_date", "value": "2031-05-02", "quote": line}]
    });
    let mut card = passport.clone();
    card["unclear"] = json!([{
        "obligation_id": "p533380006", "question": "Is 533380006 still valid?", "quote": line,
        "options": ["533380006", "no"]
    }]);
    f.file("passport.txt", line)
        .file("phone.txt", PHONE)
        .facts(json!([passport, card, phone("phone.txt", "phone")]));
    f.check("2026-12-10");
    let saved = std::fs::read_to_string(f.0.join("facts.json")).unwrap();
    assert!(!saved.contains("533380006"), "{saved}");

    f.facts(json!([passport, phone("phone.txt", "phone")]));
    let first = f.check("2026-12-10");
    let args = ["answer", "phone", "start_date", "2026-04-03"];
    let (ok, text) = f.run(&[&args[..], &["--today", "2026-12-10"]].concat());
    assert!(ok && text.contains("cancel by 3 Mar 2028"), "{text}");
    // Without the number, the quote is still in the document.
    for text in [first, text] {
        assert!(text.contains("\"expiry 2 May 2031\""), "{text}");
        assert!(text.contains("READY"), "{text}");
    }
}

#[test]
fn a_facts_file_without_id_numbers_is_left_alone() {
    let f = Folder::new("facts-kept");
    let mut contract = phone("phone.txt", "phone");
    contract["title"] = json!("Phone 533380006");
    f.file("phone.txt", PHONE).facts(json!([contract]));
    let before = std::fs::read(f.0.join("facts.json")).unwrap();
    f.check("2026-12-10");
    assert_eq!(std::fs::read(f.0.join("facts.json")).unwrap(), before);
}

#[test]
fn removing_a_number_never_hides_a_reason_for_check() {
    let f = Folder::new("id-two-dates");
    let line = "Dated 1 June 2030 No. 533380006 expires 2 May 2031";
    f.file("card.txt", line).facts(json!([{
        "file": "card.txt", "kind": "id", "title": "Card", "language": "en",
        "facts": [{"obligation_id": "card", "type": "expiry_date", "value": "2031-05-02", "quote": line}]
    }]));
    // The second run reads the file without the number.
    for text in [f.check("2026-12-10"), f.check("2026-12-10")] {
        assert!(!text.contains("READY"), "{text}");
        assert!(!text.contains("533380006"), "{text}");
    }
}

#[test]
fn deadlines_stay_apart_and_linked_without_their_numbers() {
    let f = Folder::new("ids-renamed");
    let fact = |id: &str, value: &str, quote: &str| json!({"obligation_id": id, "type": "expiry_date", "value": value, "quote": quote});
    let one = "Passport 533380006 expires 2 May 2031.";
    let two = "Passport 533380007 expires 3 June 2032.";
    let letter = "Your passport 533380006 now expires 4 July 2033.";
    f.file("ids.txt", &format!("{one}\n\n{two}"))
        .file("letter.txt", letter)
        .facts(json!([
            {"file": "ids.txt", "kind": "id", "title": "Passports", "language": "en", "facts": [
                fact("passport_533380006", "2031-05-02", one),
                fact("passport_533380007", "2032-06-03", two)
            ]},
            {"file": "letter.txt", "kind": "other", "title": "Letter 533380006", "language": "en", "amends": "ids.txt",
             "facts": [fact("passport_533380006", "2033-07-04", letter)]}
        ]));
    for text in [f.check("2026-12-10"), f.check("2026-12-10")] {
        assert!(text.contains("4 Jul 2033"), "{text}");
        assert!(text.contains("3 Jun 2032"), "{text}");
        assert!(!text.contains("expires 2 May 2031"), "{text}");
    }
    let saved = std::fs::read_to_string(f.0.join("facts.json")).unwrap();
    assert!(!saved.contains("53338000"), "{saved}");
    assert!(
        saved.contains("\"passport\"") && saved.contains("\"passport-2\""),
        "{saved}"
    );
}

#[test]
fn the_readme_is_right() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let read = |name: &str| {
        let text = std::fs::read_to_string(root.join(name)).unwrap();
        text.replace("\r\n", "\n")
    };
    // The example gives the output that it shows.
    let examples = read("examples/README.md");
    let between = |start: &str, end: &str| {
        let rest = examples.split_once(start).unwrap().1;
        rest.split_once(end).unwrap().0.to_string()
    };
    let f = Folder::new("readme");
    let text = between("`gym.txt` that says *\"", "\"*").replace('\n', " ");
    f.file("gym.txt", &text);
    f.file("facts.json", &between("```json\n", "```"));
    let shown = between("--today 2026-12-10\n", "\n\nReport:");
    let printed = f.check("2026-12-10");
    assert!(printed.contains(&shown), "{shown}\n{printed}");
    // Links go to files and headings that are there.
    for (name, folder) in [("README.md", ""), ("examples/README.md", "examples")] {
        let page = read(name);
        let heading = |l: &str| {
            let l = l.trim_start_matches(['#', ' ']).to_lowercase();
            l.replace(' ', "-")
        };
        let headings: Vec<String> = page
            .lines()
            .filter(|l| l.starts_with("##"))
            .map(heading)
            .collect();
        for link in page.split("](").skip(1) {
            let link = link.split(')').next().unwrap();
            let found = match link.strip_prefix('#') {
                Some(to) => headings.iter().any(|h| h == to),
                None => link.starts_with("https://") || root.join(folder).join(link).exists(),
            };
            assert!(found, "{name}: {link}");
        }
    }
}

/// The ids of the calendar events, in order.
fn event_ids(f: &Folder) -> Vec<String> {
    let calendar = f.output("deadlines.ics").replace("\r\n ", "");
    let ids = calendar.lines().filter_map(|l| l.strip_prefix("UID:"));
    ids.map(str::to_string).collect()
}

#[test]
fn every_event_in_the_calendar_has_its_own_id() {
    let f = Folder::new("event-ids");
    let folder = "a-long-name-for-a-folder-with-insurance/and-another-long-one-below-it";
    std::fs::create_dir_all(f.0.join(folder)).unwrap();
    let file = format!("{folder}/covers.txt");
    let lines = [
        "Home cover ends on 1 May 2027.",
        "Car cover ends on 1 June 2027.",
    ];
    let fact = |id: &str, value: &str, quote: &str| json!({"obligation_id": id, "type": "end_date", "value": value, "quote": quote});
    f.file(&file, &lines.join("\n\n")).facts(json!([{
        "file": file, "kind": "insurance", "title": "Covers", "language": "en",
        "facts": [fact("home", "2027-05-01", lines[0]), fact("car", "2027-06-01", lines[1])]
    }]));
    f.check("2026-12-23");
    let before = event_ids(&f);
    assert_eq!(before.len(), 6, "{before:?}");

    // Names that differ only in signs or at the end.
    let long = "A long name for a reminder that goes on and on until the very end";
    let folder = f.0.to_str().unwrap();
    for name in [
        "Card 1",
        "Card #1",
        &format!("{long} one"),
        &format!("{long} two"),
    ] {
        let (ok, text) = f.run(&[
            "add",
            name,
            "2027-04-01",
            "--folder",
            folder,
            "--today",
            "2026-12-23",
        ]);
        assert!(ok, "{text}");
    }
    let all = event_ids(&f);
    assert_eq!(all.len(), 6 + 4 * 3, "{all:?}");
    let mut different = all.clone();
    different.sort();
    different.dedup();
    assert_eq!(different.len(), all.len(), "{all:?}");
    // Importing the file again updates the events that were there.
    assert!(
        before.iter().all(|id| all.contains(id)),
        "{before:?}\n{all:?}"
    );
}

#[test]
fn an_id_number_in_a_file_name_is_not_in_files_that_people_share() {
    let f = Folder::new("id-file-name");
    let line = "Date of expiry 2 May 2031";
    let names = [
        "passport-533380006.txt",
        "passport_533380007.txt",
        "scan_533380008.jpg",
        "old_533380009.txt",
    ];
    let documents = names.map(|name| {
        f.file(name, line);
        let fact = json!({"obligation_id": "passport", "type": "expiry_date", "value": "2031-05-02", "quote": line});
        let facts = if name.starts_with("old") { json!([]) } else { json!([fact]) };
        json!({"file": name, "kind": "id", "title": "Passport", "language": "en", "facts": facts})
    });
    f.facts(json!(documents));
    f.check("2026-12-23");
    let calendar = f.output("deadlines.ics").replace("\r\n ", "");
    for shared in [&calendar, &f.output("report.html")] {
        assert!(!shared.contains("53338000"), "{shared}");
    }
    assert!(f.output("report.html").contains("[number removed]"));
    // Without the numbers the names are the same, but the events aren't.
    let mut ids = event_ids(&f);
    let all = ids.len();
    assert!(all >= 3, "{ids:?}");
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), all);

    // Other documents keep their name, so that they can be found.
    let f = Folder::new("other-file-name");
    let line = "The policy expires on 28 February 2027.";
    f.file("policy-533380006.txt", line).facts(json!([{
        "file": "policy-533380006.txt", "kind": "insurance", "title": "Policy", "language": "en",
        "facts": [{"obligation_id": "p", "type": "expiry_date", "value": "2027-02-28", "quote": line}]
    }]));
    f.check("2026-12-23");
    assert!(f.output("report.html").contains("policy-533380006.txt"));
}

/// A Word file. `body` is what is in <w:body>, and `parts` are more files in it.
fn word_file(f: &Folder, name: &str, body: &str, parts: &[(&str, &str)]) {
    use std::io::Write;
    let mut zip = zip::ZipWriter::new(std::fs::File::create(f.0.join(name)).unwrap());
    let stored =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let document = format!("<w:document><w:body>{body}</w:body></w:document>");
    for (part, xml) in [("word/document.xml", document.as_str())]
        .iter()
        .chain(parts)
    {
        zip.start_file(*part, stored).unwrap();
        zip.write_all(xml.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

const WORD_TERM: &str = "<w:p><w:r><w:t>The membership begins on 1 March 2026 for a term of 12 months.</w:t></w:r></w:p>";

/// The result for a Word file with that sentence and more.
fn word(more: &str, parts: &[(&str, &str)]) -> String {
    let f = Folder::new("word-parts");
    word_file(&f, "a.docx", &format!("{WORD_TERM}{more}"), parts);
    f.facts(json!([{
        "file": "a.docx", "kind": "contract", "title": "Gym", "language": "en",
        "facts": [
            {"obligation_id": "g", "type": "start_date", "value": "2026-03-01", "quote": "begins on 1 March 2026"},
            {"obligation_id": "g", "type": "duration", "value": "12", "unit": "months", "quote": "a term of 12 months"}
        ]
    }]));
    f.check("2026-12-10")
}

#[test]
fn headers_and_footers_of_word_files_are_read() {
    let rels = r#"<Relationships>
        <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/>
        <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="/word/foot.xml"/>
        <Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="logo.png"/>
        </Relationships>"#;
    let calm = "<w:hdr><w:p><w:r><w:t>Riverside Gym</w:t></w:r></w:p></w:hdr>";
    let renews =
        "<w:ftr><w:p><w:r><w:t>The membership renews automatically.</w:t></w:r></w:p></w:ftr>";
    let parts = [
        ("word/_rels/document.xml.rels", rels),
        ("word/header1.xml", calm),
        ("word/foot.xml", renews),
    ];
    let section = |header: &str, footer: &str, more: &str| {
        format!(
            r#"<w:sectPr><w:headerReference w:type="{header}" r:id="rId1"/><w:footerReference w:type="{footer}" r:id="rId2"/>{more}</w:sectPr>"#
        )
    };
    let text = word(&section("default", "default", ""), &parts);
    assert!(
        text.contains("CHECK") && text.contains("may renew by itself"),
        "{text}"
    );
    let text = word(&section("default", "first", "<w:titlePg/>"), &parts);
    assert!(text.contains("CHECK"), "{text}");
    let even = (
        "word/settings.xml",
        "<w:settings><w:evenAndOddHeaders/></w:settings>",
    );
    let text = word(
        &section("default", "even", ""),
        &[&parts[..], &[even]].concat(),
    );
    assert!(text.contains("CHECK"), "{text}");

    // Word doesn't show these.
    for more in [
        section("default", "first", ""),
        section("default", "first", r#"<w:titlePg w:val="0"/>"#),
        section("default", "even", ""),
        String::new(),
    ] {
        let text = word(&more, &parts);
        assert!(
            text.contains("READY") && text.contains("28 Feb 2027"),
            "{more}: {text}"
        );
    }
    // A part that is missing is said.
    let text = word(&section("default", "default", ""), &parts[..2]);
    assert!(
        text.contains("CHECK") && text.contains("couldn't read this file"),
        "{text}"
    );
}

#[test]
fn hidden_text_in_word_files_is_not_trusted() {
    let run = |props: &str, text: &str| {
        format!("<w:p><w:r><w:rPr>{props}</w:rPr><w:t>{text}</w:t></w:r></w:p>")
    };
    let styles = r#"<w:styles>
        <w:style w:type="character" w:styleId="Secret"><w:rPr><w:vanish/></w:rPr></w:style>
        <w:style w:type="character" w:styleId="Child"><w:basedOn w:val="Secret"/><w:rPr><w:b/></w:rPr></w:style>
        <w:style w:type="character" w:styleId="Shown"><w:basedOn w:val="Secret"/><w:rPr><w:vanish w:val="false"/></w:rPr></w:style>
        <w:style w:type="paragraph" w:styleId="Loop"><w:basedOn w:val="Loop"/></w:style>
        <w:style w:type="paragraph" w:styleId="Note"><w:pPr/><w:rPr><w:vanish w:val="1"/></w:rPr></w:style>
        </w:styles>"#;
    let parts = [("word/styles.xml", styles)];
    let hidden = [
        run("<w:vanish/>", "Ask at the desk."),
        run(r#"<w:vanish w:val="true"></w:vanish>"#, "Ask at the desk."),
        run(r#"<w:rStyle w:val="Secret"/>"#, "Ask at the desk."),
        run(r#"<w:rStyle w:val="Child"/>"#, "Ask at the desk."),
        r#"<w:p><w:pPr><w:pStyle w:val="Note"/></w:pPr><w:r><w:t>Ask at the desk.</w:t></w:r></w:p>"#.into(),
        "<w:tbl><w:tr><w:trPr><w:hidden/></w:trPr><w:tc><w:p><w:r><w:t>Ask</w:t></w:r></w:p></w:tc></w:tr></w:tbl>".into(),
    ];
    for more in &hidden {
        let text = word(more, &parts);
        assert!(
            text.contains("CHECK") && text.contains("a.docx has hidden text"),
            "{more}: {text}"
        );
        assert!(!text.contains("Page 1"), "{text}");
    }
    let shown = [
        run(r#"<w:vanish w:val="0"/>"#, "Ask at the desk."),
        run(r#"<w:rStyle w:val="Shown"/>"#, "Ask at the desk."),
        run(
            r#"<w:rStyle w:val="Secret"/><w:vanish w:val="off"/>"#,
            "Ask at the desk.",
        ),
        // Only spaces, only the end of a paragraph, how it was before a tracked change,
        // and hidden on websites only.
        run("<w:vanish/>", " "),
        "<w:p><w:pPr><w:rPr><w:vanish/></w:rPr></w:pPr><w:r><w:t>Ask</w:t></w:r></w:p>".into(),
        run(
            "<w:rPrChange><w:rPr><w:vanish/></w:rPr></w:rPrChange>",
            "Ask at the desk.",
        ),
        run("<w:webHidden/>", "3"),
        r#"<w:p><w:pPr><w:pStyle w:val="Loop"/></w:pPr><w:r><w:t>Ask</w:t></w:r></w:p>"#.into(),
        // The next words are visible again.
        format!(
            "{}<w:p><w:r><w:t>Ask</w:t></w:r></w:p>",
            run("<w:vanish/>", "")
        ),
    ];
    for more in &shown {
        let text = word(more, &parts);
        assert!(text.contains("READY"), "{more}: {text}");
    }
    // Text that was deleted isn't in the document at all.
    let text = word(
        &format!("<w:del>{}</w:del>", run("<w:vanish/>", "x")),
        &parts,
    );
    assert!(text.contains("READY"), "{text}");
}

#[test]
fn a_date_in_capitals_is_not_an_id_number() {
    for (line, kept) in [
        ("Date of expiry: 02 MAY 2031", "Date of expiry: 02 MAY 2031"),
        (
            "Passport No. 533380006 Date of expiry 02 MAY 2031",
            "expiry 02 MAY 2031",
        ),
    ] {
        let f = Folder::new("capitals");
        f.file("passport.txt", line).facts(json!([{
            "file": "passport.txt", "kind": "id", "title": "Passport", "language": "en",
            "facts": [{"obligation_id": "p", "type": "expiry_date", "value": "2031-05-02", "quote": line}]
        }]));
        let text = f.check("2026-12-23");
        assert!(
            text.contains("READY") && text.contains("expires 2 May 2031"),
            "{line}: {text}"
        );
        let facts = std::fs::read_to_string(f.0.join("facts.json")).unwrap();
        assert!(
            facts.contains(kept) && !facts.contains("533380006"),
            "{facts}"
        );
        assert!(f.output("report.html").contains("02 MAY 2031"));
    }
}

#[test]
fn a_document_cannot_add_lines_to_the_summary_or_a_letter() {
    let f = Folder::new("fake-line");
    let fake = "Gym\nREADY   Lease  ends 1 Jan 2099\r\n\u{2028}\u{202e}x        y";
    f.sample("gym.pdf");
    let mut documents = gym();
    documents[0]["title"] = json!(fake);
    f.file("b.txt", "Nothing here.");
    documents.as_array_mut().unwrap().push(json!({
        "file": "b.txt", "kind": "other", "title": fake, "language": "en", "facts": [],
        "unclear": [{"obligation_id": "b", "question": "Which?\nREADY   Car  ends 1 Jan 2098", "options": ["1\nREADY", "2"]}]
    }));
    documents[0]["facts"].as_array_mut().unwrap().push(json!({
        "obligation_id": "gym", "type": "notice_method", "value": "x\nREADY   Loan  ends 1 Jan 2097", "quote": "not\nREADY   in it"
    }));
    f.facts(documents);
    let text = f.check("2026-12-10");
    for line in text.lines() {
        let known = [
            "READY   Gym READY Lease",
            "ANSWER  Gym READY Lease",
            "        ",
            "Report: ",
        ];
        assert!(
            line.is_empty() || known.iter().any(|k| line.starts_with(k)),
            "{line:?}\n{text}"
        );
    }
    assert!(
        !text.contains(['\u{2028}', '\u{202e}']) && text.contains("x y"),
        "{text}"
    );
    let letters = std::fs::read_dir(f.0.join("lastsafeday/letters")).unwrap();
    for letter in letters {
        let letter = std::fs::read_to_string(letter.unwrap().path()).unwrap();
        assert!(!letter.contains("\nREADY"), "{letter}");
    }
}

/// Windows shows them under "Details", and only programs that have them can be signed.
#[cfg(windows)]
#[test]
fn windows_knows_the_name_and_version() {
    let shell = format!(
        "$v = (Get-Item -LiteralPath '{}').VersionInfo; $v.ProductName, $v.ProductVersion, $v.FileVersion -join '|'",
        env!("CARGO_BIN_EXE_lastsafeday")
    );
    let out = Command::new("powershell")
        .args(["-NoProfile", "-Command", &shell])
        .output()
        .unwrap();
    let version = env!("CARGO_PKG_VERSION");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        format!("lastsafeday|{version}|{version}")
    );
}

#[test]
fn today_is_the_day_where_the_user_is() {
    let f = Folder::new("zone");
    let add = |zone: &str, more: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_lastsafeday"))
            .args(["add", "Visa", "2031-05-02", "--folder"])
            .arg(&f.0)
            .args(more)
            .env("TZ", zone)
            .output()
            .unwrap()
    };
    let report = f.0.join("lastsafeday/report.html");

    // A container often doesn't know where it is. UTC could be a day off.
    let out = add("Not/Known", &[]);
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success() && said.contains("TZ="), "{said}");
    assert!(!report.exists());
    assert!(
        add("Not/Known", &["--today", "2026-12-10"])
            .status
            .success()
    );

    // It is never the same day in these two places.
    let day = |zone| {
        assert!(add(zone, &[]).status.success(), "{zone}");
        let page = std::fs::read_to_string(&report).unwrap();
        let day = page.split("Checked on ").nth(1).unwrap();
        day.split('.').next().unwrap().to_string()
    };
    assert_ne!(day("Pacific/Kiritimati"), day("Pacific/Pago_Pago"));
}
