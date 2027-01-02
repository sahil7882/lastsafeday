//! Turns the results into pages. Askama escapes everything from a document.

use super::by_hand::{self, Entry};
use super::calendar::{self, Calendar};
use super::document::{self, Shown};
use super::files::{self, Files, Letter};
use super::question::{self, Form, Given, Kind, Sent};
use super::theme::Chosen;
use super::{App, Results, reading};
use crate::check::{Action, Outcome, Status, USES_ANSWER};
use crate::dates::show;
use crate::output::place;
use anyhow::Result;
use askama::Template;
use jiff::civil::Date;

/// What every page has at its top.
#[derive(Default)]
pub struct Top {
    /// The way back to the start of the page's address.
    pub root: &'static str,
    /// "light", "dark", or empty for the system's mode.
    pub theme: &'static str,
    pub folder: String,
    pub today: String,
    /// What there is to do with the documents, such as "1 new document". Or empty.
    pub reading: String,
    /// The same for the menu, such as "1".
    pub badge: String,
    /// The chosen part of the menu.
    pub here: &'static str,
}

/// One deadline in the list.
struct Row {
    key: String,
    title: String,
    /// "Cancel by", or the question.
    label: String,
    date: String,
    /// The date as on a calendar sheet. Empty for a question.
    month: String,
    day: String,
    /// Only if it isn't this year.
    year: String,
    /// "7 days", or empty.
    distance: String,
    /// From today, for the place on the horizon. None for a question.
    days: Option<i64>,
    status: &'static str,
    chosen: bool,
}

struct Group {
    name: &'static str,
    rows: Vec<Row>,
}

/// The dark card: one deadline, and the time that is left.
struct Hero {
    key: String,
    title: String,
    status: &'static str,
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
#[template(path = "home.html")]
struct Home {
    top: Top,
    hero: Option<Hero>,
    /// What to do in the next 30 days, beside the calendar.
    soon: Vec<Group>,
    /// Everything else, below both.
    later: Vec<Group>,
    /// How the parts are arranged, so that no large gap is left.
    layout: &'static str,
    calendar: Calendar,
}

#[derive(Template)]
#[template(path = "files.html")]
struct FilesPage {
    top: Top,
    files: Files,
}

#[derive(Template)]
#[template(path = "result.html")]
struct ResultPage {
    top: Top,
    hero: Hero,
    /// For the horizon and the arrow keys.
    groups: Vec<Group>,
    earlier: Option<String>,
    later: Option<String>,
    status: &'static str,
    meaning: &'static str,
    other_party: Option<String>,
    given: Vec<Given>,
    notes: Vec<String>,
    reminders: Vec<String>,
    letter: Option<Letter>,
    /// The fields to change it, if the user added this date.
    entry: Option<Entry>,
    /// Whether the program found every fact in the document.
    confirmed: bool,
    facts: Vec<Fact>,
    documents: Vec<Shown>,
}

#[derive(Template)]
#[template(path = "message.html")]
struct Message<'a> {
    top: Top,
    problem: Option<&'a str>,
    /// False if the documents weren't read yet.
    read: bool,
    /// Where Ollama runs, if documents are sent to another computer for it.
    elsewhere: Option<String>,
}

pub fn elsewhere(app: &App) -> Option<String> {
    (!app.ollama.is_here()).then(|| app.ollama.to_string())
}

/// The page's own words. READY, CHECK and ANSWER are for the terminal.
fn word(s: Status) -> &'static str {
    match s {
        Status::Ready => "Confirmed",
        Status::Check => "Check this date",
        Status::Answer => "Your answer is needed",
    }
}

fn class(s: Status) -> &'static str {
    match s {
        Status::Ready => "confirmed",
        Status::Check => "check",
        Status::Answer => "question",
    }
}

pub fn top(app: &App, look: Chosen, r: &Results, root: &'static str) -> Top {
    let (reading, badge) = reading::link(app, r.facts.as_ref());
    Top {
        root,
        theme: look.name(),
        folder: app.name(),
        today: weekday(r.today),
        reading,
        badge,
        here: "overview",
    }
}

/// For a page that also works if the results can't be shown.
pub fn menu(app: &App, look: Chosen, here: &'static str) -> Top {
    let r = app.results().ok();
    let (reading, badge) = reading::link(app, r.as_ref().and_then(|r| r.facts.as_ref()));
    Top {
        theme: look.name(),
        folder: app.name(),
        today: weekday((app.today)()),
        reading,
        badge,
        here,
        ..Top::default()
    }
}

/// The start: what comes next, the calendar and everything there is to do.
pub fn home(app: &App, look: Chosen, r: &Results, month: Option<&str>) -> Result<String> {
    let top = top(app, look, r, "");
    if r.outcomes.is_empty() {
        let read = r.facts.is_some();
        return Ok(Message {
            top,
            problem: None,
            read,
            elsewhere: elsewhere(app),
        }
        .render()?);
    }
    let sorted = sorted(r);
    // The next day to act, or a question if there is none.
    let next = sorted[NEXT..NEXT + 3].iter().flatten().next();
    let next = next.or(sorted.iter().flatten().next()).copied();
    let (soon, later) = groups(r, sorted, next)
        .into_iter()
        .partition::<Vec<_>, _>(|g| GROUPS[..LATER].contains(&g.name));
    let rows = |all: &[Group]| all.iter().map(|g| g.rows.len()).sum();
    let layout = layout(rows(&soon), rows(&later));
    Ok(Home {
        top,
        hero: next.map(|i| hero(r, i, None)),
        soon,
        later,
        layout,
        calendar: calendar::build(r, month),
    }
    .render()?)
}

/// The calendar file and the letters.
pub fn files(app: &App, look: Chosen, r: &Results) -> Result<String> {
    let top = Top {
        here: "files",
        ..top(app, look, r, "")
    };
    let files = files::list(r);
    Ok(FilesPage { top, files }.render()?)
}

/// Chooses the arrangement that leaves the smaller gap, from about how tall the
/// parts are. Below the calendar, the later ones stand in two columns.
fn layout(soon: usize, later: usize) -> &'static str {
    const CALENDAR: usize = 750;
    const ROW: usize = 78;
    let tall = soon * ROW;
    let across = CALENDAR.abs_diff(tall);
    let below = (CALENDAR + later * ROW / 2).abs_diff(tall);
    match soon {
        0 => "alone",
        _ if below < across => "crowded",
        _ => "even",
    }
}

/// `failed` is an answer that couldn't be saved, and why.
pub fn result(
    app: &App,
    look: Chosen,
    r: &Results,
    i: usize,
    failed: Option<(&Sent, String)>,
) -> Result<String> {
    let o = &r.outcomes[i];
    let documents = document::show(r, o);
    let marked = |n: usize| {
        let pages = documents.iter().flat_map(|d| &d.pages);
        let mut parts = pages.flat_map(|p| &p.parts);
        parts.any(|p| p.quotes.contains(&n))
    };
    // What a question is about comes first, and then the order of the calculation.
    let main = document::main_fact(o);
    let mut order: Vec<usize> = match o.action {
        // Nothing but what the user typed.
        Action::Due => vec![],
        _ => (0..o.evidence.len()).collect(),
    };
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
    let sorted = sorted(r);
    let line: Vec<usize> = sorted.iter().flatten().copied().collect();
    let at = line.iter().position(|x| *x == i).unwrap_or(0);
    let neighbour = |n: Option<usize>| n.and_then(|n| line.get(n)).map(|x| r.key(*x));
    Ok(ResultPage {
        // The page after a failed answer has a longer address.
        top: top(
            app,
            look,
            r,
            if failed.is_some() { "../../" } else { "../" },
        ),
        hero: hero(r, i, failed),
        groups: groups(r, sorted, Some(i)),
        earlier: neighbour(at.checked_sub(1)),
        later: neighbour(Some(at + 1)),
        status: match o.action {
            Action::Due => "Added by you",
            _ => word(o.status),
        },
        meaning: match o.status {
            _ if o.action == Action::Due => "There is no document to check this date against.",
            Status::Ready => "The document's own words confirm this date.",
            Status::Check => "Compare this date with the original before you rely on it.",
            Status::Answer => "The document doesn't settle this. Only you can.",
        },
        other_party: o.other_party.clone(),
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
            .map(|x| if x.act_now { "now".into() } else { show(x.on) })
            .collect(),
        letter: files::letter(r, i),
        entry: by_hand::change(o, r.today),
        confirmed: o.evidence.iter().all(|e| e.confirmed),
        facts,
        documents,
    }
    .render()?)
}

#[derive(Template)]
#[template(path = "start.html")]
struct Start {
    top: Top,
}

/// The page until the results are there.
pub fn start(look: Chosen) -> Result<String> {
    let top = Top {
        theme: look.name(),
        ..Top::default()
    };
    Ok(Start { top }.render()?)
}

/// The page when the results can't be calculated.
pub fn problem(look: Chosen, why: &str) -> Result<String> {
    let top = Top {
        theme: look.name(),
        ..Top::default()
    };
    Ok(Message {
        top,
        problem: Some(why),
        read: true,
        elsewhere: None,
    }
    .render()?)
}

const GROUPS: [&str; 6] = [
    "Needs your answer",
    "Next 7 days",
    "Next 30 days",
    "Later",
    "No last day",
    "Passed",
];
/// The first group with days that are still to come.
const NEXT: usize = 1;
/// The first group that isn't urgent.
const LATER: usize = 3;

/// The results in their groups, soonest first.
fn sorted(r: &Results) -> [Vec<usize>; GROUPS.len()] {
    let mut all: [Vec<usize>; GROUPS.len()] = Default::default();
    for (i, o) in r.outcomes.iter().enumerate() {
        let left = o.last_day().and_then(|d| days(d, r.today));
        let group = match left {
            _ if o.status == Status::Answer => 0,
            None => 4,
            Some(n) if n < 0 => 5,
            Some(0..=7) => 1,
            Some(8..=30) => 2,
            Some(_) => 3,
        };
        all[group].push(i);
    }
    for g in &mut all {
        g.sort_by_key(|i| r.outcomes[*i].last_day());
    }
    all
}

fn groups(r: &Results, sorted: [Vec<usize>; GROUPS.len()], chosen: Option<usize>) -> Vec<Group> {
    let all = GROUPS.into_iter().zip(sorted);
    all.filter(|(_, g)| !g.is_empty())
        .map(|(name, g)| Group {
            name,
            rows: g.into_iter().map(|i| row(r, i, chosen)).collect(),
        })
        .collect()
}

fn row(r: &Results, i: usize, chosen: Option<usize>) -> Row {
    let o = &r.outcomes[i];
    let (label, date) = answer(o);
    let part = |format: &str| date.map_or_else(String::new, |d| d.strftime(format).to_string());
    let left = o.last_day().and_then(|d| days(d, r.today));
    Row {
        key: r.key(i),
        title: o.full_title(),
        label,
        date: part("%-d %b %Y"),
        month: part("%b"),
        day: part("%-d"),
        year: match date {
            Some(d) if d.year() != r.today.year() => d.year().to_string(),
            _ => String::new(),
        },
        distance: match left {
            None => String::new(),
            Some(0) => "today".into(),
            Some(1) => "tomorrow".into(),
            Some(-1) => "yesterday".into(),
            Some(n) if n < 0 => format!("{} days ago", -n),
            Some(n) => format!("{n} days"),
        },
        days: left,
        status: class(o.status),
        chosen: chosen == Some(i),
    }
}

fn hero(r: &Results, i: usize, failed: Option<(&Sent, String)>) -> Hero {
    let o = &r.outcomes[i];
    let (label, date) = answer(o);
    let count = date.and_then(|d| days(d, r.today));
    Hero {
        key: r.key(i),
        title: o.full_title(),
        status: class(o.status),
        label,
        date: date.map(weekday).unwrap_or_default(),
        lasting: o.last_day().is_none(),
        long: count.is_some_and(|d| d.abs() > 999),
        count: count.map_or_else(String::new, |d| d.abs().to_string()),
        unit: match count {
            _ if o.last_day().is_none() => "days until it ends",
            Some(1) => "day left",
            Some(-1) => "day ago",
            Some(d) if d < 0 => "days ago",
            _ => "days left",
        },
        form: question::form(r, o, failed),
    }
}

/// What the result says, as a label and a date. A question has no date.
pub fn answer(o: &Outcome) -> (String, Option<Date>) {
    match (o.status, o.last_day(), &o.question) {
        (Status::Answer, _, Some(q)) => (q.text.clone(), None),
        (_, day @ Some(_), _) if o.action == Action::EndsIfNoticeToday => {
            ("Give notice by".into(), day)
        }
        (_, day @ Some(_), _) if o.action == Action::Due => ("Last day".into(), day),
        (_, day @ Some(_), _) => (capital(o.action.label()), day),
        (_, None, _) if o.date.is_some() => ("If you give notice today, it ends".into(), o.date),
        _ => ("No date found".into(), None),
    }
}

pub fn days(date: Date, today: Date) -> Option<i64> {
    Some(i64::from(today.until(date).ok()?.get_days()))
}

/// "Wed 30 Dec 2026": people plan by the day of the week.
pub fn weekday(d: Date) -> String {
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
