//! Tests for the READY rules listed in `src/verify.rs`.

use jiff::civil::{Date, date};
use lastsafeday::answers::Answer;
use lastsafeday::check::{Action, Outcome, Status, run};
use lastsafeday::facts::{Document, FactsFile};
use lastsafeday::read::{Content, Source};
use serde_json::{Value, json};

const TODAY: Date = date(2026, 12, 10);
const GYM: &str = "Gym Membership Agreement\n\nSigned on 20 February 2026.\n\n\
The membership begins on 1 March 2026 and continues for an initial term of twelve (12) months. \
At the end of the initial term the membership renews automatically for further periods of 12 months.\n\n\
You may cancel by giving 60 days’ written notice before the end of the term. \
Notice must be received by our office.";

fn fact(t: &str, value: &str, unit: Option<&str>, quote: &str) -> Value {
    json!({"obligation_id": "gym", "type": t, "value": value, "unit": unit, "quote": quote})
}
fn doc(file: &str, facts: Vec<Value>) -> Value {
    json!({"file": file, "kind": "contract", "title": "Gym contract", "language": "en", "facts": facts})
}
fn gym_facts() -> Vec<Value> {
    vec![
        fact("start_date", "2026-03-01", None, "begins on 1 March 2026"),
        fact(
            "duration",
            "12",
            Some("months"),
            "initial term of twelve (12) months",
        ),
        fact(
            "notice_period",
            "60",
            Some("days"),
            "60 days' written notice before the end of the term",
        ),
        fact(
            "notice_anchor",
            "end_of_term",
            None,
            "before the end of the term",
        ),
        fact(
            "auto_renews",
            "true",
            None,
            "the membership renews automatically",
        ),
        fact(
            "renewal_length",
            "12",
            Some("months"),
            "renews automatically for further periods of 12 months",
        ),
    ]
}
fn check_docs(docs: Vec<Value>, texts: &[(&str, &str)], today: Date) -> Vec<Outcome> {
    check_answered(docs, texts, today, &[])
}
fn check_answered(
    docs: Vec<Value>,
    texts: &[(&str, &str)],
    today: Date,
    answers: &[Answer],
) -> Vec<Outcome> {
    let documents: Vec<Document> = docs
        .into_iter()
        .map(|d| serde_json::from_value(d).unwrap())
        .collect();
    let read = |f: &str| match texts.iter().find(|(name, _)| *name == f) {
        Some((_, "PHOTO")) => Source {
            content: Content::Photo,
            paged: false,
            scanned: vec![],
            unsure: vec![],
        },
        Some((_, t)) => Source {
            content: Content::Text(vec![t.to_string()]),
            paged: false,
            scanned: vec![],
            unsure: vec![],
        },
        None => Source {
            content: Content::Unreadable("missing".into()),
            paged: false,
            scanned: vec![],
            unsure: vec![],
        },
    };
    run(&FactsFile { documents }, answers, &read, today)
}
fn one(docs: Vec<Value>, texts: &[(&str, &str)]) -> Outcome {
    let mut all = check_docs(docs, texts, TODAY);
    assert_eq!(all.len(), 1, "{all:#?}");
    all.remove(0)
}
fn gym_with(i: usize, new: Value) -> Outcome {
    let mut f = gym_facts();
    f[i] = new;
    one(vec![doc("gym.txt", f)], &[("gym.txt", GYM)])
}
/// One end date in one text.
fn end_date(text: &str, value: &str, quote: &str) -> Outcome {
    one(
        vec![doc("a.txt", vec![fact("end_date", value, None, quote)])],
        &[("a.txt", text)],
    )
}

#[test]
fn gym_contract_is_ready() {
    let o = one(vec![doc("gym.txt", gym_facts())], &[("gym.txt", GYM)]);
    assert_eq!(o.status, Status::Ready, "{o:#?}");
    assert_eq!(
        (o.action, o.date),
        (Action::CancelBy, Some(date(2026, 12, 30)))
    );
}

#[test]
fn missed_deadline_rolls_to_the_next_term() {
    let all = check_docs(
        vec![doc("gym.txt", gym_facts())],
        &[("gym.txt", GYM)],
        date(2027, 1, 15),
    );
    assert_eq!(all[0].status, Status::Ready, "{all:#?}");
    assert_eq!(all[0].date, Some(date(2027, 12, 31)));
    assert!(
        all[0].notes.iter().any(|n| n.contains("30 Dec 2026")),
        "{:?}",
        all[0].notes
    );
}

#[test]
fn rule_1_invented_quote_is_rejected() {
    let o = gym_with(
        0,
        fact(
            "start_date",
            "2026-03-01",
            None,
            "starts from 1 March 2026 onwards",
        ),
    );
    assert_eq!(o.status, Status::Check);
    assert!(
        o.notes.iter().any(|n| n.contains("isn't in the document")),
        "{:?}",
        o.notes
    );
}

#[test]
fn rule_1_part_of_a_number_is_not_a_match() {
    let o = gym_with(5, fact("renewal_length", "2", Some("months"), "2 months"));
    let used = o
        .evidence
        .iter()
        .find(|e| e.label == "renewal length")
        .unwrap();
    assert!(!used.confirmed, "{o:#?}");
}

#[test]
fn rule_1_ignores_layout_only() {
    let text = "The policy ex-\npires   on\n28 February\n2027.";
    let o = end_date(text, "2027-02-28", "The policy EXPIRES on 28 February 2027");
    assert_eq!(o.status, Status::Ready, "{o:#?}");
}

#[test]
fn rule_2_value_must_match_the_quote() {
    let o = gym_with(
        0,
        fact("start_date", "2026-04-01", None, "begins on 1 March 2026"),
    );
    assert_eq!(o.status, Status::Check);
    let o = gym_with(
        2,
        fact(
            "notice_period",
            "30",
            Some("days"),
            "60 days' written notice before the end of the term",
        ),
    );
    assert_eq!(o.status, Status::Check);
}

#[test]
fn rule_2_other_languages_are_check() {
    let mut d = doc(
        "a.txt",
        vec![fact(
            "end_date",
            "2027-02-28",
            None,
            "expires on 28 February 2027",
        )],
    );
    d["language"] = json!("de");
    assert_eq!(
        one(vec![d], &[("a.txt", "It expires on 28 February 2027.")]).status,
        Status::Check
    );
}

#[test]
fn rule_3_signing_date_is_not_a_start_date() {
    let o = gym_with(
        0,
        fact(
            "start_date",
            "2026-02-20",
            None,
            "Signed on 20 February 2026",
        ),
    );
    assert_eq!(o.status, Status::Check, "{o:#?}");
    // Even when the quote also contains the right words for another date.
    let text = "Signed on 20 February 2026, the membership begins on 1 March 2026 for a term of 12 months.";
    let facts = vec![
        fact("start_date", "2026-02-20", None, text),
        fact("duration", "12", Some("months"), "for a term of 12 months"),
    ];
    assert_eq!(
        one(vec![doc("a.txt", facts)], &[("a.txt", text)]).status,
        Status::Check
    );
}

#[test]
fn rule_3_misleading_end_dates_are_check() {
    for (text, value) in [
        ("You can cancel until 30 June 2027.", "2027-06-30"),
        ("This policy does not expire on 30 June 2027.", "2027-06-30"),
        ("Date of issue 2 May 2021.", "2021-05-02"),
        ("The policy was signed 2 May 2021.", "2021-05-02"),
        (
            "For example, a policy that expires on 30 June 2027 is renewed in July.",
            "2027-06-30",
        ),
        (
            "Start date End date 1 March 2026 28 February 2027",
            "2026-03-01",
        ),
        ("Your free trial ends on 30 June 2027.", "2027-06-30"),
        ("30 June 2027", "2027-06-30"),
    ] {
        assert_ne!(
            end_date(text, value, text.trim_end_matches('.')).status,
            Status::Ready,
            "{text}"
        );
    }
}

#[test]
fn rule_3_trimmed_quote_cannot_hide_a_negation() {
    let o = end_date(
        "The policy does not expire on 30 June 2027.",
        "2027-06-30",
        "expire on 30 June 2027",
    );
    assert_eq!(o.status, Status::Check, "{o:#?}");
}

#[test]
fn rule_3_common_wordings_are_ready() {
    for (text, value) in [
        ("The policy expires on 28 February 2027.", "2027-02-28"),
        ("Valid until February 28th, 2027", "2027-02-28"),
        ("Date of expiry: 28 FEB 2027", "2027-02-28"),
        (
            "Cover runs from 1 March 2026 to 28 February 2027.",
            "2027-02-28",
        ),
        ("Start: 1 March 2026\nEnd: 28 February 2027", "2027-02-28"),
        ("Expires 2027-02-28", "2027-02-28"),
        ("Expiry date 28/02/2027", "2027-02-28"),
    ] {
        let o = end_date(text, value, text.trim_end_matches('.'));
        assert_eq!(
            (o.status, o.date),
            (Status::Ready, Some(date(2027, 2, 28))),
            "{text}\n{o:#?}"
        );
    }
}

#[test]
fn rule_4_competing_dates_are_check() {
    let text = "The policy expires on 28 February 2027.\n\nCover ends on 31 March 2027.";
    assert_eq!(
        end_date(text, "2027-02-28", "expires on 28 February 2027").status,
        Status::Check
    );
}

#[test]
fn rule_4_competing_notice_periods_are_check() {
    let text = format!("{GYM}\n\nStudents may leave with 14 days' notice.");
    let o = one(vec![doc("gym.txt", gym_facts())], &[("gym.txt", &text)]);
    assert_eq!(o.status, Status::Check, "{o:#?}");
}

#[test]
fn the_other_side_s_notice_is_not_yours() {
    let text = "The term begins on 1 March 2026 and lasts 12 months. We may terminate by giving 60 days' notice before the end of the term.";
    let f = vec![
        fact("start_date", "2026-03-01", None, "begins on 1 March 2026"),
        fact("duration", "12", Some("months"), "lasts 12 months"),
        fact(
            "notice_period",
            "60",
            Some("days"),
            "60 days' notice before the end of the term",
        ),
        fact(
            "notice_anchor",
            "end_of_term",
            None,
            "before the end of the term",
        ),
    ];
    assert_eq!(
        one(vec![doc("a.txt", f)], &[("a.txt", text)]).status,
        Status::Check
    );
}

#[test]
fn numeric_dates_are_asked_about() {
    let o = end_date(
        "Cover expires 03/04/2027",
        "2027-04-03",
        "Cover expires 03/04/2027",
    );
    assert_eq!(o.status, Status::Answer);
    let q = o.question.unwrap();
    assert_eq!(q.options, ["3 Apr 2027", "4 Mar 2027"]);
    assert_eq!(o.date, None);
}

#[test]
fn another_date_can_settle_the_order() {
    let text = "Issued 25/03/2026. Cover expires 03/04/2027";
    let o = end_date(text, "2027-04-03", "Cover expires 03/04/2027");
    assert_eq!(o.status, Status::Ready, "{o:#?}");
    // The AI read it the other way round.
    assert_eq!(
        end_date(text, "2027-03-04", "Cover expires 03/04/2027").status,
        Status::Check
    );
}

#[test]
fn photos_are_check() {
    let o = one(
        vec![doc(
            "a.jpg",
            vec![fact("end_date", "2027-05-13", None, "ends 13 May 2027")],
        )],
        &[("a.jpg", "PHOTO")],
    );
    assert_eq!((o.status, o.date), (Status::Check, Some(date(2027, 5, 13))));
}

#[test]
fn business_days_are_check() {
    let text = "The contract ends on 18 December 2026. Give 10 working days' notice before the end of the contract.";
    let f = vec![
        fact(
            "end_date",
            "2026-12-18",
            None,
            "The contract ends on 18 December 2026",
        ),
        fact(
            "notice_period",
            "10",
            Some("business_days"),
            "10 working days' notice",
        ),
        fact(
            "notice_anchor",
            "end_of_term",
            None,
            "before the end of the contract",
        ),
    ];
    let all = check_docs(vec![doc("a.txt", f)], &[("a.txt", text)], date(2026, 12, 1));
    assert_eq!(
        (all[0].status, all[0].date),
        (Status::Check, Some(date(2026, 12, 4))),
        "{all:#?}"
    );
}

#[test]
fn stated_and_calculated_end_disagree() {
    let text =
        "The term begins on 1 March 2026 and lasts 12 months. The contract ends on 31 March 2027.";
    let f = vec![
        fact("start_date", "2026-03-01", None, "begins on 1 March 2026"),
        fact("duration", "12", Some("months"), "lasts 12 months"),
        fact("end_date", "2027-03-31", None, "ends on 31 March 2027"),
    ];
    let o = one(vec![doc("a.txt", f)], &[("a.txt", text)]);
    assert_eq!(
        (o.status, o.date),
        (Status::Check, Some(date(2027, 2, 28))),
        "{o:#?}"
    );
}

#[test]
fn renewing_contract_without_notice_clause_asks() {
    let f = gym_facts()
        .into_iter()
        .filter(|f| !f["type"].as_str().unwrap().starts_with("notice"))
        .collect();
    let text = GYM.split("You may cancel").next().unwrap();
    assert_eq!(
        one(vec![doc("gym.txt", f)], &[("gym.txt", text)]).status,
        Status::Answer
    );
}

#[test]
fn unreported_notice_period_is_check() {
    let f = gym_facts().into_iter().take(2).collect();
    assert_eq!(
        one(vec![doc("gym.txt", f)], &[("gym.txt", GYM)]).status,
        Status::Check
    );
}

#[test]
fn unclear_always_asks() {
    let mut d = doc("gym.txt", gym_facts());
    d["unclear"] =
        json!([{"obligation_id": "gym", "question": "Which plan?", "options": ["A", "B"]}]);
    assert_eq!(one(vec![d], &[("gym.txt", GYM)]).status, Status::Answer);
}

#[test]
fn rolling_contract() {
    let text = "This is a rolling contract. You may cancel at any time by giving 30 days' notice.";
    let f = vec![
        fact(
            "notice_period",
            "30",
            Some("days"),
            "giving 30 days' notice",
        ),
        fact("notice_anchor", "any_time", None, "cancel at any time"),
    ];
    let all = check_docs(
        vec![doc("a.txt", f)],
        &[("a.txt", text)],
        date(2026, 12, 23),
    );
    assert_eq!(
        (all[0].action, all[0].date),
        (Action::EndsIfNoticeToday, Some(date(2027, 1, 22)))
    );
    assert_eq!(all[0].status, Status::Ready, "{all:#?}");
}

fn month_end(today: Date, unclear: bool) -> Outcome {
    let quote = "one month's notice to the end of a month";
    let mut d = doc(
        "a.txt",
        vec![
            fact("notice_period", "1", Some("months"), quote),
            fact("notice_anchor", "end_of_month", None, quote),
        ],
    );
    if unclear {
        d["unclear"] = json!([{"obligation_id": "gym", "question": "Which plan?"}]);
    }
    let text = format!("This is a rolling contract. You must give {quote}.");
    check_docs(vec![d], &[("a.txt", &text)], today).remove(0)
}

#[test]
fn last_day_to_give_notice_is_shown() {
    let o = month_end(date(2027, 1, 20), false);
    assert_eq!(
        (o.status, o.date),
        (Status::Ready, Some(date(2027, 2, 28))),
        "{o:#?}"
    );
    assert_eq!(
        o.notes,
        ["To end on 28 Feb 2027, give notice by 28 Jan 2027."]
    );
    // On the last day itself.
    assert_eq!(month_end(date(2027, 1, 28), false).status, Status::Ready);
    // From here, a month back from 28 February has passed, but a month from today still fits.
    for day in [29, 30, 31] {
        let o = month_end(date(2027, 1, day), false);
        assert_eq!(
            (o.status, o.date),
            (Status::Check, Some(date(2027, 2, 28))),
            "{o:#?}"
        );
        assert!(o.notes[0].contains("28 Jan 2027"), "{o:#?}");
    }
    // An open question comes first.
    let o = month_end(date(2027, 1, 20), true);
    assert_eq!(o.status, Status::Answer);
    assert!(o.notes.is_empty(), "{o:#?}");
}

#[test]
fn later_letter_replaces_the_notice_period() {
    let letter = "Changes to your membership. You may now cancel by giving 30 days' notice before the end of the term.";
    let mut l = doc(
        "letter.txt",
        vec![fact(
            "notice_period",
            "30",
            Some("days"),
            "giving 30 days' notice before the end of the term",
        )],
    );
    l["amends"] = json!("gym.txt");
    let texts = [("gym.txt", GYM), ("letter.txt", letter)];
    let o = one(vec![doc("gym.txt", gym_facts()), l.clone()], &texts);
    assert_eq!(
        (o.status, o.date),
        (Status::Ready, Some(date(2027, 1, 29))),
        "{o:#?}"
    );
    // Original missing.
    assert_eq!(one(vec![l.clone()], &texts).status, Status::Answer);
    // Two letters change the same thing.
    let mut l2 = l.clone();
    l2["file"] = json!("letter2.txt");
    let texts = [
        ("gym.txt", GYM),
        ("letter.txt", letter),
        ("letter2.txt", letter),
    ];
    assert_eq!(
        one(vec![doc("gym.txt", gym_facts()), l, l2], &texts).status,
        Status::Answer
    );
}

#[test]
fn unreported_change_in_a_later_letter_is_check() {
    let mut l = doc("letter.txt", vec![]);
    l["amends"] = json!("gym.txt");
    let letter = "You may now cancel by giving 90 days' notice before the end of the term.";
    let o = one(
        vec![doc("gym.txt", gym_facts()), l],
        &[("gym.txt", GYM), ("letter.txt", letter)],
    );
    assert_eq!(o.status, Status::Check, "{o:#?}");
}

const TWO: &str = "Broadband. The broadband term begins on 1 March 2026 and lasts 12 months.\n\n\
Mobile. The mobile term begins on 1 June 2026 and lasts 24 months.";

fn two_terms(first: &str, second: &str) -> Vec<Outcome> {
    let f = |id: &str, t: &str, v: &str, u: Option<&str>, q: &str| {
        let mut f = fact(t, v, u, q);
        f["obligation_id"] = json!(id);
        f
    };
    let facts = vec![
        f(
            "broadband",
            "start_date",
            "2026-03-01",
            None,
            "broadband term begins on 1 March 2026",
        ),
        f(first, "duration", "12", Some("months"), "lasts 12 months"),
        f(
            "mobile",
            "start_date",
            "2026-06-01",
            None,
            "mobile term begins on 1 June 2026",
        ),
        f(second, "duration", "24", Some("months"), "lasts 24 months"),
    ];
    check_docs(vec![doc("a.txt", facts)], &[("a.txt", TWO)], TODAY)
}

#[test]
fn two_terms_stay_separate() {
    let all = two_terms("broadband", "mobile");
    let got: Vec<_> = all.iter().map(|o| (o.status, o.date.unwrap())).collect();
    assert_eq!(
        got,
        [
            (Status::Ready, date(2027, 2, 28)),
            (Status::Ready, date(2028, 5, 31))
        ],
        "{all:#?}"
    );
}

#[test]
fn mixed_up_terms_are_check() {
    let all = two_terms("mobile", "broadband");
    assert!(all.iter().all(|o| o.status == Status::Check), "{all:#?}");
}

#[test]
fn ends_of_other_things_are_check() {
    for text in [
        "This offer expires on 30 June 2027.",
        "The introductory discount ends on 30 June 2027.",
        "The cooling-off period ends on 30 June 2027.",
        "Your notice period ends on 30 June 2027.",
        "The probation period ends on 30 June 2027.",
        "The previous contract ends on 30 June 2027.",
    ] {
        let o = end_date(text, "2027-06-30", text.trim_end_matches('.'));
        assert_ne!(o.status, Status::Ready, "{text}");
    }
}

#[test]
fn notice_they_give_you_is_not_your_notice() {
    let term = "The term begins on 1 March 2026 and lasts 12 months.";
    for clause in [
        "We will give you 60 days' notice before the end of the term.",
        "The club shall send the member 60 days' notice before the end of the term.",
        "You will receive 60 days' notice before the end of the term.",
        "You are entitled to 60 days' notice of price changes before the end of the term.",
        "The landlord may end the lease with 60 days' notice before the end of the term.",
    ] {
        let facts = vec![
            fact("start_date", "2026-03-01", None, "begins on 1 March 2026"),
            fact("duration", "12", Some("months"), "lasts 12 months"),
            fact("notice_period", "60", Some("days"), clause),
            fact("notice_anchor", "end_of_term", None, clause),
        ];
        let text = format!("{term} {clause}");
        let o = one(vec![doc("a.txt", facts)], &[("a.txt", &text)]);
        assert_ne!(o.status, Status::Ready, "{clause}");
    }
}

/// Reports a start date and a length, and returns the only result.
fn started(text: &str, start_quote: &str, length: &str, length_quote: &str) -> Outcome {
    let facts = vec![
        fact("start_date", "2026-05-01", None, start_quote),
        fact("duration", length, Some("months"), length_quote),
    ];
    let mut o = check_docs(vec![doc("a.txt", facts)], &[("a.txt", text)], TODAY);
    assert_eq!(o.len(), 1, "{o:#?}");
    o.remove(0)
}

#[test]
fn rule_3_a_trial_is_not_the_contract() {
    let o = started(
        "Your free trial starts on 1 May 2026. The plan has a minimum term of 12 months.",
        "starts on 1 May 2026",
        "12",
        "a minimum term of 12 months",
    );
    assert_eq!(o.status, Status::Check, "{o:#?}");
    let o = started(
        "The plan starts on 1 May 2026. The free trial lasts for 2 months.",
        "The plan starts on 1 May 2026",
        "2",
        "lasts for 2 months",
    );
    assert_eq!(o.status, Status::Check, "{o:#?}");
    // A trial mentioned elsewhere doesn't get in the way.
    let o = started(
        "Your free trial starts on 1 April 2026. The plan starts on 1 May 2026 for a term of 12 months.",
        "The plan starts on 1 May 2026",
        "12",
        "a term of 12 months",
    );
    assert_eq!(o.status, Status::Ready, "{o:#?}");
    assert_eq!(o.date, Some(date(2027, 4, 30)));
}

fn answer(t: &str, typed: &str) -> Answer {
    let t = lastsafeday::answers::parse_fact(t).unwrap();
    Answer::new("gym.txt".into(), "gym".into(), t, typed).unwrap()
}
fn answered(facts: Vec<Value>, text: &str, answers: &[Answer]) -> Outcome {
    let docs = vec![doc("gym.txt", facts)];
    let mut all = check_answered(docs, &[("gym.txt", text)], TODAY, answers);
    assert_eq!(all.len(), 1, "{all:#?}");
    all.remove(0)
}
fn without(t: &str) -> Vec<Value> {
    let mut facts = gym_facts();
    facts.retain(|f| f["type"] != t);
    facts
}

#[test]
fn an_answer_gives_a_date_but_never_ready() {
    let text = GYM.replace("begins on 1 March 2026 and", "begins when you join and");
    let facts = without("start_date");
    assert_eq!(answered(facts.clone(), &text, &[]).status, Status::Answer);
    let o = answered(facts, &text, &[answer("start_date", "2026-03-01")]);
    assert_eq!(
        (o.status, o.action, o.date),
        (Status::Check, Action::CancelBy, Some(date(2026, 12, 30)))
    );
    assert!(o.notes.iter().any(|n| n.contains("your answer")), "{o:#?}");
    let e = o.evidence.iter().find(|e| e.label == "start date").unwrap();
    assert!(!e.confirmed && e.file == "answered by you", "{e:?}");
}

#[test]
fn every_answered_fact_keeps_the_result_from_ready() {
    // Also facts that don't show up as the basis of the date, such as the renewal.
    for (t, typed) in [
        ("start_date", "2026-03-01"),
        ("duration", "12 months"),
        ("notice_period", "60 days"),
        ("notice_anchor", "the end of the term"),
        ("auto_renews", "yes"),
        ("renewal_length", "1 year"),
    ] {
        let o = answered(without(t), GYM, &[answer(t, typed)]);
        assert_eq!(o.status, Status::Check, "{t}: {o:#?}");
        assert_eq!(o.date, Some(date(2026, 12, 30)), "{t}");
    }
}

#[test]
fn an_answer_that_differs_from_the_document_is_pointed_out() {
    let o = answered(gym_facts(), GYM, &[answer("notice_period", "30 days")]);
    assert_eq!((o.status, o.date), (Status::Check, Some(date(2027, 1, 29))));
    assert!(o.notes.iter().any(|n| n.contains("60 days")), "{o:#?}");
    // The same value as the document changes nothing.
    let o = answered(gym_facts(), GYM, &[answer("notice_period", "60 days")]);
    assert_eq!(o.status, Status::Ready);
}

#[test]
fn a_date_with_two_readings_only_takes_one_of_them() {
    let text = GYM.replace("1 March 2026", "03/04/2026");
    let mut facts = without("start_date");
    facts.push(fact(
        "start_date",
        "2026-04-03",
        None,
        "begins on 03/04/2026",
    ));
    let ask = |typed: &str| answered(facts.clone(), &text, &[answer("start_date", typed)]);
    let o = ask("2026-03-04");
    assert_eq!((o.status, o.date), (Status::Check, Some(date(2027, 1, 2))));
    assert!(o.evidence.iter().any(|e| e.quote.contains("03/04/2026")));
    let o = ask("2026-05-03");
    assert_eq!((o.status, o.date), (Status::Answer, None));
    assert!(o.notes.iter().any(|n| n.contains("isn't one of")), "{o:#?}");
}

#[test]
fn an_answer_settles_two_reported_values() {
    let mut facts = gym_facts();
    facts.push(fact("notice_period", "30", Some("days"), "30 days"));
    assert_eq!(answered(facts.clone(), GYM, &[]).status, Status::Answer);
    // Not READY, even though the document confirms this one.
    let o = answered(facts, GYM, &[answer("notice_period", "60 days")]);
    assert_eq!(
        (o.status, o.date),
        (Status::Check, Some(date(2026, 12, 30)))
    );
}

#[test]
fn an_answer_does_not_hide_the_ais_question() {
    let mut d = doc("gym.txt", without("notice_period"));
    d["unclear"] = json!([{"obligation_id": "gym", "question": "Is it 30 or 60 days?"}]);
    let texts = [("gym.txt", GYM)];
    let run = |a: &[Answer]| check_answered(vec![d.clone()], &texts, TODAY, a).remove(0);
    assert_eq!(run(&[]).status, Status::Answer);
    let o = run(&[answer("notice_period", "60 days")]);
    assert_eq!(o.status, Status::Check);
    assert!(o.notes.iter().any(|n| n.contains("30 or 60")), "{o:#?}");

    // Also when the answer is what the document was reported to say.
    d["facts"] = json!(gym_facts());
    let o = check_answered(
        vec![d],
        &texts,
        TODAY,
        &[answer("notice_period", "60 days")],
    )
    .remove(0);
    assert_eq!(o.status, Status::Check);
    assert!(o.evidence[0].quote.contains("written notice"), "{o:#?}");
}

#[test]
fn an_answer_cannot_replace_a_missing_document() {
    let mut d = doc("letter.txt", gym_facts());
    d["amends"] = json!("gym.txt");
    let mut a = answer("notice_period", "30 days");
    a.file = "letter.txt".into();
    let all = check_answered(vec![d], &[("letter.txt", GYM)], TODAY, &[a]);
    assert_eq!(all[0].status, Status::Answer, "{all:#?}");
}

#[test]
fn answers_are_for_one_contract_only() {
    let mut other = answer("notice_period", "30 days");
    other.obligation_id = "pool".into();
    let mut elsewhere = answer("notice_period", "30 days");
    elsewhere.file = "pool.txt".into();
    let o = answered(gym_facts(), GYM, &[other, elsewhere]);
    assert_eq!(o.status, Status::Ready);
}

#[test]
fn answers_that_make_no_sense_are_refused() {
    use lastsafeday::answers::parse_fact;
    for (t, typed) in [
        ("start_date", "03/04/2026"),
        ("start_date", "YYYY-MM-DD"),
        ("notice_period", "30"),
        ("notice_period", "0 days"),
        ("notice_period", "-3 days"),
        ("notice_period", "thirty days"),
        ("notice_period", "NUMBER UNIT"),
        ("notice_anchor", "COUNTS_BACK_TO"),
        ("auto_renews", "maybe"),
        ("received_by_rule", "true"),
    ] {
        let t = parse_fact(t).unwrap();
        let a = Answer::new("a".into(), "a".into(), t, typed);
        assert!(a.is_err(), "{typed}: {a:?}");
    }
    assert!(parse_fact("deadline").is_err());
    for typed in ["10 business days", "10 business_days", "1 month"] {
        answer("notice-period", typed);
    }
}

#[test]
fn a_trial_without_a_contract_term_asks_nothing_more() {
    let text = "Your free trial started on 7 December 2026. Your free trial ends on 6 January 2027. After that you pay 12.99 a month.";
    let facts = vec![
        fact(
            "start_date",
            "2026-12-07",
            None,
            "free trial started on 7 December 2026",
        ),
        fact(
            "trial_end",
            "2027-01-06",
            None,
            "free trial ends on 6 January 2027",
        ),
        fact(
            "auto_renews",
            "true",
            None,
            "After that you pay 12.99 a month",
        ),
    ];
    let o = check_docs(vec![doc("a.txt", facts)], &[("a.txt", text)], TODAY);
    assert_eq!(o.len(), 1, "{o:#?}");
    assert_eq!(
        (o[0].status, o[0].action),
        (Status::Ready, Action::TrialEnds)
    );
    // With more than the trial, the contract still gets its own result.
    let text = "Your free trial ends on 6 January 2027. The plan starts on 7 January 2027 for a term of 12 months.";
    let facts = vec![
        fact(
            "trial_end",
            "2027-01-06",
            None,
            "free trial ends on 6 January 2027",
        ),
        fact(
            "start_date",
            "2027-01-07",
            None,
            "The plan starts on 7 January 2027",
        ),
        fact("duration", "12", Some("months"), "a term of 12 months"),
    ];
    let o = check_docs(vec![doc("a.txt", facts)], &[("a.txt", text)], TODAY);
    assert_eq!(o.len(), 2, "{o:#?}");
}

#[test]
fn results_with_the_same_title_are_told_apart() {
    let text = "The phone ends on 1 May 2027. The tablet ends on 1 June 2027.";
    let end = |id: &str, value: &str, quote: &str| json!({"obligation_id": id, "type": "end_date", "value": value, "quote": quote});
    let phone = end("phone", "2027-05-01", "The phone ends on 1 May 2027");
    let tablet = end("my-tablet", "2027-06-01", "The tablet ends on 1 June 2027");
    let titles = |facts: Vec<Value>| -> Vec<String> {
        check_docs(vec![doc("a.txt", facts)], &[("a.txt", text)], TODAY)
            .iter()
            .map(Outcome::full_title)
            .collect()
    };
    assert_eq!(
        titles(vec![phone.clone(), tablet]),
        ["Gym contract (phone)", "Gym contract (my tablet)"]
    );
    assert_eq!(titles(vec![phone]), ["Gym contract"]);
}

/// A guarantee with a known purchase or start date, given as (type, value, quote).
fn guarantee(known: (&str, &str, &str), sentence: &str, quote: &str) -> Outcome {
    let text = format!("{}.\n{sentence}", known.2);
    let facts = vec![
        fact(known.0, known.1, None, known.2),
        fact("duration", "3", Some("years"), quote),
    ];
    one(vec![doc("a.txt", facts)], &[("a.txt", &text)])
}

const BOUGHT: (&str, &str, &str) = (
    "purchase_date",
    "2024-08-03",
    "Date of purchase: 3 August 2024",
);
const STARTED: (&str, &str, &str) = (
    "start_date",
    "2024-08-03",
    "The cover starts on 3 August 2024",
);

#[test]
fn a_length_counted_from_something_else_is_check() {
    for (known, sentence) in [
        (
            BOUGHT,
            "The guarantee is valid for three years from the date of delivery.",
        ),
        (
            BOUGHT,
            "The guarantee is valid for three years after installation.",
        ),
        (
            BOUGHT,
            "The guarantee is valid for three years for parts and labour from delivery.",
        ),
        (
            BOUGHT,
            "The guarantee is valid for three years from purchase or delivery, whichever is later.",
        ),
        (
            BOUGHT,
            "The guarantee is valid for three years from the start date.",
        ),
        (
            BOUGHT,
            "The guarantee is valid for three years from 1 May 2025.",
        ),
        (
            BOUGHT,
            "From the date of delivery, the guarantee is valid for three years.",
        ),
        (
            BOUGHT,
            "The guarantee starts on delivery and is valid for three years.",
        ),
        (
            BOUGHT,
            "The guarantee is valid for three years. The guarantee begins on the day of delivery.",
        ),
        (
            STARTED,
            "The guarantee is valid for three years from the date of purchase.",
        ),
        (
            STARTED,
            "The guarantee is valid for three years from the signing of this contract.",
        ),
    ] {
        // A shorter quote mustn't hide it.
        let o = guarantee(known, sentence, "valid for three years");
        assert_eq!(o.status, Status::Check, "{sentence}: {o:?}");
        assert!(
            o.notes.iter().any(|n| n.contains("something other than")),
            "{sentence}: {:?}",
            o.notes
        );
    }
}

#[test]
fn a_length_counted_from_the_known_date_is_ready() {
    for (known, sentence) in [
        (BOUGHT, "The guarantee is valid for three years."),
        (
            BOUGHT,
            "The guarantee is valid for three years from the date of purchase.",
        ),
        (
            BOUGHT,
            "The guarantee is valid for three years after purchase, for parts and labour.",
        ),
        (
            BOUGHT,
            "The guarantee is valid for three years from the day you bought it.",
        ),
        (
            BOUGHT,
            "The guarantee is valid for three years from 3 August 2024.",
        ),
        (
            BOUGHT,
            "The guarantee is valid for three years. Repairs start after delivery to our workshop.",
        ),
        (
            STARTED,
            "The guarantee is valid for three years from the start date.",
        ),
        (
            STARTED,
            "The guarantee is valid for three years from the start of the contract.",
        ),
        (
            STARTED,
            "The guarantee is valid for three years from that date.",
        ),
    ] {
        let o = guarantee(known, sentence, "valid for three years");
        assert_eq!(o.status, Status::Ready, "{sentence}: {o:?}");
        // Three years that start on 3 August end on 2 August.
        assert_eq!(o.date, Some(date(2027, 8, 2)), "{sentence}");
    }
}

const TERM: &str = "The membership begins on 1 March 2026 for a term of 12 months.";

/// A contract with a start and a length, more text, and more facts.
fn term_and(more: &str, facts: Vec<Value>) -> Outcome {
    let text = format!("{TERM}\n\n{more}");
    let mut all = gym_facts();
    all.truncate(2);
    all[1]["quote"] = json!("a term of 12 months");
    all.extend(facts);
    one(vec![doc("a.txt", all)], &[("a.txt", &text)])
}

fn renewal_note(o: &Outcome) -> bool {
    o.notes.iter().any(|n| n.contains("renew by itself, but"))
}

#[test]
fn an_unreported_renewal_is_check() {
    for more in [
        "The membership renews automatically for further periods of 12 months.",
        "It will be extended by a year unless you cancel.",
        "You can cancel before the membership renews automatically.",
        "Automatic renewal: yes.",
        "This is an auto-renewing plan.",
        "It rolls over each year.",
        "After that it continues until you cancel.",
        "The membership continues month to month after the term.",
        "It is a rolling contract.",
        "The gym will not close. The membership renews automatically.",
    ] {
        let o = term_and(more, vec![]);
        assert_eq!(o.status, Status::Check, "{more}: {o:?}");
        assert!(renewal_note(&o), "{more}: {:?}", o.notes);
    }
}

#[test]
fn other_mentions_of_a_renewal_stay_ready() {
    for more in [
        "The membership does not renew automatically.",
        "It will not automatically be renewed.",
        "There is no automatic renewal.",
        "It ends without automatic extension.",
        "The membership can be renewed by agreement.",
        "Ask us about renewal prices.",
        "Payments are taken automatically each month.",
        "The rules continue to apply until the end of the term.",
    ] {
        let o = term_and(more, vec![]);
        assert_eq!(o.status, Status::Ready, "{more}: {o:?}");
        assert_eq!(o.date, Some(date(2027, 2, 28)), "{more}");
    }
}

#[test]
fn a_renewal_that_contradicts_the_reported_fact_is_check() {
    let ends = "The trial class does not renew.";
    let no = || vec![fact("auto_renews", "false", None, ends)];
    let o = term_and(ends, no());
    assert_eq!(o.status, Status::Ready, "{o:?}");
    let o = term_and(
        &format!("{ends} The membership renews automatically."),
        no(),
    );
    assert_eq!(o.status, Status::Check, "{o:?}");
    assert!(renewal_note(&o), "{:?}", o.notes);
}

#[test]
fn a_cancel_by_date_does_not_need_the_renewal() {
    let mut facts = gym_facts();
    facts.truncate(4);
    let o = one(vec![doc("gym.txt", facts)], &[("gym.txt", GYM)]);
    assert_eq!(o.status, Status::Ready, "{o:?}");
    assert_eq!(o.date, Some(date(2026, 12, 30)));
}

#[test]
fn what_the_notice_counts_back_to_must_be_about_notice() {
    let notice = "You must give 30 days' notice";
    let status = |text: &str, anchor: &str, quote: &str| {
        let facts = vec![
            fact("notice_period", "30", Some("days"), notice),
            fact("notice_anchor", anchor, None, quote),
        ];
        one(vec![doc("a.txt", facts)], &[("a.txt", text)]).status
    };
    for (rule, anchor) in [
        ("to the end of the month", "end_of_month"),
        ("to the end of a calendar quarter", "end_of_quarter"),
    ] {
        let text = format!("{notice} {rule}. Rent is due on Mondays.");
        assert_eq!(status(&text, anchor, rule), Status::Ready, "{text}");
    }
    let text = format!("You can end the rental at any time. {notice}.");
    assert_eq!(status(&text, "any_time", "at any time"), Status::Ready);
    // Lookalikes: the words are about something else.
    for (other, anchor) in [
        ("Rent is due at the end of the month", "end_of_month"),
        ("Prices change at the end of a quarter", "end_of_quarter"),
        ("You can call us at any time", "any_time"),
    ] {
        let text = format!("{notice}. {other}.");
        for quote in [other, &format!("{other}."), &text] {
            assert_ne!(status(&text, anchor, quote), Status::Ready, "{quote}");
        }
    }
}

#[test]
fn the_last_day_to_give_notice_has_reminders() {
    let on = |today| -> Vec<_> {
        let o = month_end(today, false);
        o.reminders.iter().map(|r| (r.on, r.act_now)).collect()
    };
    // Give notice by 28 Jan 2027. The reminder 30 days before is already due.
    let last_week = (date(2027, 1, 21), false);
    assert_eq!(on(date(2027, 1, 2)), [(date(2027, 1, 2), true), last_week]);
    assert_eq!(on(date(2027, 1, 22)), [(date(2027, 1, 22), true)]);
    // In December, notice still fits for the end of January.
    assert_eq!(on(date(2026, 12, 29)), [(date(2026, 12, 29), true)]);
    // A question has no safe date.
    let o = month_end(date(2027, 1, 20), true);
    assert_eq!((o.status, o.reminders.len()), (Status::Answer, 0));
}

const MIETE: &str = "Mietvertrag\n\nUnterzeichnet am 12. Juni 2026.\n\n\
Das Mietverhältnis beginnt am 1. Juli 2026 und hat eine feste Laufzeit von 12 Monaten. \
Der Vertrag verlängert sich um jeweils ein Jahr, wenn er nicht drei Monate vor Ablauf der \
Laufzeit gekündigt wird. Die Miete ist zum Monatsende fällig.";

fn german(file: &str, facts: Vec<Value>) -> Value {
    let mut d = doc(file, facts);
    d["language"] = "de".into();
    d
}
fn miete() -> Vec<Value> {
    vec![
        fact("start_date", "2026-07-01", None, "beginnt am 1. Juli 2026"),
        fact("duration", "12", Some("months"), "Laufzeit von 12 Monaten"),
        fact(
            "notice_period",
            "3",
            Some("months"),
            "drei Monate vor Ablauf der Laufzeit gekündigt wird",
        ),
        fact(
            "notice_anchor",
            "end_of_term",
            None,
            "vor Ablauf der Laufzeit",
        ),
        fact(
            "auto_renews",
            "true",
            None,
            "Der Vertrag verlängert sich um jeweils ein Jahr",
        ),
        fact(
            "renewal_length",
            "1",
            Some("years"),
            "verlängert sich um jeweils ein Jahr",
        ),
    ]
}
/// The reasons for CHECK, without the one that every German document has.
fn other_notes(o: &Outcome) -> Vec<&String> {
    let new = |n: &&String| !n.contains("is in German");
    o.notes.iter().filter(new).collect()
}

#[test]
fn a_german_contract_is_understood_but_not_ready_yet() {
    for language in ["de", "en"] {
        let mut d = german("a.txt", miete());
        // An AI can report the wrong language. The text decides.
        d["language"] = language.into();
        let o = one(vec![d], &[("a.txt", MIETE)]);
        assert_eq!(o.status, Status::Check, "{o:#?}");
        assert_eq!(o.action, Action::CancelBy);
        assert_eq!(o.date, Some(date(2027, 3, 30)));
        assert!(o.evidence.iter().all(|e| e.confirmed), "{o:#?}");
        assert!(o.notes.len() == 1 && other_notes(&o).is_empty(), "{o:#?}");
    }
}

#[test]
fn german_lookalikes_have_a_reason_of_their_own() {
    let cases: [(&str, &str, Vec<Value>); 5] = [
        // A renewal that nobody reported.
        ("", "", miete().into_iter().take(2).collect()),
        ("beginnt am", "wurde unterzeichnet am", miete()),
        ("wenn er nicht drei", "wenn der Vermieter ihn nicht drei", {
            let mut f = miete();
            f[0] = fact(
                "start_date",
                "2026-06-12",
                None,
                "Unterzeichnet am 12. Juni 2026",
            );
            f
        }),
        ("12 Monaten", "12 Monaten ab Übergabe", miete()),
        (
            "fällig.",
            "fällig. Die Mindestlaufzeit beträgt 24 Monate.",
            miete(),
        ),
    ];
    for (from, to, facts) in cases {
        let text = MIETE.replace(from, to);
        let o = one(vec![german("a.txt", facts)], &[("a.txt", &text)]);
        assert_ne!(o.status, Status::Ready);
        assert!(!other_notes(&o).is_empty(), "{to}: {o:#?}");
    }
}

/// A sentence in another language can hold a renewal, too.
#[test]
fn a_renewal_in_the_other_language_is_noticed() {
    let text = "This contract ends on 31 May 2027. You can cancel it by letter to the office.\n\n\
                Der Vertrag verlängert sich automatisch.";
    let o = end_date(text, "2027-05-31", "This contract ends on 31 May 2027");
    assert_eq!(o.status, Status::Check, "{o:#?}");
}

/// Reports the first notice period in the text, with the whole text as the quote.
fn notice(clause: &str, n: &str, unit: &str) -> Outcome {
    term_and(
        clause,
        vec![
            fact("notice_period", n, Some(unit), clause),
            fact(
                "notice_anchor",
                "end_of_term",
                None,
                "before the end of the term",
            ),
        ],
    )
}

#[test]
fn an_end_that_is_not_certain_is_check() {
    for text in [
        "The contract ends at the earliest on 1 May 2027.",
        "The contract ends no earlier than 1 May 2027.",
        "The contract ends on 1 May 2027 at the latest.",
        "The contract will probably end on 1 May 2027.",
        "The contract is expected to end on 1 May 2027.",
        "The contract could end on 1 May 2027.",
        "The contract ends on or about 1 May 2027.",
        "The contract runs at least until 1 May 2027.",
        "Your contract ends on 1 May 2027 if you cancel today.",
        "If you cancel today, your contract ends on 1 May 2027.",
        "If you cancel by 1 April 2027, your contract ends on 1 May 2027.",
        "The contract originally ended on 1 May 2027.",
    ] {
        let o = end_date(text, "2027-05-01", text.trim_end_matches('.'));
        assert_ne!(o.status, Status::Ready, "{text}");
        // A shorter quote can't hide it.
        let o = end_date(text, "2027-05-01", "1 May 2027");
        assert_ne!(o.status, Status::Ready, "{text}");
    }
}

#[test]
fn until_needs_words_about_the_contract() {
    for text in [
        "You may cancel the contract in writing until 1 May 2027.",
        "The prices on this page are guaranteed until 1 May 2027.",
        "The prices for new members are valid until 1 May 2027.",
        "The swimming pool is closed until 1 May 2027.",
        "The membership desk is closed until 1 May 2027.",
        "Invoice period: 1 April 2027 to 1 May 2027",
        "Invoice period from 1 April 2027 to 1 May 2027",
        "The financial year ends on 1 May 2027.",
        "The financial year of the company ends on 1 May 2027.",
    ] {
        let o = end_date(text, "2027-05-01", text.trim_end_matches('.'));
        assert_ne!(o.status, Status::Ready, "{text}");
    }
    for text in [
        "The contract runs until 1 May 2027.",
        "The insurance is in force until 1 May 2027.",
        "Your membership is valid until 1 May 2027.",
        "The lease was signed on 20 April 2026 and lasts until 1 May 2027.",
        "Insurance period from 2 May 2026 to 1 May 2027",
        "The contract ends on 1 May 2027 and you get your deposit back if nothing is broken.",
    ] {
        let o = end_date(text, "2027-05-01", text.trim_end_matches('.'));
        assert_eq!(o.status, Status::Ready, "{text}\n{o:#?}");
    }
}

#[test]
fn an_uncertain_date_still_speaks_against_another_one() {
    let text =
        "The policy expires on 28 February 2027.\n\nThe contract ends no earlier than 1 May 2027.";
    let o = end_date(text, "2027-02-28", "expires on 28 February 2027");
    assert_eq!(o.status, Status::Check, "{o:#?}");
}

#[test]
fn a_start_that_is_not_certain_is_check() {
    for (text, ready) in [
        (
            "The cover will probably begin on 1 May 2026 for a term of 12 months.",
            false,
        ),
        (
            "The cover begins at the earliest on 1 May 2026 for a term of 12 months.",
            false,
        ),
        (
            "The cover begins on 1 May 2026 if you have paid, for a term of 12 months.",
            false,
        ),
        (
            "The cover will begin on 1 May 2026 for a term of 12 months.",
            true,
        ),
    ] {
        let o = started(
            text,
            text.trim_end_matches('.'),
            "12",
            "for a term of 12 months",
        );
        assert_eq!(o.status == Status::Ready, ready, "{text}\n{o:#?}");
    }
}

#[test]
fn a_length_that_is_not_exact_is_check() {
    for (length, ready) in [
        ("a term of at least 12 months", false),
        ("a term of up to 12 months", false),
        ("a term of about 12 months", false),
        ("a term of 12 months or longer", false),
        ("a minimum term of 12 months", true),
        ("a fixed term of 12 months", true),
    ] {
        let text = format!("The plan starts on 1 May 2026 for {length}.");
        let o = started(&text, "The plan starts on 1 May 2026", "12", length);
        assert_eq!(o.status == Status::Ready, ready, "{text}\n{o:#?}");
    }
}

#[test]
fn notice_in_special_cases_is_check() {
    for (clause, n, unit) in [
        (
            "The landlord's notice period is 3 months before the end of the term.",
            "3",
            "months",
        ),
        (
            "The notice period for the landlord is 3 months before the end of the term.",
            "3",
            "months",
        ),
        (
            "Our notice period is 3 months before the end of the term.",
            "3",
            "months",
        ),
        (
            "During probation the notice period is 2 weeks before the end of the term.",
            "2",
            "weeks",
        ),
        (
            "After five years the notice period is 6 months before the end of the term.",
            "5",
            "years",
        ),
        (
            "After five years the notice period is 6 months before the end of the term.",
            "6",
            "months",
        ),
        (
            "After five years of membership, notice is 6 months before the end of the term.",
            "5",
            "years",
        ),
        (
            "Notice depends on your plan, e.g. 30 days' notice before the end of the term.",
            "30",
            "days",
        ),
        (
            "You must give up to 30 days' notice before the end of the term.",
            "30",
            "days",
        ),
    ] {
        let o = notice(clause, n, unit);
        assert_ne!(o.status, Status::Ready, "{clause} {n}");
    }
    for (clause, n, unit) in [
        (
            "Your notice period is 2 months before the end of the term.",
            "2",
            "months",
        ),
        (
            "You must give not less than 2 months' notice before the end of the term.",
            "2",
            "months",
        ),
        (
            "You must give at least 2 months' notice before the end of the term.",
            "2",
            "months",
        ),
        (
            "The contract can be ended after 2 months' written notice before the end of the term.",
            "2",
            "months",
        ),
        (
            "3. 60 days' notice before the end of the term.",
            "60",
            "days",
        ),
        (
            "You must give a month's notice before the end of the term.",
            "1",
            "months",
        ),
    ] {
        let o = notice(clause, n, unit);
        assert_eq!(o.status, Status::Ready, "{clause}\n{o:#?}");
    }
}

#[test]
fn an_unreported_notice_period_is_noticed_in_every_form() {
    for clause in [
        "3. 60 days' notice",
        "You must give a month's notice.",
        "After 60 days' notice is given, the contract ends.",
        "After five years notice is 6 months.",
        "60 days' notice must be given.",
        "During probation the notice period is 2 weeks.",
        "After five years the notice period is 6 months.",
        "Notice depends on your plan, e.g. 30 days' notice.",
    ] {
        let o = term_and(clause, vec![]);
        assert_eq!(o.status, Status::Check, "{clause}");
    }
    for clause in [
        "Prices rise once a month.",
        "The landlord's notice period is 3 months.",
        "Refunds are paid within 14 days.",
        "You will be given 60 days' notice of price changes.",
        "The member is given 60 days' notice.",
    ] {
        let o = term_and(clause, vec![]);
        assert_eq!(o.status, Status::Ready, "{clause}\n{o:#?}");
    }
}

#[test]
fn a_renewal_that_you_have_to_stop_is_noticed() {
    for more in [
        "It will not renew if you give 60 days' notice.",
        "The membership won't renew once you cancel.",
        "If you do not want your membership to renew, you must tell us.",
        "If you don't wish to renew, write to us.",
        "To stop the renewal, write to us.",
    ] {
        let o = term_and(more, vec![]);
        assert!(renewal_note(&o), "{more}: {o:?}");
        assert_eq!(o.status, Status::Check, "{more}");
    }
    for quote in [
        "It will not renew if you give 60 days' notice",
        "It will not renew",
    ] {
        let o = term_and(
            "It will not renew if you give 60 days' notice.",
            vec![fact("auto_renews", "false", None, quote)],
        );
        assert_eq!(o.status, Status::Check, "{quote}: {o:?}");
    }
    for more in [
        "If you want to renew, ask us.",
        "It does not renew. If you move, tell us.",
    ] {
        let o = term_and(more, vec![]);
        assert_eq!(o.status, Status::Ready, "{more}: {o:?}");
    }
}

#[test]
fn a_reported_fact_without_a_usable_value_is_check() {
    let clause = "You must give 60 days' notice.";
    for bad in [
        fact("notice_period", "sixty", Some("days"), "60 days' notice"),
        fact("notice_period", "60", None, "60 days' notice"),
        fact("end_date", "soon", None, "60 days' notice"),
        fact("auto_renews", "maybe", None, "60 days' notice"),
    ] {
        let o = term_and(clause, vec![bad.clone()]);
        assert_eq!(o.status, Status::Check, "{bad}: {o:#?}");
        assert!(
            o.notes.iter().any(|n| n.contains("isn't a usable value")),
            "{bad}: {:?}",
            o.notes
        );
    }
    // The document says nothing about notice, so only the reported fact shows it.
    let o = term_and(
        "Ask at the desk.",
        vec![fact(
            "notice_period",
            "sixty",
            Some("days"),
            "Ask at the desk",
        )],
    );
    assert_eq!(o.status, Status::Check, "{o:#?}");
    // The trial's own date doesn't depend on the contract's facts.
    let text = "Your free trial ends on 6 January 2027. You must give 60 days' notice.";
    let facts = vec![
        fact(
            "trial_end",
            "2027-01-06",
            None,
            "Your free trial ends on 6 January 2027",
        ),
        fact("notice_period", "sixty", Some("days"), "60 days' notice"),
    ];
    let all = check_docs(vec![doc("a.txt", facts)], &[("a.txt", text)], TODAY);
    let trial = all.iter().find(|o| o.action == Action::TrialEnds).unwrap();
    assert_eq!(trial.status, Status::Ready, "{trial:#?}");
}

#[test]
fn an_unreported_end_date_is_check() {
    let ends_note = |o: &Outcome| o.notes.iter().any(|n| n.contains("also gives"));
    for (more, named) in [
        ("The membership ends on 30 June 2026.", "30 Jun 2026"),
        ("The contract expires on 31 March 2027.", "31 Mar 2027"),
        (
            "The contract ends no earlier than 30 June 2027.",
            "30 Jun 2027",
        ),
        ("The contract ends on 03/04/2027.", "3 Apr 2027"),
    ] {
        let o = term_and(more, vec![]);
        assert_eq!(o.status, Status::Check, "{more}: {o:#?}");
        assert!(ends_note(&o), "{more}: {:?}", o.notes);
        assert!(
            o.notes.iter().any(|n| n.contains(named)),
            "{more}: {:?}",
            o.notes
        );
    }
    // Also when the date shown is the last day to cancel.
    let text = format!("{GYM}\n\nThe membership ends on 30 June 2027.");
    let o = one(vec![doc("gym.txt", gym_facts())], &[("gym.txt", &text)]);
    assert_eq!(o.status, Status::Check, "{o:#?}");
    for more in [
        "The membership ends on 28 February 2027.",
        "Your free trial ends on 15 March 2026.",
        "The cooling-off period ends on 14 March 2026.",
        "The offer expires on 31 March 2026.",
        "Signed on 20 February 2026.",
    ] {
        let o = term_and(more, vec![]);
        assert_eq!(o.status, Status::Ready, "{more}: {o:#?}");
    }
    // The end of a later term fits, too.
    let text = format!("{GYM}\n\nThe current term ends on 29 February 2028.");
    let o = one(vec![doc("gym.txt", gym_facts())], &[("gym.txt", &text)]);
    assert_eq!(o.status, Status::Ready, "{o:#?}");
}

#[test]
fn an_end_date_of_another_contract_or_an_old_one_does_not_count() {
    let text = "The gym begins on 1 March 2026 for a term of 12 months. The pool pass ends on 30 June 2027.";
    let mut pool = fact(
        "end_date",
        "2027-06-30",
        None,
        "The pool pass ends on 30 June 2027",
    );
    pool["obligation_id"] = json!("pool");
    let facts = vec![
        fact("start_date", "2026-03-01", None, "begins on 1 March 2026"),
        fact("duration", "12", Some("months"), "a term of 12 months"),
        pool,
    ];
    let all = check_docs(vec![doc("a.txt", facts)], &[("a.txt", text)], TODAY);
    assert!(all.iter().all(|o| o.status == Status::Ready), "{all:#?}");

    // A letter with a new length replaces the old end date.
    let old = format!("{TERM}\n\nThe membership ends on 28 February 2027.");
    let new = "Amendment to your contract. It now has a term of 24 months.";
    let mut letter = doc(
        "b.txt",
        vec![fact(
            "duration",
            "24",
            Some("months"),
            "a term of 24 months",
        )],
    );
    letter["amends"] = json!("a.txt");
    let facts = vec![
        fact("start_date", "2026-03-01", None, "begins on 1 March 2026"),
        fact("duration", "12", Some("months"), "a term of 12 months"),
    ];
    let o = one(
        vec![doc("a.txt", facts), letter],
        &[("a.txt", &old), ("b.txt", new)],
    );
    assert_eq!(
        (o.status, o.date),
        (Status::Ready, Some(date(2028, 2, 29))),
        "{o:#?}"
    );
}

#[test]
fn every_fact_is_shown_once() {
    let text = "Purchased on 1 May 2026. The plan starts on 1 May 2026 for a term of 12 months.";
    let o = one(
        vec![doc(
            "a.txt",
            vec![
                fact(
                    "purchase_date",
                    "2026-05-01",
                    None,
                    "Purchased on 1 May 2026",
                ),
                fact(
                    "start_date",
                    "2026-05-01",
                    None,
                    "The plan starts on 1 May 2026",
                ),
                fact("duration", "12", Some("months"), "a term of 12 months"),
            ],
        )],
        &[("a.txt", text)],
    );
    let labels: Vec<_> = o.evidence.iter().map(|e| e.label).collect();
    assert_eq!(labels.len(), 3, "{labels:?}");
    assert_eq!(labels[0], "length", "{labels:?}");
}

/// Two contracts in one document. Everything about the first one is reported, but for the
/// second one only when it starts and how long it lasts.
fn second_contract(first: &str, second: &str, facts: Vec<Value>) -> Outcome {
    let text = format!(
        "Internet. The internet contract begins on 1 March 2026 for a term of 12 months. {first}\n\n\
         TV. The TV contract begins on 1 June 2026 for a term of 24 months. {second}"
    );
    let named = |id: &str, mut f: Value| {
        f["obligation_id"] = json!(id);
        f
    };
    let mut all: Vec<Value> = [
        fact(
            "start_date",
            "2026-03-01",
            None,
            "The internet contract begins on 1 March 2026",
        ),
        fact("duration", "12", Some("months"), "a term of 12 months"),
    ]
    .into_iter()
    .chain(facts)
    .map(|f| named("internet", f))
    .collect();
    all.push(named(
        "tv",
        fact(
            "start_date",
            "2026-06-01",
            None,
            "The TV contract begins on 1 June 2026",
        ),
    ));
    all.push(named(
        "tv",
        fact("duration", "24", Some("months"), "a term of 24 months"),
    ));
    let found = check_docs(vec![doc("a.txt", all)], &[("a.txt", &text)], TODAY);
    found.into_iter().find(|o| o.id == "tv").unwrap()
}

#[test]
fn a_renewal_of_one_contract_does_not_hide_that_of_another_one() {
    let renews = |quote: &str| vec![fact("auto_renews", "true", None, quote)];
    for (first, second, quote) in [
        (
            "It renews automatically.",
            "It renews automatically.",
            "It renews automatically",
        ),
        (
            "The internet contract renews automatically.",
            "The TV contract will be extended by a year unless you cancel.",
            "The internet contract renews automatically",
        ),
        // One sentence for both.
        (
            "",
            "Both contracts renew automatically.",
            "Both contracts renew automatically",
        ),
        (
            "",
            "All services renew automatically.",
            "All services renew automatically",
        ),
        (
            "",
            "Each contract renews automatically.",
            "Each contract renews automatically",
        ),
    ] {
        let o = second_contract(first, second, renews(quote));
        assert_eq!(o.status, Status::Check, "{first} {second}: {o:?}");
        assert!(renewal_note(&o), "{second}: {:?}", o.notes);
    }
    // Only the first one renews.
    for second in [
        "",
        "It does not renew automatically.",
        "All prices include tax.",
    ] {
        let first = "The internet contract renews automatically each year.";
        let o = second_contract(
            first,
            second,
            renews("The internet contract renews automatically"),
        );
        assert_eq!(o.status, Status::Ready, "{second}: {o:?}");
        assert_eq!(o.date, Some(date(2028, 5, 31)), "{second}");
    }
}

#[test]
fn a_notice_period_of_one_contract_does_not_hide_that_of_another_one() {
    let notice = |quote: &str| vec![fact("notice_period", "30", Some("days"), quote)];
    let own = "You must give 30 days' notice before the end of the term";
    let noted = |o: &Outcome| {
        o.notes
            .iter()
            .any(|n| n.contains("notice period that wasn't"))
    };
    for (first, second, quote) in [
        (
            "You must give 30 days' notice before the end of the term.",
            "You must give 30 days' notice before the end of the term.",
            own,
        ),
        (
            "You must give 30 days' notice before the end of the term.",
            "To cancel TV, you have to give 30 days' notice.",
            own,
        ),
        (
            "",
            "Both contracts need 30 days' notice to cancel.",
            "Both contracts need 30 days' notice to cancel",
        ),
    ] {
        let o = second_contract(first, second, notice(quote));
        assert_eq!(o.status, Status::Check, "{second}: {o:?}");
        assert!(noted(&o), "{second}: {:?}", o.notes);
    }
    let first = "You must give 30 days' notice before the end of the term.";
    for second in ["", "All prices include tax."] {
        let o = second_contract(first, second, notice(own));
        assert_eq!(o.status, Status::Ready, "{second}: {o:?}");
        assert_eq!(o.date, Some(date(2028, 5, 31)), "{second}");
    }
}

/// A notice period and what it counts back to, both from one sentence.
fn notice_from(text: &str, days: &str, quote: &str, anchor: &str, counts: &str) -> Outcome {
    let facts = vec![
        fact("notice_period", days, Some("days"), quote),
        fact("notice_anchor", anchor, None, counts),
    ];
    one(vec![doc("a.txt", facts)], &[("a.txt", text)])
}

#[test]
fn rent_and_notice_in_one_sentence_are_not_mixed_up() {
    let month = "end_of_month";
    for (text, anchor, counts) in [
        (
            "Rent is due at the end of the month and you must give 30 days' notice.",
            month,
            "at the end of the month",
        ),
        (
            "You must give 30 days' notice, and the rent is due at the end of the month.",
            month,
            "at the end of the month",
        ),
        (
            "You must give 30 days' notice to leave and pay the rent before the end of the month.",
            month,
            "before the end of the month",
        ),
        (
            "You must give 30 days' notice, and rent is paid monthly, at the end of the month.",
            month,
            "at the end of the month",
        ),
        (
            "At the end of the month, the rent is due and you can cancel with 30 days' notice.",
            month,
            "At the end of the month",
        ),
        (
            "You must give 30 days' notice while the meter is read at the end of the month.",
            month,
            "at the end of the month",
        ),
        (
            "You must give 30 days' notice and can change the payment date at any time.",
            "any_time",
            "at any time",
        ),
        (
            "You must give 30 days' notice, but you can call us at any time.",
            "any_time",
            "at any time",
        ),
        (
            "You must give 30 days' notice and, at the end of the month, the rent is due.",
            month,
            "at the end of the month",
        ),
        (
            "You must give 30 days' notice and, at the end of the month, the meter is read.",
            month,
            "at the end of the month",
        ),
        (
            "The meter is read at the end of the month if you give 30 days' notice.",
            month,
            "at the end of the month",
        ),
        (
            "You must give 30 days' notice because bills are made at the end of the month.",
            month,
            "at the end of the month",
        ),
        (
            "You must give 30 days' notice (rent is due at the end of the month).",
            month,
            "at the end of the month",
        ),
    ] {
        let quote = "30 days' notice";
        let o = notice_from(text, "30", quote, anchor, counts);
        assert_eq!(o.status, Status::Check, "{text}: {o:?}");
        // Quoting the whole sentence doesn't help.
        let o = notice_from(text, "30", quote, anchor, text);
        assert_ne!(o.status, Status::Ready, "{text}: {o:?}");
    }
    for (text, quote) in [
        (
            "Rent is payable 7 days before the first of the month and you can cancel at any time.",
            "7 days before the first of the month",
        ),
        (
            "You can cancel at any time, and the rent is payable 7 days in advance.",
            "7 days in advance",
        ),
        (
            "You can cancel at any time but the meter is read 7 days before you leave.",
            "7 days before you leave",
        ),
        (
            "You may cancel at any time if the keys are returned 7 days before the end of the month.",
            "7 days before the end of the month",
        ),
        (
            "You may cancel at any time if the rent is paid 7 days before the first.",
            "7 days before the first",
        ),
    ] {
        let o = notice_from(text, "7", quote, "any_time", "cancel at any time");
        assert_eq!(o.status, Status::Check, "{text}: {o:?}");
    }
}

#[test]
fn a_notice_rule_with_more_in_the_sentence_stays_ready() {
    let month = "end_of_month";
    for (text, quote, anchor, counts) in [
        (
            "You must give 30 days' notice to the end of the month.",
            "30 days' notice",
            month,
            "to the end of the month",
        ),
        (
            "You may cancel at the end of any month by giving 30 days' notice and must pay the rent until then.",
            "30 days' notice",
            month,
            "at the end of any month",
        ),
        (
            "Rent is due on Mondays, and you must give 30 days' notice to the end of the month.",
            "30 days' notice",
            month,
            "to the end of the month",
        ),
        (
            "You must give 30 days' notice in writing, to the end of the month.",
            "30 days' notice",
            month,
            "to the end of the month",
        ),
        (
            "You must give 30 days' notice, and only to the end of the month.",
            "30 days' notice",
            month,
            "only to the end of the month",
        ),
        (
            "If you give 30 days' notice, you can leave at the end of any month.",
            "30 days' notice",
            month,
            "at the end of any month",
        ),
        (
            "At any time, you can cancel with 30 days' notice.",
            "30 days' notice",
            "any_time",
            "At any time",
        ),
        (
            "You can cancel at any time with 30 days' notice, and the rent is paid until you leave.",
            "30 days' notice",
            "any_time",
            "cancel at any time",
        ),
        (
            "To cancel, tell us 30 days before the end of the month.",
            "30 days before the end of the month",
            month,
            "before the end of the month",
        ),
        (
            "If you want to cancel, you must write to us 30 days before the end of the month.",
            "30 days before the end of the month",
            month,
            "before the end of the month",
        ),
        (
            "The contract ends at the end of the month if you give 30 days' notice.",
            "30 days' notice",
            month,
            "at the end of the month",
        ),
        (
            "You must give 30 days' notice, to the end of the month, in writing.",
            "30 days' notice",
            month,
            "to the end of the month",
        ),
        (
            "Either party may terminate this agreement at any time by giving the other 30 days' written notice.",
            "30 days' written notice",
            "any_time",
            "at any time",
        ),
        (
            "You may cancel your subscription, including all add-ons, at any time with 30 days' notice.",
            "30 days' notice",
            "any_time",
            "at any time",
        ),
    ] {
        let o = notice_from(text, "30", quote, anchor, counts);
        assert_eq!(o.status, Status::Ready, "{text}: {o:?}");
    }
}
