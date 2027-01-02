//! Runs `open` and asks for its pages as a browser would, and as an attacker would.

mod common;

use common::{KEY, OPENAI_KEY, ollama, online, says};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

struct Open {
    folder: PathBuf,
    program: Child,
    host: String,
    /// The start of every address, such as "/0123.../".
    root: String,
}

impl Open {
    fn new(files: &[(&str, &str)], facts: Option<Value>) -> Self {
        // Nothing answers on port 9.
        Self::with_model(files, facts, 9)
    }

    fn with_model(files: &[(&str, &str)], facts: Option<Value>, port: u16) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let folder = std::env::temp_dir().join(format!(
            "lastsafeday-open-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&folder).unwrap();
        for (name, text) in files {
            std::fs::write(folder.join(name), text).unwrap();
        }
        if let Some(documents) = facts {
            let text = json!({ "documents": documents }).to_string();
            std::fs::write(folder.join("facts.json"), text).unwrap();
        }
        let shown = folder.clone().into_os_string();
        Self::start(folder, &[shown], port)
    }

    /// `folder` is also where it keeps the folders that were chosen before. Without a port,
    /// `more` has to say where Ollama is.
    fn start(folder: PathBuf, more: &[std::ffi::OsString], port: u16) -> Self {
        let mut program = Command::new(env!("CARGO_BIN_EXE_lastsafeday"))
            .args(["open", "--no-browser", "--today", "2026-12-10"])
            .args((port != 0).then(|| format!("--port={port}")))
            .args(more)
            // Never the real password store or service. The same port is used for both.
            .env("LASTSAFEDAY_TEST_PORT", port.to_string())
            .env_remove("LASTSAFEDAY_ANTHROPIC_KEY")
            .env_remove("LASTSAFEDAY_OPENAI_KEY")
            .env_remove("LASTSAFEDAY_GEMINI_KEY")
            .env("LOCALAPPDATA", folder.join(".own"))
            .env("XDG_DATA_HOME", folder.join(".own"))
            .env("HOME", &folder)
            .env("USERPROFILE", &folder)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        BufReader::new(program.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        let address = line.trim().split_once("http://").unwrap().1;
        let (host, path) = address.split_once('/').unwrap();
        Self {
            folder,
            program,
            host: host.into(),
            root: format!("/{path}"),
        }
    }

    fn ask(&self, method: &str, path: &str, host: &str) -> (u16, String) {
        let mut stream = TcpStream::connect(&self.host).unwrap();
        write!(
            stream,
            "{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        let mut reply = Vec::new();
        stream.read_to_end(&mut reply).unwrap();
        let reply = String::from_utf8_lossy(&reply).into_owned();
        (reply[9..12].parse().unwrap(), reply)
    }

    /// Sends a form, as a page from `origin` would.
    fn post(&self, path: &str, body: &str, origin: &str) -> (u16, String) {
        let mut stream = TcpStream::connect(&self.host).unwrap();
        let origin = if origin.is_empty() {
            String::new()
        } else {
            format!("Origin: {origin}\r\n")
        };
        let request = format!(
            "POST {}{path} HTTP/1.1\r\nHost: {}\r\n{origin}Content-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            self.root,
            self.host,
            body.len()
        );
        // In one piece: a refused request is closed early, and a later piece would then
        // cut off the reply.
        stream.write_all(request.as_bytes()).unwrap();
        let mut reply = Vec::new();
        stream.read_to_end(&mut reply).unwrap();
        let reply = String::from_utf8_lossy(&reply).into_owned();
        (reply[9..12].parse().unwrap(), reply)
    }

    /// Answers a question and follows to the new result. Returns its path and page.
    fn answer(&self, result: &str, body: &str) -> (String, String) {
        let own = format!("http://{}", self.host);
        self.follow(self.post(result, body, &own))
    }

    fn follow(&self, (code, reply): (u16, String)) -> (String, String) {
        assert_eq!(code, 303, "{reply}");
        let to = reply.split("\r\nlocation: ").nth(1).unwrap();
        let to = to.split("\r\n").next().unwrap().replace("../", "result/");
        let (code, page) = self.get(&to);
        assert_eq!(code, 200, "{to}: {page}");
        (to, page)
    }

    /// Asks for a page as a browser that has this cookie.
    fn get_with(&self, path: &str, cookie: &str) -> String {
        let host = format!("{}\r\nCookie: {cookie}", self.host);
        self.ask("GET", &format!("{}{path}", self.root), &host).1
    }

    fn get(&self, path: &str) -> (u16, String) {
        self.ask("GET", &format!("{}{path}", self.root), &self.host)
    }

    /// The addresses of all results, in order.
    fn results(&self) -> Vec<String> {
        let page = self.get("").1;
        let links = page.split("<a class=\"row").skip(1);
        let link = |l: &str| {
            l.split("href=\"")
                .nth(1)?
                .split('"')
                .next()
                .map(String::from)
        };
        links.map(|l| link(l).unwrap()).collect()
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        let _ = self.program.kill();
        let _ = self.program.wait();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

fn document(file: &str, kind: &str, title: &str, fact: (&str, &str, &str)) -> Value {
    let (t, value, quote) = fact;
    json!({"file": file, "kind": kind, "title": title, "language": "en",
        "facts": [{"obligation_id": "a", "type": t, "value": value, "quote": quote}]})
}

fn contract() -> (Vec<(&'static str, &'static str)>, Value) {
    let text = "Rules & more\nThe contract ends\non 31 May 2027. Pay on time.";
    let quote = "The contract ends on 31 May 2027";
    let d = document(
        "a.txt",
        "contract",
        "Gym",
        ("end_date", "2027-05-31", quote),
    );
    (vec![("a.txt", text)], json!([d]))
}

#[test]
fn a_result_is_shown_with_its_sentence_marked() {
    let (files, facts) = contract();
    let open = Open::new(&files, Some(facts));
    let (code, page) = open.get("");
    assert_eq!(code, 200);
    for part in [
        "Gym",
        "31 May 2027",
        "hero confirmed",
        "Later",
        "Next 5 weeks",
    ] {
        assert!(page.contains(part), "{page}");
    }
    assert!(
        page.contains("alt=\"\" width=\"28\" height=\"28\">lastsafeday</a>"),
        "{page}"
    );
    let results = open.results();
    let (code, page) = open.get(&results[0]);
    assert_eq!(code, 200);
    assert!(page.contains("<title>Gym, lastsafeday</title>"), "{page}");
    let marked = "Rules &#38; more\n<span id=\"q0\"></span><mark class=\"main\">The contract ends\non 31 May 2027</mark>. Pay on time.";
    assert!(page.contains(marked), "{page}");
    assert!(page.contains(&format!("{}#q0", results[0])), "{page}");
    for asset in [
        "style.css",
        "script.js",
        "theme.js",
        "popup.js",
        "icon.svg",
        "grotesk.woff2",
    ] {
        assert_eq!(open.get(asset).0, 200, "{asset}");
    }
}

#[test]
fn nobody_else_can_read_the_page() {
    let (files, facts) = contract();
    let open = Open::new(&files, Some(facts));
    let root = open.root.clone();
    let port = open.host.split_once(':').unwrap().1;
    let wrong = format!("/{}/", "0".repeat(root.len() - 2));
    for (method, path, host) in [
        ("GET", "/", open.host.as_str()),
        ("GET", wrong.as_str(), open.host.as_str()),
        ("GET", "/style.css", open.host.as_str()),
        // Another website that points its name at this computer.
        ("GET", root.as_str(), "evil.example"),
        ("GET", root.as_str(), &format!("evil.example:{port}")),
        ("GET", root.as_str(), "127.0.0.1"),
        ("GET", root.as_str(), ""),
        ("POST", root.as_str(), open.host.as_str()),
    ] {
        let (code, reply) = open.ask(method, path, host);
        assert!(
            code == 404 || code == 405,
            "{method} {path} {host}: {reply}"
        );
        assert!(!reply.contains("Gym"), "{reply}");
        assert!(!reply.contains(root.trim_matches('/')), "{reply}");
    }
    let (_, page) = open.get("");
    let head = page.split("\r\n\r\n").next().unwrap().to_lowercase();
    for rule in [
        "content-security-policy: default-src 'none'",
        "frame-ancestors 'none'",
        "referrer-policy: same-origin",
        "cache-control: no-store",
        "cross-origin-resource-policy: same-origin",
    ] {
        assert!(head.contains(rule), "{head}");
    }
    assert!(!head.contains("access-control-allow"), "{head}");
    // Every start has another secret.
    let (files, facts) = contract();
    assert_ne!(Open::new(&files, Some(facts)).root, root);
}

#[test]
fn only_files_of_a_result_in_the_folder_are_shown() {
    let photo = ("end_date", "2027-05-31", "ends on 31 May 2027");
    let outside =
        std::env::temp_dir().join(format!("lastsafeday-outside-{}.jpg", std::process::id()));
    std::fs::write(&outside, "SECRET").unwrap();
    let name = format!("../{}", outside.file_name().unwrap().to_str().unwrap());
    let facts = json!([
        document("in.jpg", "contract", "Inside", photo),
        document(&name, "contract", "Outside", photo),
        document("id.jpg", "id", "Card", photo)
    ]);
    let files = [
        ("in.jpg", "PICTURE"),
        ("id.jpg", "NUMBER"),
        ("other.jpg", "OTHER"),
    ];
    let open = Open::new(&files, Some(facts));
    let mut shown = Vec::new();
    for r in open.results() {
        for n in ["0", "1", "x", "..%2F..%2Fother.jpg"] {
            let (code, reply) = open.get(&format!("{}/{n}", r.replace("result", "photo")));
            assert!(
                !["SECRET", "NUMBER", "OTHER"]
                    .iter()
                    .any(|s| reply.contains(s)),
                "{reply}"
            );
            if code == 200 {
                assert!(
                    reply.contains("image/jpeg") && reply.contains("PICTURE"),
                    "{reply}"
                );
                shown.push(r.clone());
            }
        }
    }
    std::fs::remove_file(outside).unwrap();
    assert_eq!(shown.len(), 1);
    for path in [
        "facts.json",
        "in.jpg",
        "../facts.json",
        "result/x",
        "photo/x/0",
        "result/%2e%2e%2ffacts.json",
    ] {
        assert_eq!(open.get(path).0, 404, "{path}");
    }
}

#[test]
fn id_numbers_and_markup_never_reach_the_page() {
    let id = "Passport No. 533380006 Date of expiry 2 May 2031";
    let evil = "<script>alert(1)</script> The contract ends on 31 May 2027</mark>";
    let facts = json!([
        document(
            "p.txt",
            "id",
            "Passport 533380006",
            ("expiry_date", "2031-05-02", id)
        ),
        document(
            "e.txt",
            "contract",
            "<b onload=x>",
            ("end_date", "2027-05-31", "The contract ends on 31 May 2027")
        )
    ]);
    let open = Open::new(&[("p.txt", id), ("e.txt", evil)], Some(facts));
    let results = open.results();
    assert_eq!(results.len(), 2);
    for r in results {
        let (_, page) = open.get(&r);
        assert!(!page.contains("533380006"), "{page}");
        assert!(
            !page.contains("<script>") && !page.contains("<b onload"),
            "{page}"
        );
        assert!(page.contains("class=\"main\""), "{page}");
    }
}

#[test]
fn changes_are_shown_when_the_page_loads_again() {
    let (files, facts) = contract();
    let open = Open::new(&files, Some(facts));
    assert!(open.get("").1.contains("hero confirmed"));
    std::fs::write(
        open.folder.join("a.txt"),
        "The contract ends on 30 June 2027.",
    )
    .unwrap();
    let page = open.get("").1;
    assert!(
        page.contains("hero check") && !page.contains("hero confirmed"),
        "{page}"
    );
    std::fs::write(open.folder.join("facts.json"), "{").unwrap();
    assert!(open.get("").1.contains("follow the facts format"));
    std::fs::remove_file(open.folder.join("facts.json")).unwrap();
    assert!(open.get("").1.contains("read yet"));
}

#[test]
fn the_time_left_is_the_time_to_act() {
    let quote = "three months' notice to the end of a calendar quarter";
    let any = "You can end the rental at any time by giving four weeks' notice";
    let facts = json!([
        {"file": "s.txt", "kind": "contract", "title": "Storage", "language": "en", "facts": [
            {"obligation_id": "s", "type": "notice_period", "value": "3", "unit": "months", "quote": quote},
            {"obligation_id": "s", "type": "notice_anchor", "value": "end_of_quarter", "quote": quote}]},
        {"file": "p.txt", "kind": "contract", "title": "Parking", "language": "en", "facts": [
            {"obligation_id": "p", "type": "notice_period", "value": "4", "unit": "weeks", "quote": any},
            {"obligation_id": "p", "type": "notice_anchor", "value": "any_time", "quote": any}]}
    ]);
    let storage = format!("You must give {quote}.");
    let parking = format!("{any}.");
    let open = Open::new(&[("s.txt", &storage), ("p.txt", &parking)], Some(facts));
    let results = open.results();
    // The contract would end on 31 March, but notice is due on 31 December.
    let page = open.get(&results[0]).1;
    assert!(
        page.contains("Give notice by") && page.contains("Thu 31 Dec 2026"),
        "{page}"
    );
    assert!(
        page.contains("<b>21</b>") && page.contains("data-days=\"21\""),
        "{page}"
    );
    assert!(page.contains("give notice by 31 Dec 2026"), "{page}");
    // Without a last day, nothing may look like time that is left.
    let page = open.get(&results[1]).1;
    assert!(page.contains("If you give notice today, it ends"), "{page}");
    assert!(
        page.contains("until it ends") && !page.contains("days left"),
        "{page}"
    );
    assert_eq!(page.matches("data-days").count(), 1, "{page}");
    // So it isn't in the calendar file, and the page says so.
    let file = open.get("files/calendar").1;
    assert!(
        file.contains("Storage") && !file.contains("Parking"),
        "{file}"
    );
    let page = open.get("files").1;
    let line = card(&page).lines().find(|l| l.contains("Parking")).unwrap();
    assert!(line.contains("no last day to give notice"), "{line}");
}

const PHONE: &str = "Contract start date: 03/04/2026\nMinimum period: 24 months\n\
You can cancel by giving 30 days' notice before the end of the minimum period.";

fn phone() -> Value {
    let f = |t: &str, value: &str, unit: Option<&str>, quote: &str| json!({"obligation_id": "phone", "type": t, "value": value, "unit": unit, "quote": quote});
    json!([{"file": "phone.txt", "kind": "contract", "title": "Phone", "language": "en", "facts": [
        f("start_date", "2026-04-03", None, "Contract start date: 03/04/2026"),
        f("duration", "24", Some("months"), "Minimum period: 24 months"),
        f("notice_period", "30", Some("days"), "30 days' notice before the end of the minimum period"),
        f("notice_anchor", "end_of_term", None, "before the end of the minimum period")
    ]}])
}

#[test]
fn a_question_is_answered_and_taken_back() {
    let open = Open::new(&[("phone.txt", PHONE)], Some(phone()));
    let question = open.results()[0].clone();
    let page = open.get(&question).1;
    // Each choice says what it leads to.
    assert!(
        page.contains("value=\"2026-04-03\"") && page.contains("Cancel by 3 Mar 2028"),
        "{page}"
    );
    assert!(
        page.contains("value=\"2026-03-04\"") && page.contains("Cancel by 2 Feb 2028"),
        "{page}"
    );
    assert!(
        !open.folder.join("lastsafeday/answers.json").exists(),
        "looking saves nothing"
    );

    let (path, page) = open.answer(
        &format!("{question}/answer"),
        "fact=start_date&value=2026-04-03",
    );
    assert!(
        page.contains("Fri 3 Mar 2028") && page.contains("hero check"),
        "{page}"
    );
    assert!(!page.contains("hero confirmed"), "{page}");
    assert!(page.contains("You answered: start date"), "{page}");
    // The report and the calendar are the same as after an answer in the terminal.
    let read =
        |name: &str| std::fs::read_to_string(open.folder.join("lastsafeday").join(name)).unwrap();
    assert!(read("report.html").contains("3 Mar 2028"));
    assert!(read("deadlines.ics").contains("20280303"));

    let (path, page) = open.answer(&format!("{path}/remove"), "fact=start_date");
    assert_eq!(path, question);
    assert!(page.contains("Which date is the start date?"), "{page}");
    assert!(!page.contains("You answered"), "{page}");
}

#[test]
fn every_kind_of_question_has_its_own_field() {
    let mut facts = phone();
    let all = facts[0]["facts"].as_array_mut().unwrap();
    all[0]["value"] = json!("2026-04-03");
    all[0]["quote"] = json!("Contract start date: 3 April 2026");
    all.truncate(2);
    all.push(json!({"obligation_id": "phone", "type": "auto_renews", "value": "true", "quote": "It renews automatically"}));
    let text =
        "Contract start date: 3 April 2026\nMinimum period: 24 months\nIt renews automatically.";
    let open = Open::new(&[("phone.txt", text)], Some(facts));
    let first = open.results()[0].clone();
    let page = open.get(&first).1;
    assert!(
        page.contains("type=\"number\"") && page.contains("name=\"unit\""),
        "{page}"
    );
    // What can't be used is said, and nothing is saved.
    let own = format!("http://{}", open.host);
    for body in [
        "value=&unit=days",
        "value=many&unit=days",
        "value=0&unit=days",
        "value=3&unit=moons",
        "",
    ] {
        let (code, page) = open.post(&format!("{first}/answer"), body, &own);
        assert_eq!(code, 422, "{body}: {page}");
        assert!(
            page.contains("role=\"alert\"") && page.contains("href=\"../../style.css\""),
            "{page}"
        );
    }
    assert!(!open.folder.join("lastsafeday/answers.json").exists());
    let (_, page) = open.post(&format!("{first}/answer"), "value=many&unit=weeks", &own);
    assert!(page.contains("value=\"weeks\" selected"), "{page}");
    let (path, page) = open.answer(&format!("{first}/answer"), "value=6&unit=weeks");
    for choice in [
        "end_of_term",
        "end_of_month",
        "end_of_quarter",
        "end_of_year",
        "any_time",
    ] {
        assert!(page.contains(&format!("value=\"{choice}\"")), "{page}");
    }
    let (_, page) = open.answer(&format!("{path}/answer"), "value=end_of_term");
    assert!(
        page.contains("hero check") && page.matches("You answered: ").count() >= 2,
        "{page}"
    );
}

#[test]
fn a_question_in_the_words_of_the_ai_takes_any_fact() {
    let facts = json!([{"file": "a.txt", "kind": "other", "title": "Letter", "language": "en",
        "unclear": [{"obligation_id": "a", "question": "Does <b>it</b> end?"}]}]);
    let open = Open::new(&[("a.txt", "Hello")], Some(facts));
    let first = open.results()[0].clone();
    let page = open.get(&first).1;
    assert!(
        page.contains("<select name=\"fact\"") && !page.contains("<b>it</b>"),
        "{page}"
    );
    let own = format!("http://{}", open.host);
    let (code, _) = open.post(&format!("{first}/answer"), "fact=nonsense&value=1", &own);
    assert_eq!(code, 422);
    let (_, page) = open.answer(&format!("{first}/answer"), "fact=end_date&value=2027-05-31");
    assert!(
        page.contains("31 May 2027") && page.contains("hero check"),
        "{page}"
    );
}

#[test]
fn another_website_cannot_answer() {
    let open = Open::new(&[("phone.txt", PHONE)], Some(phone()));
    let path = format!("{}/answer", open.results()[0]);
    let body = "fact=start_date&value=2026-04-03";
    let port = open.host.split_once(':').unwrap().1;
    for origin in [
        "",
        "null",
        "https://evil.example",
        "http://127.0.0.1",
        &format!("http://localhost:{port}"),
    ] {
        let (code, reply) = open.post(&path, body, origin);
        assert_eq!(code, 404, "{origin}: {reply}");
    }
    let own = format!("http://{}", open.host);
    assert_eq!(open.post("result/0000/answer", body, &own).0, 404);
    // Opening an address must never change anything.
    assert_eq!(
        open.follow(open.get(&format!("{path}?{body}"))).0,
        open.results()[0]
    );
    assert!(!open.folder.join("lastsafeday/answers.json").exists());
}

fn guarantee(file: &str) -> String {
    let quote = "The guarantee ends on 31 May 2027";
    let form = json!({
        "all_sentences_with_dates_or_periods": [], "changes_an_earlier_contract": false,
        "kind": "warranty", "title": format!("Read {file}"), "other_party": "", "language": "en",
        "contracts": [{"about": "washer", "facts": [{"fact": "end_date", "quote": quote, "value": "2027-05-31"}]}]
    });
    form.to_string()
}

/// Waits until reading has ended, and returns the last state.
fn wait(open: &Open) {
    for _ in 0..200 {
        let state = open.get("read/state").1;
        if state.contains("\"running\":false") {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    panic!("it never ended");
}

const GUARANTEE: &str = "ONE. The guarantee ends on 31 May 2027.";

#[test]
fn documents_are_read_from_the_page() {
    let (port, requests) = ollama(vec![("ONE", says("stop", &guarantee("one")))]);
    let open = Open::with_model(&[("one.txt", GUARANTEE)], None, port);
    let own = format!("http://{}", open.host);
    assert!(open.get("").1.contains("Read documents"));
    let page = open.get("read").1;
    assert!(
        page.contains("one.txt") && page.contains("Read 1 document<"),
        "{page}"
    );
    assert!(
        requests.lock().unwrap().is_empty(),
        "nothing starts by itself"
    );
    assert_eq!(open.post("read/start", "", &own).0, 303);
    wait(&open);
    assert!(open.get("read").1.contains("See your deadlines"));
    let page = open.get("").1;
    assert!(
        page.contains("Read one")
            && page.contains("31 May 2027")
            && page.contains("hero confirmed"),
        "{page}"
    );
    let report = std::fs::read_to_string(open.folder.join("lastsafeday/report.html")).unwrap();
    assert!(report.contains("Read one"));

    // A new document is noticed. Reading again keeps the old facts and the answers.
    let two = format!("{GUARANTEE} Keep this card.");
    std::fs::write(open.folder.join("two.txt"), two).unwrap();
    assert!(open.get("").1.contains("1 new document"));
    let answers = open.folder.join("lastsafeday/answers.json");
    std::fs::write(&answers, "[]").unwrap();
    let page = open.get("read").1;
    assert!(
        page.contains("Read 1 document<") && page.contains("Read everything again"),
        "{page}"
    );
    assert_eq!(open.post("read/start", "", &own).0, 303);
    wait(&open);
    assert_eq!(open.results().len(), 2);
    assert_eq!(
        requests.lock().unwrap().len(),
        2,
        "only the new one is read"
    );
    let before =
        std::fs::read_to_string(open.folder.join("lastsafeday/facts-before.json")).unwrap();
    assert!(
        before.contains("one.txt") && !before.contains("two.txt"),
        "{before}"
    );
    assert!(answers.exists());

    // Nothing new: starting does nothing, and the copy of the old facts stays.
    assert!(open.get("read").1.contains("nothing new to read"));
    open.post("read/start", "", &own);
    wait(&open);
    assert_eq!(requests.lock().unwrap().len(), 2);
    let kept = std::fs::read_to_string(open.folder.join("lastsafeday/facts-before.json")).unwrap();
    assert_eq!(kept, before);
    // A file that is gone leaves the results without reading.
    std::fs::remove_file(open.folder.join("two.txt")).unwrap();
    assert!(open.get("").1.contains("Update the results"));
    open.post("read/start", "", &own);
    wait(&open);
    assert_eq!(
        (open.results().len(), requests.lock().unwrap().len()),
        (1, 2)
    );
    // Everything again, if the user asks for it.
    open.post("read/start", "all=1", &own);
    wait(&open);
    assert_eq!(requests.lock().unwrap().len(), 3);
}

#[test]
fn stopping_changes_nothing() {
    let (port, requests) = ollama(vec![("SLOW", says("stop", &guarantee("slow")))]);
    let slow = "SLOW. The guarantee ends on 31 May 2027.";
    let (mut files, facts) = contract();
    files.extend([("b.txt", slow), ("c.txt", slow), ("a.txt", slow)]);
    let open = Open::with_model(&files, Some(facts), port);
    let old = std::fs::read(open.folder.join("facts.json")).unwrap();
    let own = format!("http://{}", open.host);
    open.post("read/start", "", &own);
    // A second start doesn't begin again.
    open.post("read/start", "", &own);
    let page = open.get("read").1;
    assert!(
        page.contains("Reading your documents") && page.contains("of 3 read"),
        "{page}"
    );
    assert!(open.get("").1.contains("Reading 1 of 3"));
    open.post("read/stop", "", &own);
    assert!(open.get("read").1.contains("Stopping after this document"));
    wait(&open);
    assert!(open.get("read").1.contains("Nothing was changed"));
    assert_eq!(requests.lock().unwrap().len(), 1);
    assert_eq!(std::fs::read(open.folder.join("facts.json")).unwrap(), old);
}

#[test]
fn problems_with_reading_are_explained() {
    let (files, facts) = contract();
    let open = Open::new(&files, Some(facts));
    let own = format!("http://{}", open.host);
    // Another website can't start it.
    assert_eq!(open.post("read/start", "", "https://evil.example").0, 404);
    assert!(open.get("read/state").1.contains("\"running\":false"));
    open.post("read/start", "", &own);
    wait(&open);
    let page = open.get("read").1;
    assert!(
        page.contains("role=\"alert\"") && page.contains("https://ollama.com"),
        "{page}"
    );
    assert!(open.get("").1.contains("Gym"), "the old results stay");

    let empty = Open::new(&[], None);
    assert!(empty.get("read").1.contains("PDF, Word or text files"));
}

/// The calendar cell of a day, up to the next one.
fn cell<'a>(page: &'a str, day: &str) -> &'a str {
    let table = &page[page.find("<tbody").unwrap()..];
    let at = table
        .find(day)
        .unwrap_or_else(|| panic!("no {day}: {page}"));
    let start = table[..at].rfind("<td").unwrap();
    &table[start..start + table[start..].find("</td>").unwrap()]
}

#[test]
fn the_calendar_starts_with_this_week_and_goes_to_any_month() {
    let end = |file: &str, title: &str, value: &str, quote: &str| {
        document(file, "contract", title, ("end_date", value, quote))
    };
    let facts = json!([
        end(
            "a.txt",
            "Gym",
            "2026-12-15",
            "The contract ends on 15 December 2026"
        ),
        end(
            "b.txt",
            "Far",
            "2031-05-02",
            "The contract ends on 2 May 2031"
        ),
        end(
            "c.txt",
            "Unsure",
            "2026-12-18",
            "ends on 18 December 2026, maybe"
        )
    ]);
    let files = [
        ("a.txt", "The contract ends on 15 December 2026."),
        ("b.txt", "The contract ends on 2 May 2031."),
        ("c.txt", "Something else."),
    ];
    let open = Open::new(&files, Some(facts));
    // Today is Thursday 10 December 2026.
    let page = open.get("").1;
    assert_eq!(page.matches("<td").count(), 35, "{page}");
    assert!(
        page.contains("Mon 7 Dec 2026") && !page.contains("Sun 6 Dec 2026"),
        "{page}"
    );
    assert!(cell(&page, "Thu 10 Dec 2026").contains("today"));
    // The time left goes from today to the next deadline.
    for (day, left) in [
        ("Wed 9 Dec", false),
        ("Thu 10 Dec", true),
        ("Tue 15 Dec", true),
        ("Wed 16 Dec", false),
    ] {
        let cell = cell(&page, &format!("{day} 2026"));
        assert_eq!(cell.contains("left "), left, "{day}: {cell}");
    }
    assert!(cell(&page, "Tue 15 Dec 2026").contains("event confirmed"));
    assert!(cell(&page, "Fri 18 Dec 2026").contains("event check"));
    // Far deadlines have a month to go to.
    assert!(page.contains("./?month=2031-05"), "{page}");
    let page = open.get("?month=2031-05").1;
    assert!(
        page.contains("May 2031") && cell(&page, "Fri 2 May 2031").contains("Far"),
        "{page}"
    );
    assert!(
        page.contains("./?month=2031-04") && page.contains("./?month=2031-06"),
        "{page}"
    );
    // A month that makes no sense shows the start.
    for bad in ["9999-99", "x", "", "%3Cscript%3E"] {
        let (code, page) = open.get(&format!("?month={bad}"));
        assert!(
            code == 200 && page.contains("Next 5 weeks") && !page.contains("<script>"),
            "{bad}: {page}"
        );
    }
}

#[test]
fn the_page_is_arranged_by_how_much_is_urgent() {
    let end = |i: usize, value: &str| {
        let quote = format!("ends on {value}");
        document(
            "a.txt",
            "contract",
            &format!("C{i}"),
            ("end_date", value, &quote),
        )
    };
    for (soon, later, layout) in [
        (0, 1, "alone"),
        (6, 5, "even"),
        (20, 4, "crowded"),
        (12, 30, "even"),
    ] {
        let mut all: Vec<Value> = (0..soon).map(|i| end(i, "2026-12-20")).collect();
        all.extend((0..later).map(|i| end(100 + i, "2028-01-01")));
        for (i, d) in all.iter_mut().enumerate() {
            d["facts"][0]["obligation_id"] = json!(format!("a{i}"));
        }
        let open = Open::new(&[("a.txt", "x")], Some(json!(all)));
        let page = open.get("").1;
        assert!(
            page.contains(&format!("<main id=\"main\" class=\"{layout}\"")),
            "{soon}: {page}"
        );
        assert_eq!(page.contains("What to do soon"), soon > 0);
        assert!(page.contains("What comes later"));
        assert_eq!(open.results().len(), soon + later);
    }
}

#[test]
fn light_or_dark_is_the_choice_of_the_user() {
    let (files, facts) = contract();
    let open = Open::new(&files, Some(facts));
    let own = format!("http://{}", open.host);
    // Without a choice, the system decides.
    let page = open.get("").1;
    assert!(!page.contains("data-theme"), "{page}");
    assert!(
        page.contains("Use dark mode") && page.contains("Use light mode"),
        "{page}"
    );
    let (code, reply) = open.post("theme", "theme=dark", &own);
    assert_eq!(code, 303);
    let cookie = "set-cookie: lastsafeday-theme=dark; Path=/; Max-Age=31536000; SameSite=Strict";
    assert!(reply.contains(cookie), "{reply}");
    let result = open.results()[0].clone();
    for path in ["", "read", result.as_str()] {
        let page = open.get_with(path, "lastsafeday-theme=dark");
        assert!(
            page.contains("<html lang=\"en\" data-theme=\"dark\">"),
            "{path}: {page}"
        );
    }
    assert_eq!(open.post("theme", "theme=pink", &own).0, 422);
    assert_eq!(
        open.post("theme", "theme=dark", "https://evil.example").0,
        404
    );
}

/// The made-up documents of the demo.
fn demo() -> Open {
    let open = Open::new(&[], None);
    let examples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    for file in std::fs::read_dir(examples.join("documents")).unwrap() {
        let file = file.unwrap();
        std::fs::copy(file.path(), open.folder.join(file.file_name())).unwrap();
    }
    std::fs::copy(
        examples.join("demo-facts.json"),
        open.folder.join("facts.json"),
    )
    .unwrap();
    open
}

/// The content of the page with the files.
fn card(page: &str) -> &str {
    page.split("<main").nth(1).unwrap()
}

fn is_download(reply: &str, kind: &str) -> bool {
    let head = reply.split("\r\n\r\n").next().unwrap();
    head.contains(&format!("content-type: {kind}; charset=utf-8"))
        && head.contains("content-disposition: attachment")
}

#[test]
fn the_calendar_file_can_be_downloaded() {
    let open = demo();
    let page = open.get("files").1;
    let card = card(&page);
    assert!(
        card.contains("href=\"files/calendar\" download=\"deadlines.ics\""),
        "{card}"
    );
    let (code, file) = open.get("files/calendar");
    assert_eq!(code, 200);
    assert!(is_download(&file, "text/calendar"), "{file}");
    assert!(
        file.contains("DTSTART;VALUE=DATE:20261230") && file.contains("END:VCALENDAR"),
        "{file}"
    );
    // The number on the page is the number of deadlines in the file.
    let events = file.matches("UID:").count();
    let reminders = file.matches("-reminder-").count();
    assert!(
        card.contains(&format!("{} deadlines", events - reminders)),
        "{card}"
    );
    // As on the page, a contract without a fixed end has its last day to give notice.
    let plain = file.replace("\r\n ", "");
    for line in [
        "SUMMARY:Storage unit: give notice by 31 Dec 2026",
        "SUMMARY:Act now: Storage unit\\, give notice by 31 Dec 2026",
        "SUMMARY:Reminder: Storage unit\\, give notice by 31 Dec 2026",
        "DTSTART;VALUE=DATE:20261231",
    ] {
        assert!(plain.contains(line), "{line}: {plain}");
    }
    // Whatever isn't in it is named, with the reason.
    for (title, why) in [
        ("Phone contract", "needs your answer"),
        ("Car insurance", "needs your answer"),
    ] {
        assert!(!file.contains(title), "{file}");
        let line = card.lines().find(|l| l.contains(title)).unwrap();
        assert!(line.contains(why), "{line}");
    }
    // Looking at the page writes nothing.
    assert!(!open.folder.join("lastsafeday").exists());
}

#[test]
fn only_confirmed_contracts_have_a_letter() {
    let open = demo();
    let page = open.get("files").1;
    let mut letters = 0;
    for result in open.results() {
        let path = result.replace("result/", "files/letter/");
        let (code, letter) = open.get(&path);
        let shown = open.get(&result).1;
        // The start page and the result offer it exactly when there is one.
        assert_eq!(card(&page).contains(&path), code == 200, "{path}");
        assert_eq!(shown.contains(&path), code == 200, "{path}");
        if code == 200 {
            letters += 1;
            assert!(shown.contains("hero confirmed"), "{shown}");
            assert!(is_download(&letter, "text/plain"), "{letter}");
            assert!(letter.contains("DRAFT. Check it"), "{letter}");
        } else {
            assert_eq!(code, 404);
        }
    }
    assert!(letters > 1);
    let name = "download=\"gym-contract-gym-2026-12-30.txt\"";
    assert!(card(&page).contains(name), "{page}");
    for path in ["files/letter/x", "files/facts.json", "files/letter/..%2f"] {
        assert_eq!(open.get(path).0, 404, "{path}");
    }
}

#[test]
fn an_answered_contract_is_in_the_calendar_but_has_no_letter() {
    let open = Open::new(&[("phone.txt", PHONE)], Some(phone()));
    let page = open.get("files").1;
    assert!(!card(&page).contains("files/calendar"), "{page}");
    assert!(card(&page).contains("needs your answer"), "{page}");
    let result = open.results()[0].clone();
    open.answer(
        &format!("{result}/answer"),
        "fact=start_date&value=2026-04-03",
    );
    let page = open.get("files").1;
    assert!(card(&page).contains("files/calendar"), "{page}");
    assert!(!card(&page).contains("files/letter"), "{page}");
    assert!(open.get("files/calendar").1.contains("Check: "));
}

#[test]
fn a_date_is_added_changed_and_removed() {
    let (files, facts) = contract();
    let open = Open::new(&files, Some(facts));
    let own = format!("http://{}", open.host);
    let read = |name: &str| {
        std::fs::read_to_string(open.folder.join("lastsafeday").join(name)).unwrap_or_default()
    };
    assert!(
        open.get("")
            .1
            .contains("href=\"add\" data-popup aria-label=\"Add a reminder\"")
    );
    let page = open.get("add").1;
    assert!(
        page.contains("name=\"title\"") && page.contains("min=\"2026-12-10\""),
        "{page}"
    );
    let (path, page) = open.answer("add", "title=++Dad%27s+passport+&date=2031-05-02");
    assert!(
        page.contains("Dad&#39;s passport") && page.contains("Fri 2 May 2031"),
        "{page}"
    );
    // No document says so, and the page doesn't claim it.
    assert!(page.contains("Added by you"), "{page}");
    assert!(!page.contains("What the document says"), "{page}");
    assert_eq!(open.results().len(), 2);
    assert!(read("deadlines.ics").contains("20310502"));
    assert!(read("report.html").contains("2 May 2031") && read("report.html").contains("Gym"));

    let (_, page) = open.answer("add", "old=Dad%27s+passport&title=Dad&date=2031-06-02");
    assert!(page.contains("Mon 2 Jun 2031"), "{page}");
    assert_eq!(open.get(&path).0, 404);
    assert_eq!(open.results().len(), 2);

    let (code, _) = open.post("remove", "title=Dad", &own);
    assert_eq!(code, 303);
    assert_eq!(open.results().len(), 1);
    assert!(!read("deadlines.ics").contains("2031"));
    assert!(read("report.html").contains("Gym"));
}

#[test]
fn a_date_that_cannot_be_right_is_not_saved() {
    let open = Open::new(&[], None);
    let own = format!("http://{}", open.host);
    assert!(open.get("").1.contains("href=\"add\""));
    open.answer("add", "title=Passport&date=2031-05-02");
    for (body, why) in [
        ("title=+&date=2031-05-02", "Type a name"),
        ("title=Visa&date=", "Choose a date"),
        ("title=Visa&date=2031-02-30", "Choose a date"),
        ("title=Visa&date=2026-12-09", "has passed"),
        ("title=Visa&date=0031-05-02", "has passed"),
        ("title=Visa&date=9031-05-02", "too far away"),
        // Another person's passport must not replace the first one.
        ("title=passport&date=2028-01-01", "already have a reminder"),
        ("title=Visa+533380006&date=2031-05-02", "long number"),
    ] {
        let (code, page) = open.post("add", body, &own);
        assert_eq!(code, 422, "{body}");
        assert!(page.contains(why), "{body}: {page}");
    }
    // What was typed is still there.
    let page = open
        .post("add", "title=%22%3E%3Cb%3E&date=2026-12-09", &own)
        .1;
    assert!(
        page.contains("value=\"&#34;&#62;&#60;b&#62;\"") && page.contains("value=\"2026-12-09\""),
        "{page}"
    );
    // Renaming can't replace another one, either.
    open.answer("add", "title=Visa&date=2028-01-01");
    let (code, _) = open.post("add", "old=Visa&title=Passport&date=2028-01-01", &own);
    assert_eq!(code, 422);
    for path in ["add", "remove"] {
        let (code, _) = open.post(path, "title=Visa&date=2030-01-01", "https://evil.example");
        assert_eq!(code, 404);
    }
    let page = open.get("").1;
    assert_eq!(open.results().len(), 2);
    assert!(
        page.contains("2 May 2031") && page.contains("1 Jan 2028"),
        "{page}"
    );
}

#[test]
fn adding_a_date_never_wipes_the_report() {
    let (files, facts) = contract();
    let open = Open::new(&files, Some(facts));
    let report =
        || std::fs::read_to_string(open.folder.join("lastsafeday/report.html")).unwrap_or_default();
    open.answer("add", "title=Visa&date=2028-01-01");
    assert!(report().contains("Gym"));
    // Without the facts, only the dates added by hand are known.
    std::fs::remove_file(open.folder.join("facts.json")).unwrap();
    let (_, page) = open.answer("add", "title=Passport&date=2031-05-02");
    assert!(page.contains("Passport"), "{page}");
    assert!(report().contains("Gym"));
}

/// A folder with "bills" (one contract) and "empty" in it, and the page without a
/// chosen folder.
fn choose() -> Open {
    let (files, facts) = contract();
    let made = Open::new(&files, Some(facts));
    let folder = made.folder.with_extension("home");
    let bills = folder.join("bills & more");
    std::fs::create_dir_all(&bills).unwrap();
    std::fs::create_dir_all(folder.join("empty")).unwrap();
    std::fs::create_dir_all(folder.join(".hidden")).unwrap();
    for name in ["a.txt", "facts.json"] {
        std::fs::copy(made.folder.join(name), bills.join(name)).unwrap();
    }
    Open::start(folder, &["--choose".into()], 9)
}

fn path_of(folder: &std::path::Path) -> String {
    let encode = |b: u8| match b {
        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' => char::from(b).to_string(),
        _ => format!("%{b:02X}"),
    };
    let path = folder.to_str().unwrap();
    path.bytes().map(encode).collect()
}

impl Open {
    /// Chooses a folder, and goes on at its address.
    fn choose(&mut self, folder: &std::path::Path) -> (u16, String) {
        let own = format!("http://{}", self.host);
        let (code, reply) = self.post("folder", &format!("path={}", path_of(folder)), &own);
        if code == 303 {
            let to = reply.split("\r\nlocation: ").nth(1).unwrap();
            let to = to.split("\r\n").next().unwrap();
            self.root = to.strip_suffix("start").unwrap().into();
            // The first page is there at once, and goes on to the results.
            let (code, page) = self.get("start");
            assert_eq!(code, 200);
            assert!(page.contains(r#"content="0; url=./""#), "{page}");
        }
        (code, reply)
    }
}

#[test]
fn a_folder_is_chosen_in_the_page() {
    let mut open = choose();
    let home = open.folder.clone();
    // Without a folder, every page leads to the choice.
    for path in ["", "read", "add", "files/calendar"] {
        let (code, reply) = open.get(path);
        assert!(code == 303 && reply.contains("/folder"), "{path}: {reply}");
    }
    assert_eq!(open.get("style.css").0, 200);
    let page = open.get("folder").1;
    assert!(
        page.contains("bills &#38; more") && page.contains("empty"),
        "{page}"
    );
    assert!(!page.contains(".hidden"), "{page}");
    // Inside, it says how many documents there are.
    let page = open
        .get(&format!(
            "folder?at={}",
            path_of(&home.join("bills & more"))
        ))
        .1;
    assert!(page.contains("1 document here"), "{page}");

    assert_eq!(open.choose(&home.join("bills & more")).0, 303);
    let page = open.get("").1;
    assert!(
        page.contains("Gym") && page.contains("bills &#38; more"),
        "{page}"
    );

    // A folder that was never read leads to reading.
    let old = open.root.clone();
    assert_eq!(open.choose(&home.join("empty")).0, 303);
    let page = open.get("").1;
    assert!(
        !page.contains("Gym") && page.contains("Add documents"),
        "{page}"
    );

    // A page of the folder from before can't save into this one.
    let now = std::mem::replace(&mut open.root, old);
    let own = format!("http://{}", open.host);
    let (code, _) = open.post("add", "title=Visa&date=2028-01-01", &own);
    assert_eq!(code, 409);
    let (code, reply) = open.get("");
    assert!(code == 303 && reply.contains(&now), "{reply}");
    open.root = now;
    for folder in ["empty", "bills & more"] {
        assert!(!home.join(folder).join("lastsafeday/added.json").exists());
    }
}

#[test]
fn the_chosen_folder_is_opened_the_next_time() {
    let mut open = choose();
    let home = open.folder.clone();
    let bills = home.join("bills & more");
    open.choose(&bills);
    let again = |home: &PathBuf| Open::start(home.clone(), &["--choose".into()], 9);
    let next = std::mem::ManuallyDrop::new(again(&home));
    assert!(next.get("").1.contains("Gym"));
    let mut next = std::mem::ManuallyDrop::into_inner(next);
    next.program.kill().unwrap();
    next.program.wait().unwrap();
    // If it's gone, the user chooses again.
    std::fs::rename(&bills, home.join("moved")).unwrap();
    let next = again(&home);
    assert_eq!(next.get("").0, 303);
    let page = next.get("folder").1;
    assert!(page.contains("moved") && !page.contains("bills"), "{page}");
}

#[test]
fn a_folder_that_cannot_be_used_is_refused() {
    let mut open = choose();
    let home = open.folder.clone();
    let own = format!("http://{}", open.host);
    std::fs::write(home.join("file.txt"), "x").unwrap();
    for (path, why) in [
        (home.join("missing"), "isn&#39;t a folder"),
        (home.join("file.txt"), "isn&#39;t a folder"),
        (PathBuf::from("empty"), "whole path"),
        (PathBuf::from(""), "whole path"),
    ] {
        let (code, page) = open.choose(&path);
        assert!(code == 422 && page.contains(why), "{path:?}: {page}");
    }
    // Windows copies a path with quotation marks.
    let quoted = format!("%22{}%22", path_of(&home.join("empty")));
    assert_eq!(open.post("folder", &format!("path={quoted}"), &own).0, 303);
    let (code, _) = open.post("folder", "path=x", "https://evil.example");
    assert_eq!(code, 404);
}

#[test]
fn the_folder_stays_while_documents_are_read() {
    let (port, _) = ollama(vec![("SLOW", says("stop", &guarantee("slow")))]);
    let slow = "SLOW. The guarantee ends on 31 May 2027.";
    let mut open = Open::with_model(&[("a.txt", slow)], None, port);
    let own = format!("http://{}", open.host);
    let other = open.folder.join("other");
    std::fs::create_dir(&other).unwrap();
    open.post("read/start", "", &own);
    let (code, page) = open.choose(&other);
    assert!(code == 422 && page.contains("being read"), "{page}");
    wait(&open);
    assert!(open.folder.join("facts.json").exists());
    assert_eq!(open.choose(&other).0, 303);
}

impl Open {
    /// Sends files as the form in the page does.
    fn upload(&self, files: &[(&str, &[u8])], origin: &str) -> (u16, String) {
        let mut body = Vec::new();
        for (name, bytes) in files {
            let head = format!(
                "--xyz\r\nContent-Disposition: form-data; name=\"files\"; filename=\"{name}\"\r\n\r\n"
            );
            body.extend([head.as_bytes(), bytes, b"\r\n"].concat());
        }
        body.extend(b"--xyz--\r\n");
        let mut stream = TcpStream::connect(&self.host).unwrap();
        write!(
            stream,
            "POST {}upload HTTP/1.1\r\nHost: {}\r\nOrigin: {origin}\r\nContent-Type: multipart/form-data; boundary=xyz\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            self.root, self.host, body.len()
        )
        .unwrap();
        stream.write_all(&body).unwrap();
        let mut reply = Vec::new();
        stream.read_to_end(&mut reply).unwrap();
        let reply = String::from_utf8_lossy(&reply).into_owned();
        (reply[9..12].parse().unwrap(), reply)
    }

    /// Uploads, and returns what the page says about it.
    fn add(&self, files: &[(&str, &[u8])]) -> String {
        let (code, reply) = self.upload(files, &format!("http://{}", self.host));
        assert!(code == 303 && reply.contains("location: read"), "{reply}");
        self.get("read").1
    }

    /// All files in the folder, also in folders below it.
    fn files(&self) -> Vec<String> {
        fn list(dir: &std::path::Path, base: &std::path::Path, all: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    list(&path, base, all);
                } else {
                    let name = path.strip_prefix(base).unwrap().to_str().unwrap();
                    all.push(name.replace('\\', "/"));
                }
            }
        }
        let mut all = Vec::new();
        list(&self.folder, &self.folder, &mut all);
        all.sort();
        all
    }
}

#[test]
fn documents_are_added_in_the_page() {
    let (port, _) = ollama(vec![("ONE", says("stop", &guarantee("one")))]);
    let open = Open::with_model(&[], None, port);
    assert!(open.get("").1.contains(">Add documents</a>"));
    let page = open.get("read").1;
    assert!(
        page.contains("type=\"file\"") && page.contains("multiple"),
        "{page}"
    );
    let page = open.add(&[
        ("one.txt", GUARANTEE.as_bytes()),
        ("scan.pdf", b"\x00\xff\r\n--x"),
    ]);
    assert!(page.contains("2 documents were added"), "{page}");
    assert!(page.contains("Read 2 documents"), "{page}");
    assert_eq!(open.files(), ["one.txt", "scan.pdf"]);
    let saved = std::fs::read(open.folder.join("scan.pdf")).unwrap();
    assert_eq!(saved, b"\x00\xff\r\n--x");
    // It says so only once.
    assert!(!open.get("read").1.contains("were added"));
}

#[test]
fn a_document_never_replaces_another_one() {
    let open = Open::new(&[("a.txt", "first")], None);
    let page = open.add(&[
        ("a.txt", b"second"),
        ("a.txt", b"third"),
        ("a.txt", b"first"),
    ]);
    assert_eq!(open.files(), ["a (2).txt", "a (3).txt", "a.txt"]);
    for (name, text) in [
        ("a.txt", "first"),
        ("a (2).txt", "second"),
        ("a (3).txt", "third"),
    ] {
        let saved = std::fs::read_to_string(open.folder.join(name)).unwrap();
        assert_eq!(saved, text);
    }
    assert!(page.contains("a (2).txt"), "{page}");
    // The same document again isn't another one.
    assert!(page.contains("already in the folder"), "{page}");
}

#[test]
fn only_documents_are_added_and_only_in_the_folder() {
    let open = Open::new(&[], None);
    let above = open.folder.parent().unwrap().join("up-lastsafeday.txt");
    for name in [
        "../up-lastsafeday.txt",
        "..\\up-lastsafeday.txt",
        "/tmp/up-lastsafeday.txt",
        "C:\\x\\up-lastsafeday.txt",
    ] {
        open.add(&[(name, b"x")]);
    }
    assert!(!above.exists());
    assert_eq!(open.files(), ["up-lastsafeday.txt"]);
    // None of these is a document, or a name that every system can use.
    for name in [
        "facts.json",
        "run.exe",
        "x",
        "",
        ".hidden.txt",
        "..",
        "con.txt",
        "a:b.txt",
        "what?.txt",
        "a\tb.txt",
    ] {
        let page = open.add(&[(name, b"x")]);
        assert_eq!(open.files(), ["up-lastsafeday.txt"], "{name}");
        if !name.is_empty() {
            assert!(page.contains("role=\"alert\""), "{name}: {page}");
        }
    }
    let page = open.add(&[("<b>.exe", b"x"), ("empty.txt", b"")]);
    assert!(
        page.contains("&#60;b&#62;.exe") && !page.contains("<b>.exe"),
        "{page}"
    );
    assert!(page.contains("empty.txt"), "{page}");
    assert_eq!(open.files(), ["up-lastsafeday.txt"]);
    let (code, _) = open.upload(&[("evil.txt", b"x")], "https://evil.example");
    assert_eq!(code, 404);
    assert_eq!(open.files(), ["up-lastsafeday.txt"]);
}

#[test]
fn too_much_is_refused_and_the_rest_is_added() {
    let open = Open::new(&[], None);
    let large = vec![b'x'; 50 * 1024 * 1024 + 1];
    let page = open.add(&[("large.txt", &large), ("small.txt", b"x")]);
    assert_eq!(open.files(), ["small.txt"]);
    assert!(
        page.contains("large.txt") && page.contains("50 MB"),
        "{page}"
    );
    let names: Vec<String> = (0..101).map(|i| format!("n{i}.txt")).collect();
    let many: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), n.as_bytes())).collect();
    let page = open.add(&many);
    assert_eq!(open.files().len(), 100);
    assert!(page.contains("100 documents"), "{page}");
    assert!(
        page.contains("Read 100 documents"),
        "the folder still works"
    );
}

/// What the button on the page would send.
fn wish(open: &Open, model: &str) -> String {
    let page = open.get("read").1;
    let agreed = page.split("name=\"agreed\" value=\"").nth(1).expect(&page);
    let agreed = agreed.split('"').next().unwrap();
    let all = if page.contains("Everything is read") {
        "all=1&"
    } else {
        ""
    };
    format!("{all}model={model}&agreed={agreed}")
}

#[test]
fn claude_reads_only_what_the_user_agreed_to() {
    let (port, requests) = online(vec![("ONE", 200, guarantee("one"))]);
    let open = Open::with_model(&[("one.txt", GUARANTEE)], None, port);
    let own = format!("http://{}", open.host);
    let sent = || requests.lock().unwrap().len();
    let page = open.get("read").1;
    assert!(
        page.contains("type=\"password\"") && !page.contains("Send 1"),
        "{page}"
    );
    // Without a key, nothing is sent.
    open.post("read/start", "model=claude-sonnet-5-6", &own);
    wait(&open);
    assert_eq!(sent(), 0);
    for (key, why) in [
        ("hunter2", "sk-ant-"),
        (
            concat!("sk-", "ant-wrong-but-long-enough"),
            "doesn&#39;t accept",
        ),
    ] {
        assert_eq!(
            open.post("key", &format!("service=claude&key={key}"), &own)
                .0,
            303
        );
        let page = open.get("read").1;
        assert!(
            page.contains(why) && page.contains("role=\"alert\""),
            "{page}"
        );
        assert!(!page.contains(key), "{page}");
    }
    let (code, _) = open.post(
        "key",
        &format!("service=claude&key={KEY}"),
        "https://evil.example",
    );
    assert_eq!(code, 404);
    open.post("key", &format!("service=claude&key=+{KEY}+"), &own);
    let page = open.get("read").1;
    assert!(page.contains("Send 1 document to Anthropic"), "{page}");
    assert!(
        page.contains("are sent to the one you choose") && !page.contains(KEY),
        "{page}"
    );

    // The list has changed since.
    let yes = &wish(&open, "claude-sonnet-5-6");
    let file = |name: &str| open.folder.join(name);
    let refused = || {
        open.post("read/start", yes, &own);
        wait(&open);
        assert!(open.get("read").1.contains("have changed"));
        assert_eq!(sent(), 0);
    };
    std::fs::write(file("private.txt"), "ONE private").unwrap();
    refused();
    // As many documents as before, but another one.
    std::fs::rename(file("one.txt"), file("kept")).unwrap();
    refused();
    // The same name, but something else in it.
    std::fs::rename(file("private.txt"), file("one.txt")).unwrap();
    refused();
    std::fs::rename(file("kept"), file("one.txt")).unwrap();
    // Nothing says what was agreed to, or the model isn't one of them.
    for wrong in ["model=claude-sonnet-5-6", &wish(&open, "other")] {
        open.post("read/start", wrong, &own);
        wait(&open);
        assert_eq!(sent(), 0);
    }

    open.post("read/start", yes, &own);
    wait(&open);
    assert_eq!(sent(), 1);
    assert!(open.get("").1.contains("Read one"));
    // The key is in none of the files.
    for name in open.files() {
        let text = std::fs::read(open.folder.join(&name)).unwrap();
        assert!(!String::from_utf8_lossy(&text).contains(KEY), "{name}");
    }
    // Each service has its own key.
    open.post("key", &format!("service=openai&key={KEY}"), &own);
    let page = open.get("read").1;
    assert!(page.contains("from Anthropic, not from OpenAI"), "{page}");
    open.post("read/start", &wish(&open, "gpt-6.2-sol"), &own);
    wait(&open);
    assert!(open.get("read").1.contains("no API key for OpenAI"));
    assert_eq!(sent(), 1);
    open.post("key", &format!("service=openai&key={OPENAI_KEY}"), &own);
    open.post("key/remove", "service=claude", &own);
    let page = open.get("read").1;
    assert!(page.contains("to OpenAI<") && !page.contains("to Anthropic<"));
    open.post("read/start", &wish(&open, "gpt-6.2-sol"), &own);
    wait(&open);
    assert_eq!(requests.lock().unwrap()[1]["model"], "gpt-6.2-sol");
    open.post("key/remove", "service=openai", &own);
    let page = open.get("read").1;
    assert!(!page.contains("Send 1") && page.contains("free quota"));
}

#[test]
fn files_that_cannot_be_read_are_listed_in_the_page() {
    let (port, _) = ollama(vec![("ONE", says("stop", &guarantee("one")))]);
    let open = Open::with_model(
        &[
            ("one.txt", GUARANTEE),
            ("lease.doc", "x"),
            ("~$one.docx", "x"),
        ],
        None,
        port,
    );
    let own = format!("http://{}", open.host);
    let page = open.get("read").1;
    assert!(
        page.contains("1 document to read") && page.contains("Read 1 document"),
        "{page}"
    );
    assert!(page.contains("lease.doc <span>can&#39;t be read"), "{page}");
    assert!(
        page.contains("save it as PDF") && !page.contains("~$"),
        "{page}"
    );
    open.post("read/start", "", &own);
    wait(&open);
    let page = open.get("read").1;
    assert!(
        page.contains("lease.doc") && !page.contains("Everything is read"),
        "{page}"
    );
    assert!(page.contains("Nothing new to read"), "{page}");
    assert!(open.get("").1.contains("lease.doc"));

    // A new one needs no model, only new results.
    std::fs::write(open.folder.join("loan.odt"), "x").unwrap();
    assert!(open.get("").1.contains("Update the results"));
    let page = open.get("read").1;
    assert!(page.contains("The files have changed"), "{page}");
    open.post("read/start", "", &own);
    wait(&open);
    assert!(open.get("").1.contains("loan.odt"));

    // Only such files: there is nothing to read or to send.
    let open = Open::new(&[("lease.doc", "x")], None);
    let page = open.get("read").1;
    assert!(
        page.contains("lease.doc") && page.contains("Update the results"),
        "{page}"
    );
    assert!(
        !page.contains("0 document") && !page.contains("Read online"),
        "{page}"
    );
}

#[test]
fn changes_are_counted_without_reading_every_document() {
    let (port, _) = ollama(vec![("ONE", says("stop", &guarantee("one")))]);
    let open = Open::with_model(&[("one.txt", GUARANTEE)], None, port);
    let own = format!("http://{}", open.host);
    let file = |name: &str| open.folder.join(name);
    let count = || {
        let page = open.get("").1;
        let known = [
            "1 new document",
            "1 changed document",
            "2 documents to read",
            "Update the results",
        ];
        known
            .into_iter()
            .find(|k| page.contains(k))
            .unwrap_or("nothing")
    };
    open.post("read/start", "", &own);
    wait(&open);
    assert_eq!(count(), "nothing");
    // Another size, and the same size.
    std::fs::write(file("one.txt"), format!("{GUARANTEE} More.")).unwrap();
    assert_eq!(count(), "1 changed document");
    std::fs::write(file("one.txt"), GUARANTEE.replace("2027", "2028")).unwrap();
    assert_eq!(count(), "1 changed document");
    // The same document again, with a new time and under a new name.
    std::fs::write(file("one.txt"), GUARANTEE).unwrap();
    assert_eq!(count(), "nothing");
    std::fs::write(file("two.txt"), "x").unwrap();
    assert_eq!(count(), "1 new document");
    std::fs::remove_file(file("two.txt")).unwrap();
    std::fs::rename(file("one.txt"), file("new.txt")).unwrap();
    assert_eq!(count(), "Update the results");
}

/// Starts the page as in a container, and returns the port where it really listens.
fn listening(more: &[&str]) -> (Open, u16) {
    let folder = std::env::temp_dir().join(format!("lastsafeday-listen-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    // A port that was free a moment ago.
    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = free.local_addr().unwrap().port();
    drop(free);
    let mut all = vec![folder.clone().into_os_string(), "--listen".into()];
    all.push(format!("127.0.0.1:{port}").into());
    all.extend(more.iter().map(Into::into));
    (Open::start(folder, &all, 9), port)
}

#[test]
fn a_container_can_choose_the_port_and_the_address() {
    let (open, port) = listening(&[]);
    assert_eq!(open.host, format!("127.0.0.1:{port}"));
    assert_eq!(open.get("").0, 200);
    drop(open);

    // The address outside can be another one. Only that one is let in.
    let (mut open, port) = listening(&["--host", "Home.Example:9000"]);
    assert_eq!(open.host, "home.example:9000");
    open.host = format!("127.0.0.1:{port}");
    let root = open.root.clone();
    assert_eq!(open.ask("GET", &root, "home.example:9000").0, 200);
    for other in [open.host.as_str(), "home.example", "evil.example:9000"] {
        assert_eq!(open.ask("GET", &root, other).0, 404, "{other}");
    }
    // A form has to come from there, too.
    let own = format!("http://{}", open.host);
    assert_eq!(open.post("theme", "theme=dark", &own).0, 404);
}

#[test]
fn the_page_says_when_documents_go_to_another_computer() {
    let files = [("one.txt", GUARANTEE)];
    let near = Open::new(&files, None);
    for page in ["", "read"] {
        let page = near.get(page).1;
        assert!(page.contains("Nothing is sent anywhere"), "{page}");
    }

    let mut all = vec![near.folder.clone().into_os_string()];
    all.extend(["--ollama", "ollama.invalid:11434"].map(Into::into));
    let far = Open::start(near.folder.join("."), &all, 0);
    for page in ["", "read"] {
        let page = far.get(page).1;
        assert!(page.contains("Ollama at ollama.invalid:11434"), "{page}");
        assert!(!page.contains("Nothing is sent"), "{page}");
        assert!(!page.contains("on this computer reads"), "{page}");
    }
}

#[test]
fn an_address_that_browsers_never_send_is_refused() {
    for host in [
        "http://home.example",
        "home.example/",
        "a b",
        "",
        "x\r\nSet-Cookie: a",
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_lastsafeday"))
            .args(["open", ".", "--no-browser", "--host", host])
            .output()
            .unwrap();
        assert!(!out.status.success(), "{host}");
    }
}
