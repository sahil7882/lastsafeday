//! Runs `scan` against a fake Ollama that records what it is sent.

mod common;

use common::{GEMINI_KEY, KEY, OPENAI_KEY, ollama, online, says};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        // Tests run at the same time, so two must never share a folder.
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let p = std::env::temp_dir().join(format!(
            "lastsafeday-scan-{name}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&p).unwrap();
        Self(p)
    }
    fn file(&self, name: &str, text: &str) -> &Self {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
        self
    }
    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.0.join(name)).unwrap()
    }
    fn scan(&self, port: u16, more: &[&str]) -> (bool, String) {
        let port = port.to_string();
        self.scan_with(&[&["--port", &port], more].concat())
    }
    fn scan_with(&self, more: &[&str]) -> (bool, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_lastsafeday"))
            .current_dir(&self.0)
            .args(["scan", "--today", "2026-12-10"])
            .args(more)
            // Documents must not go through a proxy.
            .env("HTTP_PROXY", "http://127.0.0.1:9")
            .env("ALL_PROXY", "http://127.0.0.1:9")
            .env("OLLAMA_API_BASE_URL", "http://127.0.0.1:9")
            .output()
            .unwrap();
        let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
        text.push_str(&String::from_utf8_lossy(&out.stderr));
        (out.status.success(), text)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const GYM: &str = "GYM. Gym Ltd. The membership begins on 1 March 2026 for a term of 12 months. \
You may cancel by giving 60 days' notice before the end of the term.";

/// The filled-in form. Each contract is a name and its facts.
fn form(kind: &str, party: Value, contracts: &[(&str, Value)]) -> Value {
    let contracts: Vec<Value> = contracts
        .iter()
        .map(|(about, facts)| json!({"about": about, "facts": facts}))
        .collect();
    json!({
        "all_sentences_with_dates_or_periods": [], "changes_an_earlier_contract": false,
        "kind": kind, "title": format!("My {kind}"), "other_party": party, "language": "en",
        "contracts": contracts
    })
}

fn gym_form() -> Value {
    let facts = json!([
        {"fact": "start_date", "quote": "The membership begins on 1 March 2026", "value": "2026-03-01"},
        {"fact": "duration", "quote": "a term of 12 months", "value": 12, "unit": "months"},
        {"fact": "notice_period", "quote": "60 days' notice before the end of the term", "value": 60, "unit": "days"},
        {"fact": "notice_counts_back_to", "quote": "before the end of the term", "value": "end_of_term"}
    ]);
    form("contract", json!("Gym Ltd"), &[("gym", facts)])
}

fn gym() -> Value {
    says("stop", &gym_form().to_string())
}

#[test]
fn documents_are_read_checked_and_saved() {
    let f = Folder::new("good");
    f.file("sub/gym.txt", GYM)
        .file("photo.heic", "x")
        .file("notes.csv", "x")
        .file(".hidden/a.txt", "x")
        .file("lastsafeday/old.txt", "x");
    let (port, requests) = ollama(vec![("GYM", gym())]);
    let (ok, text) = f.scan(port, &[]);
    assert!(ok, "{text}");
    assert!(text.contains("READY   My contract"), "{text}");
    assert!(text.contains("cancel by 30 Dec 2026"), "{text}");
    assert!(text.contains("Reading 2 of 2: sub/gym.txt"), "{text}");
    assert!(text.contains("scan can't open HEIC photos"), "{text}");
    assert!(f.read("facts.json").contains("sub/gym.txt"));

    let sent = requests.lock().unwrap();
    let [sent] = sent.as_slice() else {
        panic!("{sent:?}")
    };
    assert_eq!(sent["model"], "qwen3.5:4b");
    assert_eq!(sent["stream"], false);
    assert_eq!(sent["think"], false);
    assert_eq!(sent["truncate"], false);
    assert_eq!(sent["shift"], false);
    assert_eq!(sent["options"]["num_ctx"], 8192);
    assert_eq!(sent["options"]["temperature"].as_f64(), Some(0.0));
    assert!(sent.get("tools").is_none(), "{sent}");
    let format = sent["format"].to_string();
    assert!(!format.contains("$ref"), "{format}");
    // The model fills in the fields in this order.
    let order: Vec<_> = ["all_sentences", "contracts\"", "\"about", "\"facts"]
        .iter()
        .map(|k| format.find(k).unwrap())
        .collect();
    assert!(order.is_sorted(), "{format}");
    assert_eq!(sent["messages"][0]["role"], "system");
    assert!(
        sent["messages"][1]["content"]
            .as_str()
            .unwrap()
            .contains(GYM)
    );
}

#[test]
fn ollama_can_run_somewhere_else() {
    let f = Folder::new("elsewhere");
    f.file("gym.txt", GYM);
    let (port, requests) = ollama(vec![("GYM", gym())]);

    // It says where the documents go, and nothing changes when nobody is there.
    let (ok, text) = f.scan_with(&["--ollama", "ollama.invalid:11434"]);
    assert!(
        !ok && text.contains("sent to Ollama at ollama.invalid:11434"),
        "{text}"
    );
    assert!(
        text.contains("can't reach Ollama at ollama.invalid:11434"),
        "{text}"
    );
    assert!(!f.0.join("facts.json").exists());

    // Which of the two counts would be a guess.
    let (ok, text) = f.scan(port, &["--ollama", "ollama.invalid:11434"]);
    assert!(!ok && text.contains("cannot be used with"), "{text}");
    assert!(requests.lock().unwrap().is_empty());

    let (ok, text) = f.scan_with(&["--ollama", &format!("localhost:{port}")]);
    assert!(ok && text.contains("cancel by 30 Dec 2026"), "{text}");
    assert!(!text.contains("sent to Ollama"), "{text}");
}

#[test]
fn earlier_facts_are_only_replaced_when_asked() {
    let f = Folder::new("replace");
    f.file("gym.txt", GYM).file("facts.json", "mine");
    let (port, requests) = ollama(vec![("GYM", gym())]);
    let (ok, text) = f.scan(port, &[]);
    assert!(!ok && text.contains("--replace"), "{text}");
    assert_eq!(f.read("facts.json"), "mine");
    assert!(requests.lock().unwrap().is_empty());
    let (ok, text) = f.scan(port, &["--replace"]);
    assert!(ok && f.read("facts.json").contains("gym.txt"), "{text}");
}

#[test]
fn unusable_replies_become_questions_and_the_rest_goes_on() {
    let f = Folder::new("bad");
    f.file("a.txt", "CUT")
        .file("b.txt", "PROSE")
        .file("c.txt", GYM);
    let (port, _) = ollama(vec![
        ("CUT", says("length", "{\"kind\": \"contract\"")),
        ("PROSE", says("stop", "I think it ends in May.")),
        ("GYM", gym()),
    ]);
    let (ok, text) = f.scan(port, &[]);
    assert!(ok, "{text}");
    assert!(text.contains("its reply was too long"), "{text}");
    assert!(text.contains("doesn't follow the facts format"), "{text}");
    assert_eq!(text.matches("ANSWER").count(), 2, "{text}");
    assert_eq!(text.matches("READY").count(), 1, "{text}");
}

#[test]
fn a_photo_is_copied_first_and_never_ready() {
    let f = Folder::new("photo");
    f.file("gym.jpg", "photo");
    let (port, requests) = ollama(vec![
        ("Copy all the text", says("stop", GYM)),
        ("GYM", gym()),
    ]);
    let (ok, text) = f.scan(port, &[]);
    assert!(ok && !text.contains("READY"), "{text}");
    assert!(
        text.contains("CHECK") && text.contains("cancel by 30 Dec 2026"),
        "{text}"
    );
    assert!(text.contains("compare it with the original"), "{text}");
    let sent = requests.lock().unwrap();
    assert_eq!(sent.len(), 2);
    let copy = sent[0]["messages"].as_array().unwrap();
    assert_eq!(
        copy.last().unwrap()["images"],
        json!(["cGhvdG8="]),
        "{copy:?}"
    );
    assert!(sent[0].get("format").is_none(), "{:?}", sent[0]);
}

#[test]
fn a_date_in_a_photo_that_can_be_read_two_ways_is_asked_about() {
    let f = Folder::new("photo-date");
    f.file("card.png", "photo");
    let line = "CARD. Valid until 03/04/2027.";
    let facts = json!([{"fact": "expiry_date", "quote": line, "value": "2027-04-03"}]);
    let card = form("other", json!(""), &[("card", facts)]);
    let (port, _) = ollama(vec![
        ("Copy all the text", says("stop", line)),
        ("CARD", says("stop", &card.to_string())),
    ]);
    let (ok, text) = f.scan(port, &[]);
    assert!(ok && text.contains("ANSWER"), "{text}");
    assert!(
        text.contains("4 Mar 2027 or 3 Apr 2027") || text.contains("3 Apr 2027 or 4 Mar 2027"),
        "{text}"
    );
}

fn scanned_pdf(widths: &[usize]) -> Vec<u8> {
    let pages: Vec<_> = widths.iter().map(|w| (*w, 842, "")).collect();
    pdf(&pages)
}

/// A PDF whose pages have a grey picture with this width in pixels (0 for none)
/// and this height on the page, and some text.
fn pdf(pages: &[(usize, usize, &str)]) -> Vec<u8> {
    let mut objects = vec![b"<</Type/Catalog/Pages 2 0 R>>".to_vec(), vec![]];
    let mut kids = String::new();
    for (w, height, text) in pages {
        let n = objects.len();
        let mut image = Vec::new();
        let mut content = format!("BT /F 9 Tf 20 600 Td ({text}) Tj ET");
        if *w > 0 {
            image = vec![200; w * 400];
            content += &format!(" q 595 0 0 {height} 0 0 cm /I Do Q");
        }
        let mut object = format!("<</Type/XObject/Subtype/Image/Width {w}/Height 400/ColorSpace/DeviceGray/BitsPerComponent 8/Length {}>>stream\n", image.len()).into_bytes();
        object.extend(image);
        object.extend(b"\nendstream");
        objects.push(object);
        objects.push(
            format!("<</Length {}>>stream\n{content}\nendstream", content.len()).into_bytes(),
        );
        objects.push(format!("<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]/Resources<</Font<</F<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>>>/XObject<</I {} 0 R>>>>/Contents {} 0 R>>", n + 1, n + 2).into_bytes());
        kids += &format!("{} 0 R ", n + 3);
    }
    objects[1] = format!("<</Type/Pages/Count {}/Kids[{kids}]>>", pages.len()).into_bytes();
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for (i, o) in objects.iter().enumerate() {
        table += &format!("{:010} 00000 n \n", pdf.len());
        pdf.extend(format!("{} 0 obj\n", i + 1).into_bytes());
        pdf.extend(o);
        pdf.extend(b"\nendobj\n");
    }
    let start = pdf.len();
    table += &format!(
        "trailer<</Size {}/Root 1 0 R>>\nstartxref\n{start}\n%%EOF",
        objects.len() + 1
    );
    pdf.extend(table.into_bytes());
    pdf
}

#[test]
fn every_page_of_a_scanned_pdf_is_copied() {
    let f = Folder::new("scanned");
    std::fs::write(f.0.join("gym.pdf"), scanned_pdf(&[400, 0, 500])).unwrap();
    let (port, requests) = ollama(vec![
        ("Copy all the text", says("stop", GYM)),
        ("GYM", gym()),
    ]);
    let (ok, text) = f.scan(port, &[]);
    assert!(ok && !text.contains("READY"), "{text}");
    assert!(
        text.contains("CHECK") && text.contains("cancel by 30 Dec 2026"),
        "{text}"
    );
    assert!(text.contains("Read from a scan"), "{text}");
    let sent = requests.lock().unwrap();
    assert_eq!(sent.len(), 3, "two pages with a picture, then the facts");
    let image = |i: usize| sent[i]["messages"].to_string();
    assert!(image(0).contains("iVBORw0KGgo"), "a PNG file");
    assert_ne!(image(0), image(1));
    assert!(image(2).contains("gym.pdf, page 3"), "{}", image(2));
}

#[test]
fn a_scanned_pdf_is_never_read_in_part() {
    for (name, pages, why) in [
        // The picture on page 2 is too small to be a page.
        (
            "scanned-small",
            vec![400, 20],
            "page 2: it isn't one picture",
        ),
        ("scanned-long", vec![0; 31], "more than 30 scanned pages"),
        ("scanned-empty", vec![0], "no text was found in it"),
    ] {
        let f = Folder::new(name);
        std::fs::write(f.0.join("a.pdf"), scanned_pdf(&pages)).unwrap();
        let (port, requests) = ollama(vec![]);
        let (ok, text) = f.scan(port, &[]);
        assert!(
            ok && text.contains("ANSWER") && text.contains(why),
            "{text}"
        );
        assert!(requests.lock().unwrap().is_empty());
    }
}

#[test]
fn a_photo_without_text_is_reported() {
    let f = Folder::new("photo-empty");
    f.file("wall.jpg", "photo");
    let (port, _) = ollama(vec![("Copy all the text", says("stop", " "))]);
    let (ok, text) = f.scan(port, &[]);
    assert!(ok && text.contains("no text was found in it"), "{text}");
}

#[test]
fn id_numbers_are_not_saved() {
    let f = Folder::new("id");
    let line = "Passport No. X1234567. Date of expiry: 2 May 2031.";
    f.file("passport.txt", line);
    let facts = json!([{"fact": "expiry_date", "quote": line, "value": "2031-05-02"}]);
    let mut reading = form("id", json!(""), &[("passport X1234567", facts)]);
    reading["title"] = json!("Passport X1234567");
    let (port, _) = ollama(vec![("Passport", says("stop", &reading.to_string()))]);
    let (ok, text) = f.scan(port, &[]);
    assert!(ok && text.contains("2 May 2031"), "{text}");
    for saved in [
        text,
        f.read("facts.json"),
        f.read("lastsafeday/report.html"),
    ] {
        assert!(!saved.contains("1234567"), "{saved}");
    }
}

#[test]
fn nothing_is_read_without_a_local_model() {
    let f = Folder::new("remote");
    f.file("gym.txt", GYM);
    let (port, requests) = ollama(vec![("GYM", gym())]);
    let (ok, text) = f.scan(port, &["--model", "far"]);
    assert!(!ok && text.contains("Ollama's servers"), "{text}");
    let (ok, text) = f.scan(port, &["--model", "missing"]);
    assert!(!ok && text.contains("ollama pull missing"), "{text}");
    assert!(requests.lock().unwrap().is_empty());
    // Port 9 is never Ollama.
    let (ok, text) = f.scan(9, &[]);
    assert!(!ok && text.contains("https://ollama.com"), "{text}");
    assert!(!f.0.join("facts.json").exists());
}

const LETTER: &str = "LETTER from Gym Ltd. Change to your contract: from now on, you must give \
90 days' notice before the end of the term.";

/// A folder with the gym contract and a letter, and what the AI says about the letter.
fn with_letter(name: &str, letter: &str, flagged: bool, more: &[(&str, &str)]) -> String {
    let f = Folder::new(name);
    f.file("gym.txt", GYM).file("letter.txt", letter);
    for (file, text) in more {
        f.file(file, text);
    }
    let facts = json!([{
        "fact": "notice_period", "quote": "90 days' notice before the end of the term",
        "value": 90, "unit": "days"
    }]);
    let mut reading = form("contract", json!("Gym Ltd"), &[("membership", facts)]);
    reading["changes_an_earlier_contract"] = json!(flagged);
    let (port, _) = ollama(vec![
        ("LETTER", says("stop", &reading.to_string())),
        ("GYM", gym()),
    ]);
    let (ok, text) = f.scan(port, &[]);
    assert!(ok, "{text}");
    text
}

#[test]
fn a_letter_changes_the_contract() {
    // 90 days before 28 February 2027.
    let text = with_letter("letter", LETTER, true, &[]);
    assert!(text.contains("30 Nov 2026"), "{text}");
    assert!(!text.contains("30 Dec 2026"), "{text}");
}

#[test]
fn an_unclear_letter_never_leaves_the_old_date_ready() {
    let plain = LETTER.replace("Change to your contract: from", "From");
    let cases = [
        // The AI missed it, or its words don't show it.
        ("missed", LETTER, false, vec![]),
        ("words", plain.as_str(), true, vec![]),
        // Two contracts with the same company.
        ("two", LETTER, true, vec![("other.txt", GYM)]),
    ];
    for (name, letter, flagged, more) in cases {
        let text = with_letter(name, letter, flagged, &more);
        assert!(!text.contains("READY"), "{name}: {text}");
        assert!(text.contains("may change this document"), "{name}: {text}");
    }
}

#[test]
fn a_letter_from_someone_else_changes_nothing() {
    let letter = LETTER.replace("Gym Ltd", "Pool Ltd");
    let text = with_letter("else", &letter, false, &[]);
    assert!(text.contains("cancel by 30 Dec 2026"), "{text}");
    assert_eq!(text.matches("READY").count(), 1, "{text}");
}

#[test]
fn two_contracts_never_share_an_id() {
    let mut reading = gym_form();
    let again = reading["contracts"][0].clone();
    reading["contracts"].as_array_mut().unwrap().push(again);
    let r = lastsafeday::ai::parse(&reading.to_string()).unwrap();
    let ids: Vec<_> = r.facts.iter().map(|f| f.obligation_id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "gym", "gym", "gym", "gym", "gym-2", "gym-2", "gym-2", "gym-2"
        ]
    );
}

/// Scans a guarantee for which the AI calculated the expiry date itself.
fn guarantee(name: &str, gap: &str, sentence: &str, expiry: &str) -> String {
    guarantee_and(name, gap, sentence, "", expiry)
}

fn guarantee_and(name: &str, gap: &str, sentence: &str, more: &str, expiry: &str) -> String {
    let f = Folder::new(name);
    let text = format!("WASHER. Date of purchase: 3 August 2024{gap}{sentence}{more}");
    f.file("washer.txt", &text);
    let facts = json!([
        {"fact": "purchase_date", "quote": "Date of purchase: 3 August 2024", "value": "2024-08-03"},
        {"fact": "expiry_date", "quote": sentence, "value": expiry}
    ]);
    let reading = form("warranty", json!(""), &[("washer", facts)]);
    let (port, _) = ollama(vec![("WASHER", says("stop", &reading.to_string()))]);
    let (ok, text) = f.scan(port, &[]);
    assert!(ok, "{text}");
    text
}

#[test]
fn a_date_the_ai_calculated_is_calculated_again() {
    let sentence = "The guarantee is valid for three years from the date of purchase.";
    // Three years that start on 3 August end on 2 August.
    for (name, gap, expiry) in [
        ("day-off", "\n", "2027-08-03"),
        ("same", "\n", "2027-08-02"),
        ("paragraph", "\n\n", "2027-08-03"),
        // The quote includes the full stop, and the next sentence has another length.
        ("next", "\n", "2027-08-03"),
    ] {
        let more = if name == "next" {
            "\nRepairs are normally finished within 10 days."
        } else {
            ""
        };
        let text = guarantee_and(name, gap, sentence, more, expiry);
        assert!(text.contains("READY   My warranty"), "{name}: {text}");
        assert!(text.contains("ends 2 Aug 2027"), "{name}: {text}");
        assert!(!text.contains("3 Aug 2027"), "{name}: {text}");
    }
}

#[test]
fn a_calculated_date_is_not_ready_when_the_length_is_unclear() {
    let good = "The guarantee is valid for three years from the date of purchase.";
    for (name, sentence, expiry) in [
        // Another date than the length gives.
        ("far", good, "2029-08-03"),
        // Counted from something else, or it doesn't say from what.
        (
            "delivery",
            "The guarantee is valid for three years from the date of delivery.",
            "2027-08-03",
        ),
        (
            "nothing",
            "The guarantee is valid for three years.",
            "2027-08-03",
        ),
        // Not a fixed length, or only under a condition.
        (
            "up-to",
            "The guarantee is valid for up to three years from the date of purchase.",
            "2027-08-03",
        ),
        (
            "if",
            "If you register, the guarantee is valid for three years from the date of purchase.",
            "2027-08-03",
        ),
        (
            "not",
            "The guarantee is not valid for three years from the date of purchase.",
            "2027-08-03",
        ),
        // Two lengths, in one sentence or in two.
        (
            "two",
            "The guarantee is valid for three years from the date of purchase and the motor for ten years.",
            "2027-08-03",
        ),
        (
            "other",
            "The guarantee is valid for three years from the date of purchase.\n\nThe guarantee lasts five years.",
            "2027-08-03",
        ),
        // Another date that could change the meaning.
        (
            "date",
            "From 1 May 2025 the guarantee is valid for three years from the date of purchase.",
            "2027-08-03",
        ),
        // Another kind of period.
        (
            "claim",
            "Claims must be made within three years from the date of purchase.",
            "2027-08-03",
        ),
    ] {
        let text = guarantee(name, "\n", sentence, expiry);
        assert!(!text.contains("READY"), "{name}: {text}");
    }
}

#[test]
fn a_quote_with_its_full_stop_stays_in_its_sentence() {
    let f = Folder::new("full-stop");
    let text = "FLAT. The term ends on 31 May 2027. You must give 30 days' notice. Rent is due at the end of the month.";
    f.file("flat.txt", text);
    let facts = json!([
        {"fact": "end_date", "quote": "The term ends on 31 May 2027.", "value": "2027-05-31"},
        {"fact": "notice_period", "quote": "You must give 30 days' notice.", "value": 30, "unit": "days"}
    ]);
    let flat = form("contract", json!(""), &[("flat", facts)]);
    let (port, _) = ollama(vec![("FLAT", says("stop", &flat.to_string()))]);
    let (ok, text) = f.scan(port, &[]);
    assert!(
        ok && text.contains("What does the notice count back to?"),
        "{text}"
    );
    // The same without a fixed term.
    let rolling = "FLAT. You must give 30 days' notice. Rent is due at the end of the month.";
    f.file("flat.txt", rolling);
    let facts = json!([{"fact": "notice_period", "quote": "You must give 30 days' notice.", "value": 30, "unit": "days"}]);
    let flat = form("contract", json!(""), &[("flat", facts)]);
    let (port, _) = ollama(vec![("FLAT", says("stop", &flat.to_string()))]);
    let (ok, text) = f.scan(port, &["--replace"]);
    assert!(ok && !text.contains("READY"), "{text}");
}

#[test]
fn a_scanned_page_among_text_pages_is_never_overlooked() {
    let extra = "ANNEX. The membership ends on 30 June 2026.";
    for (name, second, status) in [
        ("mixed", (400, 842, ""), "CHECK"),
        // A scanning app wrote its name on the page.
        ("mixed-app", (400, 842, "Made with an app"), "CHECK"),
        // A logo, and an empty page.
        ("logo", (400, 60, "Thank you"), "READY"),
        ("blank", (0, 0, ""), "READY"),
    ] {
        let f = Folder::new(name);
        std::fs::write(f.0.join("gym.pdf"), pdf(&[(0, 0, GYM), second])).unwrap();
        let (port, requests) = ollama(vec![
            ("Copy all the text", says("stop", extra)),
            ("GYM", gym()),
        ]);
        let (ok, text) = f.scan(port, &[]);
        assert!(
            ok && text.contains(&format!("{status}   My contract")),
            "{name}: {text}"
        );
        let sent = requests.lock().unwrap();
        let read = sent.last().unwrap()["messages"].to_string();
        let picture = status == "CHECK";
        assert_eq!(
            text.contains("Page 2 of gym.pdf is a picture"),
            picture,
            "{name}: {text}"
        );
        assert_eq!(read.contains(extra), picture, "{name}: {read}");
    }
}

#[test]
fn text_that_a_scanner_added_is_never_ready() {
    let more = "The club is open every day of the week. Please bring a towel, clean shoes and your member card. ".repeat(3);
    let long = format!("{GYM} {more}");
    // 3 Tr makes the text after it invisible.
    let hidden = format!(") Tj 3 Tr ({long}");
    let around = format!("{GYM}) Tj q 3 Tr (Hidden words) Tj Q ({more}");
    let restored = format!(") Tj q 3 Tr Q ({long}");
    for (name, page, status) in [
        ("ocr", (400, 842, hidden.as_str()), "CHECK"),
        ("ocr-visible", (400, 842, long.as_str()), "CHECK"),
        ("hidden", (0, 0, hidden.as_str()), "CHECK"),
        ("hidden-words", (0, 0, around.as_str()), "CHECK"),
        ("text", (0, 0, long.as_str()), "READY"),
        ("text-logo", (400, 60, long.as_str()), "READY"),
        ("nothing-hidden", (0, 0, restored.as_str()), "READY"),
    ] {
        let f = Folder::new(name);
        std::fs::write(f.0.join("gym.pdf"), pdf(&[page])).unwrap();
        let (port, requests) = ollama(vec![("GYM", gym())]);
        let (ok, text) = f.scan(port, &[]);
        assert!(
            ok && text.contains(&format!("{status}   My contract"))
                && text.contains("cancel by 30 Dec 2026"),
            "{name}: {text}"
        );
        let noted = text.contains("Page 1 of gym.pdf has a large picture or invisible text");
        assert_eq!(noted, status == "CHECK", "{name}: {text}");
        assert_eq!(
            requests.lock().unwrap().len(),
            1,
            "{name}: the text is there already"
        );
    }
}

fn letter_form() -> Value {
    let facts = json!([{
        "fact": "notice_period", "quote": "90 days' notice before the end of the term",
        "value": 90, "unit": "days"
    }]);
    let mut form = form("contract", json!("Gym Ltd"), &[("membership", facts)]);
    form["changes_an_earlier_contract"] = json!(true);
    form
}

/// A second scan of `f` must lead to the same facts as reading everything again.
fn same_as_everything(f: &Folder, port: u16) {
    let kept = f.read("facts.json");
    let (ok, text) = f.scan(port, &["--replace"]);
    assert!(ok, "{text}");
    assert_eq!(kept, f.read("facts.json"));
}

#[test]
fn only_new_and_changed_documents_are_read_again() {
    let f = Folder::new("again");
    f.file("gym.txt", GYM);
    let (port, requests) = ollama(vec![
        ("LETTER", says("stop", &letter_form().to_string())),
        ("GYM", gym()),
    ]);
    let read = || std::mem::take(&mut *requests.lock().unwrap()).len();
    assert!(f.scan(port, &[]).1.contains("cancel by 30 Dec 2026"));
    assert_eq!(read(), 1);

    // Nothing new needs no model, and says so. Port 9 is never Ollama.
    let (ok, text) = f.scan(9, &[]);
    assert!(ok && text.contains("Nothing new to read"), "{text}");
    assert!(text.contains("READY"), "{text}");

    // A new letter still changes the contract that was read before.
    f.file("letter.txt", LETTER);
    let (ok, text) = f.scan(port, &[]);
    assert!(ok && text.contains("Reading 1 of 1: letter.txt"), "{text}");
    assert!(text.contains("1 document hasn't changed"), "{text}");
    assert!(
        text.contains("30 Nov 2026") && !text.contains("30 Dec 2026"),
        "{text}"
    );
    assert_eq!(read(), 1);
    same_as_everything(&f, port);
    assert_eq!(read(), 2);

    // A renamed document isn't read again, and a missing one is gone. Then
    // nothing of the letter may be left in the contract.
    std::fs::rename(f.0.join("gym.txt"), f.0.join("sport.txt")).unwrap();
    std::fs::remove_file(f.0.join("letter.txt")).unwrap();
    let (ok, text) = f.scan(9, &[]);
    assert!(ok && text.contains("cancel by 30 Dec 2026"), "{text}");
    let facts = f.read("facts.json");
    assert!(
        facts.contains("sport.txt") && !facts.contains("gym.txt") && !facts.contains("letter.txt"),
        "{facts}"
    );
    same_as_everything(&f, port);
    read();

    // The same size and time don't hide a change.
    let path = f.0.join("sport.txt");
    let time = std::fs::metadata(&path).unwrap().modified().unwrap();
    f.file("sport.txt", &GYM.replace("60 days", "61 days"));
    let file = std::fs::File::options().write(true).open(&path).unwrap();
    file.set_modified(time).unwrap();
    drop(file);
    let (_, text) = f.scan(port, &[]);
    assert_eq!(read(), 1, "{text}");
}

#[test]
fn a_document_that_failed_is_read_again() {
    let f = Folder::new("failed");
    f.file("gym.txt", GYM).file("bad.txt", "BAD.");
    let (port, _) = ollama(vec![("BAD", says("stop", "nonsense")), ("GYM", gym())]);
    assert!(f.scan(port, &[]).1.contains("This document wasn't read"));
    let (port, requests) = ollama(vec![("BAD", gym())]);
    let (ok, text) = f.scan(port, &[]);
    assert!(ok && !text.contains("wasn't read"), "{text}");
    assert_eq!(requests.lock().unwrap().len(), 1);
}

#[test]
fn facts_from_someone_else_are_never_replaced_by_a_second_scan() {
    let f = Folder::new("edited");
    f.file("gym.txt", GYM);
    let (port, requests) = ollama(vec![("GYM", gym())]);
    f.scan(port, &[]);
    // Claude or the user wrote it again.
    let mine = f.read("facts.json").replace("My contract", "Mine");
    f.file("facts.json", &mine);
    let (ok, text) = f.scan(port, &[]);
    assert!(!ok && text.contains("--replace"), "{text}");
    assert_eq!(f.read("facts.json"), mine);
    assert_eq!(requests.lock().unwrap().len(), 1);
    // A damaged memory only means that everything is read.
    assert!(f.scan(port, &["--replace"]).0);
    f.file("lastsafeday/read.json", "{");
    assert!(!f.scan(port, &[]).0);
    assert!(f.scan(port, &["--replace"]).0);
}

#[test]
fn id_numbers_are_not_remembered() {
    let f = Folder::new("remember-id");
    let text = "PASSPORT. Passport No. 533380006. Date of expiry 2 May 2031";
    f.file("p.txt", text).file("p.jpg", "photo");
    let facts = json!([{"fact": "expiry_date", "quote": "Passport No. 533380006. Date of expiry 2 May 2031", "value": "2031-05-02"}]);
    let form = form(
        "id",
        json!("Office 533380006"),
        &[("passport 533380006", facts)],
    );
    let (port, _) = ollama(vec![
        ("Copy all the text", says("stop", text)),
        ("PASSPORT", says("stop", &form.to_string())),
    ]);
    let (ok, out) = f.scan(port, &[]);
    assert!(ok, "{out}");
    let memory = f.read("lastsafeday/read.json");
    assert!(
        memory.contains("p.jpg") && !memory.contains("533380006"),
        "{memory}"
    );
    let (ok, out) = f.scan(9, &[]);
    assert!(ok && out.contains("Nothing new"), "{out}");
    same_as_everything(&f, port);
}

impl Folder {
    /// Reads with Claude. `answer` is what the user types.
    fn claude(&self, port: u16, key: Option<&str>, answer: &str, more: &[&str]) -> (bool, String) {
        self.online("claude", port, key, answer, more)
    }

    fn online(
        &self,
        with: &str,
        port: u16,
        key: Option<&str>,
        answer: &str,
        more: &[&str],
    ) -> (bool, String) {
        self.online_after(with, port, key, answer, more, None)
    }

    /// `change` happens after the documents are listed, and before the user answers.
    fn online_after(
        &self,
        with: &str,
        port: u16,
        key: Option<&str>,
        answer: &str,
        more: &[&str],
        change: Option<&dyn Fn()>,
    ) -> (bool, String) {
        use std::io::{BufRead, BufReader, Read, Write};
        let mut program = Command::new(env!("CARGO_BIN_EXE_lastsafeday"));
        program
            .current_dir(&self.0)
            .args(["scan", "--today", "2026-12-10", "--with", with])
            .args(more)
            .env("LASTSAFEDAY_TEST_PORT", port.to_string())
            .env(
                "ANTHROPIC_API_KEY",
                concat!("sk-", "ant-the-key-of-another-program"),
            )
            .env("ANTHROPIC_BASE_URL", "http://127.0.0.1:9")
            .env("OPENAI_API_KEY", OPENAI_KEY)
            .env("OPENAI_BASE_URL", "http://127.0.0.1:9")
            .env_remove("LASTSAFEDAY_ANTHROPIC_KEY")
            .env("GEMINI_API_KEY", GEMINI_KEY)
            .env_remove("LASTSAFEDAY_OPENAI_KEY")
            .env_remove("LASTSAFEDAY_GEMINI_KEY")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        if let Some(key) = key {
            let variable = match with {
                "claude" => "LASTSAFEDAY_ANTHROPIC_KEY",
                "openai" => "LASTSAFEDAY_OPENAI_KEY",
                _ => "LASTSAFEDAY_GEMINI_KEY",
            };
            program.env(variable, key);
        }
        let mut program = program.spawn().unwrap();
        let mut shown = BufReader::new(program.stdout.take().unwrap());
        let mut text = String::new();
        if let Some(change) = change {
            while !text.contains("Type yes") {
                assert!(shown.read_line(&mut text).unwrap() > 0, "{text}");
            }
            change();
        }
        // It may have ended without asking.
        let _ = writeln!(program.stdin.take().unwrap(), "{answer}");
        shown.read_to_string(&mut text).unwrap();
        let out = program.wait_with_output().unwrap();
        text.push_str(&String::from_utf8_lossy(&out.stderr));
        assert!(
            [KEY, OPENAI_KEY, "ant-wrong", "ant-the-key"]
                .iter()
                .all(|key| !text.contains(key)),
            "{text}"
        );
        (out.status.success(), text)
    }
}

#[test]
fn claude_reads_documents_after_the_user_agrees() {
    let f = Folder::new("claude");
    f.file("gym.txt", GYM);
    let (port, requests) = online(vec![("GYM", 200, gym_form().to_string())]);
    for answer in ["", "no", "y"] {
        let (ok, text) = f.claude(port, Some(KEY), answer, &[]);
        assert!(!ok && text.contains("Nothing was sent"), "{answer}: {text}");
        assert!(
            text.contains("sent to Anthropic") && text.contains("gym.txt"),
            "{text}"
        );
    }
    assert!(requests.lock().unwrap().is_empty());
    assert!(!f.0.join("facts.json").exists());

    let (ok, text) = f.claude(port, Some(KEY), "yes", &[]);
    assert!(ok && text.contains("cancel by 30 Dec 2026"), "{text}");
    let sent = requests.lock().unwrap().remove(0);
    assert_eq!(sent["model"], "claude-sonnet-5-6");
    assert_eq!(sent["output_config"]["effort"], "medium");
    // These are errors for current models.
    for no in ["temperature", "top_p", "top_k", "tool_choice", "tools"] {
        assert!(sent.get(no).is_none(), "{no}: {sent}");
    }
    let schema = sent["output_config"]["format"]["schema"].to_string();
    for no in [
        "\"minimum",
        "\"maximum",
        "\"maxItems",
        "\"format\"",
        "oneOf",
        "$ref",
    ] {
        assert!(!schema.contains(no), "{no}: {schema}");
    }
    assert!(schema.contains("\"title\"") && schema.contains("\"minItems\":1"));
    assert!(sent["messages"].to_string().contains("60 days' notice"));

    // Nothing new asks nothing.
    let (ok, text) = f.claude(9, None, "", &[]);
    assert!(ok && text.contains("Nothing new to read"), "{text}");
    let (ok, _) = f.claude(
        port,
        Some(KEY),
        "",
        &["--replace", "--yes", "--model", "claude-opus-5-6"],
    );
    assert!(ok);
    assert_eq!(requests.lock().unwrap()[0]["model"], "claude-opus-5-6");
}

#[test]
fn a_document_that_changes_after_the_user_agreed_is_not_sent() {
    let f = Folder::new("claude-changed");
    f.file("a.txt", GYM).file("b.txt", "SECOND, as listed");
    std::fs::write(f.0.join("c.png"), b"\x89PNG\r\n\x1a\nx").unwrap();
    let (port, requests) = online(vec![("GYM", 200, gym_form().to_string())]);
    let change = || {
        f.file("b.txt", "SECOND, my medical report");
        std::fs::write(f.0.join("c.png"), b"\x89PNG\r\n\x1a\ny").unwrap();
    };
    let (ok, text) = f.online_after("claude", port, Some(KEY), "yes", &[], Some(&change));
    assert!(ok && text.contains("cancel by 30 Dec 2026"), "{text}");
    assert_eq!(
        text.matches("it changed after the reading started").count(),
        2,
        "{text}"
    );
    let sent = requests.lock().unwrap().len();
    assert_eq!(sent, 1, "only the first one");
    // They are listed again the next time.
    let (_, text) = f.claude(port, Some(KEY), "no", &[]);
    assert!(
        text.contains("b.txt") && text.contains("c.png") && !text.contains("  a.txt"),
        "{text}"
    );
}

#[test]
fn a_key_of_another_company_is_never_sent() {
    let f = Folder::new("other-key");
    f.file("a.txt", GYM);
    for (with, key, variable) in [
        ("openai", KEY, "LASTSAFEDAY_OPENAI_KEY"),
        ("gemini", OPENAI_KEY, "LASTSAFEDAY_GEMINI_KEY"),
        ("claude", OPENAI_KEY, "LASTSAFEDAY_ANTHROPIC_KEY"),
    ] {
        // Nobody listens there, so a request would give another message.
        let (ok, text) = f.online(with, 9, Some(key), "yes", &[]);
        assert!(!ok && text.contains(variable), "{with}: {text}");
        assert!(text.contains("API key from"), "{with}: {text}");
        assert!(
            !text.contains("Type yes") && !text.contains(key),
            "{with}: {text}"
        );
    }
}

#[test]
fn a_problem_with_the_key_or_the_service_changes_nothing() {
    let f = Folder::new("claude-stop");
    f.file("a.txt", GYM);
    let (port, _) = online(vec![("GYM", 200, gym_form().to_string())]);
    assert!(f.claude(port, Some(KEY), "yes", &[]).0);
    let before = f.read("facts.json");
    f.file("b.txt", "SECOND. The guarantee ends on 31 May 2027.");
    // The key of Claude Code is never used.
    let (ok, text) = f.claude(port, None, "yes", &[]);
    assert!(!ok && text.contains("no API key"), "{text}");
    let (ok, text) = f.claude(
        port,
        Some(concat!("sk-", "ant-wrong-but-long-enough")),
        "yes",
        &[],
    );
    assert!(!ok && text.contains("doesn't accept the API key"), "{text}");
    for (status, kind, why) in [
        (400, "credit balance is too low", "no credit"),
        (402, "billing_error", "payment"),
        (404, "not_found_error", "can't use this model"),
        (429, "rate_limit_error", "limit"),
        (529, "overloaded_error", "isn't available"),
    ] {
        let (port, requests) = online(vec![("SECOND", status, kind.into())]);
        let (ok, text) = f.claude(port, Some(KEY), "yes", &[]);
        assert!(!ok && text.contains(why), "{status}: {text}");
        // Only a busy service is asked again.
        let tries = if status == 429 || status == 529 { 4 } else { 1 };
        assert_eq!(requests.lock().unwrap().len(), tries, "{status}");
        assert_eq!(f.read("facts.json"), before);
    }
    // A problem with one document is a question about that one.
    for (status, reply) in [(400, "invalid_request_error"), (200, "refusal"), (200, "{")] {
        let f = Folder::new("claude-one");
        f.file("a.txt", GYM).file("b.txt", "SECOND");
        let (port, _) = online(vec![
            ("SECOND", status, reply.into()),
            ("GYM", 200, gym_form().to_string()),
        ]);
        let (ok, text) = f.claude(port, Some(KEY), "yes", &[]);
        assert!(
            ok && text.contains("cancel by 30 Dec 2026"),
            "{reply}: {text}"
        );
        assert!(
            text.contains("This document wasn't read"),
            "{reply}: {text}"
        );
    }
}

#[test]
fn claude_reads_photos_and_they_are_never_ready() {
    let f = Folder::new("claude-photo");
    std::fs::write(f.0.join("gym.png"), b"\x89PNG\r\n\x1a\nx").unwrap();
    let (port, requests) = online(vec![
        ("Copy all the text", 200, GYM.into()),
        ("GYM", 200, gym_form().to_string()),
    ]);
    let (ok, text) = f.claude(port, Some(KEY), "yes", &[]);
    assert!(
        ok && text.contains("CHECK") && !text.contains("READY"),
        "{text}"
    );
    let sent = requests.lock().unwrap()[0]["messages"].to_string();
    assert!(sent.contains("image/png"), "{sent}");
}

#[test]
fn openai_reads_documents_after_the_user_agrees() {
    let f = Folder::new("openai");
    f.file("gym.txt", GYM);
    let (port, requests) = online(vec![("GYM", 200, gym_form().to_string())]);
    let (ok, text) = f.online("openai", port, Some(OPENAI_KEY), "no", &[]);
    assert!(!ok && text.contains("sent to OpenAI"), "{text}");
    assert!(requests.lock().unwrap().is_empty());
    // The keys of other programs are never used.
    let (ok, text) = f.online("openai", port, None, "yes", &[]);
    assert!(!ok && text.contains("no API key for OpenAI"), "{text}");

    let (ok, text) = f.online("openai", port, Some(OPENAI_KEY), "yes", &[]);
    assert!(ok && text.contains("cancel by 30 Dec 2026"), "{text}");
    let sent = requests.lock().unwrap().remove(0);
    assert_eq!(sent["model"], "gpt-6.2-sol");
    assert_eq!(sent["store"], false, "it would keep the document");
    assert_eq!(sent["reasoning"]["effort"], "medium");
    assert!(sent.get("temperature").is_none() && sent.get("tools").is_none());
    let format = &sent["text"]["format"];
    assert_eq!(format["strict"], true);
    let schema = format["schema"].to_string();
    for no in ["\"format\"", "oneOf", "$ref", "$schema"] {
        assert!(!schema.contains(no), "{no}: {schema}");
    }
    assert!(sent["input"].to_string().contains("60 days' notice"));
}

#[test]
fn a_problem_with_openai_changes_nothing() {
    let f = Folder::new("openai-stop");
    f.file("b.txt", "SECOND");
    let (ok, text) = f.online(
        "openai",
        online(vec![]).0,
        Some(concat!("sk-", "proj-wrong-but-long-enough")),
        "yes",
        &[],
    );
    assert!(!ok && text.contains("OpenAI doesn't accept"), "{text}");
    for (status, code, why, tries) in [
        // An empty account doesn't get better by asking again.
        (429, "insufficient_quota", "no credit", 1),
        (429, "credit_balance_exhausted", "no credit", 1),
        (429, "project_spend_limit_exceeded", "spending limit", 1),
        (429, "rate_limit_exceeded", "limit for this key", 4),
        (503, "server_is_overloaded", "isn't available", 4),
        (404, "model_not_found", "can't use this model", 1),
    ] {
        let (port, requests) = online(vec![("SECOND", status, code.into())]);
        let (ok, text) = f.online("openai", port, Some(OPENAI_KEY), "yes", &[]);
        assert!(!ok && text.contains(why), "{code}: {text}");
        assert_eq!(requests.lock().unwrap().len(), tries, "{code}");
        assert!(!f.0.join("facts.json").exists());
    }
}

/// A refusal comes as the text of the reply. It mustn't count as the text in the photo.
#[test]
fn what_openai_refuses_is_a_question() {
    let f = Folder::new("openai-refusal");
    f.file("a.txt", GYM).file("b.txt", "SECOND");
    std::fs::write(f.0.join("c.png"), b"\x89PNG\r\n\x1a\nx").unwrap();
    let (port, requests) = online(vec![
        ("Copy all the text", 200, "refusal".into()),
        ("SECOND", 200, "refusal".into()),
        ("GYM", 200, gym_form().to_string()),
    ]);
    let (ok, text) = f.online("openai", port, Some(OPENAI_KEY), "yes", &[]);
    assert!(ok && text.contains("cancel by 30 Dec 2026"), "{text}");
    assert_eq!(
        text.matches("This document wasn't read").count(),
        2,
        "{text}"
    );
    let sent = requests.lock().unwrap();
    assert_eq!(sent.len(), 3);
    assert!(sent[2].to_string().contains("data:image/png;base64,"));
}

#[test]
fn gemini_reads_documents_after_the_user_agrees() {
    let f = Folder::new("gemini");
    f.file("gym.txt", GYM);
    let (port, requests) = online(vec![("GYM", 200, gym_form().to_string())]);
    let (ok, text) = f.online("gemini", port, Some(GEMINI_KEY), "no", &[]);
    assert!(!ok && text.contains("sent to Google"), "{text}");
    assert!(
        text.contains("free quota") && text.contains("people there may read them"),
        "{text}"
    );
    assert!(requests.lock().unwrap().is_empty());
    // The keys of other programs are never used.
    let (ok, text) = f.online("gemini", port, None, "yes", &[]);
    assert!(!ok && text.contains("no API key for Gemini"), "{text}");

    let (ok, text) = f.online("gemini", port, Some(GEMINI_KEY), "yes", &[]);
    assert!(ok && text.contains("cancel by 30 Dec 2026"), "{text}");
    let sent = requests.lock().unwrap().remove(0);
    let config = &sent["generationConfig"];
    assert_eq!(config["thinkingConfig"]["thinkingLevel"], "medium");
    assert_eq!(config["responseMimeType"], "application/json");
    assert!(config.get("temperature").is_none());
    let schema = config["responseJsonSchema"].to_string();
    for no in ["\"format\"", "\"const\"", "\"pattern\"", "maxItems", "$ref"] {
        assert!(!schema.contains(no), "{no}: {schema}");
    }
    assert!(schema.contains("[\"end_date\"]"), "{schema}");
    assert!(sent["contents"].to_string().contains("60 days' notice"));
}

#[test]
fn a_problem_with_gemini_changes_nothing() {
    let f = Folder::new("gemini-stop");
    f.file("b.txt", "SECOND");
    let (ok, text) = f.online(
        "gemini",
        online(vec![]).0,
        Some("wrong-but-long-enough"),
        "yes",
        &[],
    );
    assert!(!ok && text.contains("Google doesn't accept"), "{text}");
    for (status, kind, why, tries) in [
        (400, "User location is not supported", "where you are", 1),
        (402, "PAYMENT_REQUIRED", "payment", 1),
        (429, "RESOURCE_EXHAUSTED", "limit for this key", 4),
        (503, "UNAVAILABLE", "isn't available", 4),
    ] {
        let (port, requests) = online(vec![("SECOND", status, kind.into())]);
        let (ok, text) = f.online("gemini", port, Some(GEMINI_KEY), "yes", &[]);
        assert!(!ok && text.contains(why), "{kind}: {text}");
        assert_eq!(requests.lock().unwrap().len(), tries, "{kind}");
        assert!(!f.0.join("facts.json").exists());
    }
}

#[test]
fn what_gemini_refuses_is_a_question() {
    let f = Folder::new("gemini-refusal");
    f.file("a.txt", GYM).file("b.txt", "SECOND");
    std::fs::write(f.0.join("c.png"), b"\x89PNG\r\n\x1a\nx").unwrap();
    let (port, requests) = online(vec![
        ("Copy all the text", 200, "refusal".into()),
        ("SECOND", 200, "refusal".into()),
        ("GYM", 200, gym_form().to_string()),
    ]);
    let (ok, text) = f.online("gemini", port, Some(GEMINI_KEY), "yes", &[]);
    assert!(ok && text.contains("cancel by 30 Dec 2026"), "{text}");
    let unread = text.matches("This document wasn't read").count();
    assert_eq!(unread, 2, "{text}");
    let sent = requests.lock().unwrap();
    assert!(sent[2].to_string().contains("image/png"));
}

#[test]
fn files_that_cannot_be_read_are_never_skipped_without_a_word() {
    let f = Folder::new("other-types");
    f.file("gym.txt", GYM)
        .file("lease.doc", "x")
        .file("old/Loan.ODT", "x")
        // Not documents, or not the user's.
        .file("song.mp3", "x")
        .file("~$gym.docx", "x")
        .file("~$lease.doc", "x");
    let (port, _) = ollama(vec![("GYM", says("stop", &gym_form().to_string()))]);
    let (ok, text) = f.scan(port, &[]);
    assert!(ok && text.contains("cancel by 30 Dec 2026"), "{text}");
    for (name, ending) in [("lease.doc", ".doc"), ("old/Loan.ODT", ".odt")] {
        assert!(text.contains(name), "{text}");
        assert!(
            text.contains(&format!("can't read {ending} files")),
            "{text}"
        );
        assert!(f.read("lastsafeday/report.html").contains(name));
    }
    assert!(
        text.contains("PDF") && !text.contains("~$") && !text.contains("mp3"),
        "{text}"
    );
    assert!(!text.contains("Reading 2"), "{text}");
    let before = f.read("facts.json");

    // It says so again when nothing is new, without a model.
    let (ok, text) = f.scan(9, &[]);
    assert!(
        ok && text.contains("Nothing new") && text.contains("lease.doc"),
        "{text}"
    );
    assert_eq!(f.read("facts.json"), before);
    // The user did what it said. The old file can stay.
    f.file("old/loan.txt", GYM);
    let (ok, text) = f.scan(port, &[]);
    assert!(
        ok && !text.contains("Loan.ODT") && text.contains("lease.doc"),
        "{text}"
    );
    std::fs::remove_file(f.0.join("lease.doc")).unwrap();
    let (_, text) = f.scan(9, &[]);
    assert!(!text.contains("lease.doc"), "{text}");

    // It may be an ID document, so a number in its name stays out of the report.
    let f = Folder::new("unread-id");
    f.file("my_passport_533380006.doc", "x")
        .file("id-533380007.heic", "x");
    let (ok, text) = f.scan(port, &[]);
    assert!(ok && text.contains("my passport"), "{text}");
    let report = f.read("lastsafeday/report.html");
    assert!(!report.contains("53338000"), "{report}");

    // Nothing else in the folder.
    let f = Folder::new("only-other-types");
    f.file("lease.rtf", "x");
    let (ok, text) = f.scan(9, &[]);
    assert!(
        ok && text.contains("ANSWER") && text.contains("lease.rtf"),
        "{text}"
    );
    let f = Folder::new("only-lock-files");
    f.file("~$gym.docx", "x");
    let (ok, text) = f.scan(9, &[]);
    assert!(!ok && text.contains("there are no documents"), "{text}");
}
