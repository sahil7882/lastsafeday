//! Turns the results into the page. Askama escapes everything from a document.

use super::Results;
use super::document::{self, Shown};
use super::question::{self, Form, Given, Kind, Sent};
use super::reading;
use crate::check::{Action, Outcome, Status, USES_ANSWER};
use crate::dates::show;
use crate::output::{place, status_word};
use anyhow::Result;
use askama::Template;
use jiff::civil::Date;

struct Row {
    key: String,
    title: String,
    /// "cancel by", or the question.
    label: String,
    date: String,
    /// From today, for the place on the horizon. None for a question.
    days: Option<i64>,
    status: &'static str,
    selected: bool,
}

struct Group {
    name: &'static str,
    rows: Vec<Row>,
}

struct Detail {
    key: String,
    title: String,
    other_party: Option<String>,
    status: &'static str,
    meaning: &'static str,
    label: String,
    date: String,
    /// There is no last day to act, so the date isn't time that is left.
    lasting: bool,
    /// More than three digits.
    long: bool,
    /// How far away the date is, such as "7" and "days left".
    count: String,
    unit: &'static str,
    form: Option<Form>,
    given: Vec<Given>,
    notes: Vec<String>,
    reminders: Vec<String>,
    /// Whether the program found every fact in the document.
    confirmed: bool,
    facts: Vec<Fact>,
    documents: Vec<Shown>,
}

struct Fact {
    label: &'static str,
    value: String,
    quote: String,
    place: String,
    confirmed: bool,
    /// The number of the mark in the document, if the quote is there.
    mark: Option<usize>,
}

#[derive(Template)]
#[template(path = "app.html")]
struct App<'a> {
    /// The way back to the start of the page's address.
    root: &'a str,
    folder: String,
    /// The words of the link to the page that reads documents.
    reading: String,
    today: String,
    /// False if the documents weren't read yet.
    read: bool,
    problem: Option<&'a str>,
    /// On a small screen, the start shows the list and a result shows its details.
    start: bool,
    groups: Vec<Group>,
    detail: Option<Detail>,
}

/// `failed` is an answer that couldn't be saved, and why.
pub fn page(
    app: &super::App,
    r: &Results,
    key: Option<&str>,
    failed: Option<(&Sent, String)>,
) -> Result<String> {
    let mut groups = [
        ("Needs your answer", vec![]),
        ("Coming up", vec![]),
        ("No last day", vec![]),
        ("Passed", vec![]),
    ];
    let all: Vec<usize> = (0..r.outcomes.len()).collect();
    for i in &all {
        groups[group(r, &r.outcomes[*i])].1.push(*i);
    }
    for (_, g) in &mut groups {
        g.sort_by_key(|i| last_day(&r.outcomes[*i]));
    }
    let first = groups.iter().flat_map(|(_, g)| g).next().copied();
    let selected = key.map_or(first, |k| r.position(k));
    let row = |i: usize| {
        let o = &r.outcomes[i];
        let (label, date) = answer(o);
        Row {
            key: r.key(i),
            title: o.full_title(),
            label,
            date: date.map(show).unwrap_or_default(),
            days: last_day(o).and_then(|d| days(d, r.today)),
            status: status_word(o.status),
            selected: selected == Some(i),
        }
    };
    let groups = groups
        .into_iter()
        .filter(|(_, g)| !g.is_empty())
        .map(|(name, g)| Group {
            name,
            rows: g.into_iter().map(row).collect(),
        });
    Ok(App {
        // The page after a failed answer has a longer address.
        root: match (key, &failed) {
            (None, _) => "",
            (_, None) => "../",
            _ => "../../",
        },
        folder: app.name(),
        reading: reading::link(app, r.facts.as_ref()),
        today: show(r.today),
        read: r.facts.is_some(),
        problem: None,
        start: key.is_none(),
        groups: groups.collect(),
        detail: selected.map(|i| detail(r, i, failed)),
    }
    .render()?)
}

/// The page when the results can't be calculated.
pub fn problem(why: &str) -> Result<String> {
    Ok(App {
        root: "",
        folder: String::new(),
        reading: String::new(),
        today: String::new(),
        read: true,
        problem: Some(why),
        start: true,
        groups: vec![],
        detail: None,
    }
    .render()?)
}

fn group(r: &Results, o: &Outcome) -> usize {
    match last_day(o) {
        _ if o.status == Status::Answer => 0,
        None => 2,
        Some(d) if d < r.today => 3,
        Some(_) => 1,
    }
}

/// The last day to act. That isn't always the date of the result: a contract
/// that you can leave with notice ends later, or has no last day at all.
pub fn last_day(o: &Outcome) -> Option<Date> {
    match o.action {
        _ if o.status == Status::Answer => None,
        Action::EndsIfNoticeToday => o.notice_by,
        _ => o.date,
    }
}

/// What the result says, as a label and a date. A question has no date.
pub fn answer(o: &Outcome) -> (String, Option<Date>) {
    match (o.status, last_day(o), &o.question) {
        (Status::Answer, _, Some(q)) => (q.text.clone(), None),
        (_, day @ Some(_), _) if o.action == Action::EndsIfNoticeToday => {
            ("Give notice by".into(), day)
        }
        (_, day @ Some(_), _) => (capital(o.action.label()), day),
        (_, None, _) if o.date.is_some() => ("If you give notice today, it ends".into(), o.date),
        _ => ("No date found".into(), None),
    }
}

pub fn days(date: Date, today: Date) -> Option<i64> {
    Some(i64::from(today.until(date).ok()?.get_days()))
}

/// "Wed 30 Dec 2026": people plan by the day of the week.
fn weekday(d: Date) -> String {
    format!("{} {}", d.strftime("%a"), show(d))
}

fn capital(s: &str) -> String {
    let mut chars = s.chars();
    let first: String = chars
        .next()
        .into_iter()
        .flat_map(char::to_uppercase)
        .collect();
    format!("{first}{}", chars.as_str())
}

fn detail(r: &Results, i: usize, failed: Option<(&Sent, String)>) -> Detail {
    let o = &r.outcomes[i];
    let documents = document::show(r, o);
    let marked = |n: usize| {
        let parts = documents
            .iter()
            .flat_map(|d| &d.pages)
            .flat_map(|p| &p.parts);
        parts.into_iter().any(|p| p.quotes.contains(&n))
    };
    // What a question is about comes first, and then the order of the calculation.
    let main = document::main_fact(o);
    let mut order: Vec<usize> = (0..o.evidence.len()).collect();
    order.sort_by_key(|n| *n != main);
    let facts = order
        .into_iter()
        .map(|n| (n, &o.evidence[n]))
        .map(|(n, e)| Fact {
            label: e.label,
            value: e.value.clone(),
            // An answer has no quote, only its value.
            quote: if e.quote == e.value {
                String::new()
            } else {
                e.quote.clone()
            },
            place: place(&e.file, e.page),
            confirmed: e.confirmed,
            mark: marked(n).then_some(n),
        });
    let facts = facts.collect();
    let (label, date) = answer(o);
    let count = date.and_then(|d| days(d, r.today));
    Detail {
        key: r.key(i),
        title: o.full_title(),
        other_party: o.other_party.clone(),
        status: status_word(o.status),
        meaning: match o.status {
            Status::Ready if o.action == Action::Due => "You added this date yourself",
            Status::Ready => "Confirmed by the document's own words",
            Status::Check => "Compare it with the original before you rely on it",
            Status::Answer => "Only you can settle this",
        },
        label,
        date: date.map(weekday).unwrap_or_default(),
        lasting: last_day(o).is_none(),
        long: count.is_some_and(|d| d.abs() > 999),
        count: count.map_or_else(String::new, |d| d.abs().to_string()),
        unit: match count {
            _ if last_day(o).is_none() => "days until it ends",
            Some(1) => "day left",
            Some(-1) => "day ago",
            Some(d) if d < 0 => "days ago",
            _ => "days left",
        },
        form: question::form(r, o, failed),
        given: question::given(r, o),
        // The page shows the answers themselves, with a way to change them.
        notes: o
            .notes
            .iter()
            .filter(|n| !n.starts_with(USES_ANSWER))
            .cloned()
            .collect(),
        reminders: o
            .reminders
            .iter()
            .map(|x| {
                if x.act_now {
                    "Act now".into()
                } else {
                    show(x.on)
                }
            })
            .collect(),
        confirmed: o.evidence.iter().all(|e| e.confirmed),
        facts,
        documents,
    }
}
