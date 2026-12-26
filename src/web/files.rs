//! The files to take from the page: the calendar and the draft letters. They are
//! made from the results when they are asked for, so they are never out of date.

use super::view::{answer, weekday};
use super::{App, Results, not_found};
use crate::check::{Action, Outcome, Status};
use crate::output::{calendar, letters};
use axum::extract::{Path, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use jiff::civil::Date;
use std::sync::Arc;

/// What the card on the start page says.
pub struct Files {
    /// How many deadlines the calendar file has, without the reminders.
    pub deadlines: usize,
    pub missing: Vec<Missing>,
    pub letters: Vec<Letter>,
}

/// A result that isn't in the calendar file.
pub struct Missing {
    pub title: String,
    pub why: String,
}

pub struct Letter {
    pub key: String,
    pub title: String,
    /// The name for the file.
    pub name: String,
    /// "Cancel by Wed 30 Dec 2026"
    pub when: String,
}

pub fn list(r: &Results) -> Files {
    let deadline = |o: &Outcome| calendar::deadline(o, r.today);
    let mut missing: Vec<&Outcome> = r.outcomes.iter().collect();
    missing.retain(|o| deadline(o).is_none());
    let mut all: Vec<usize> = (0..r.outcomes.len()).collect();
    all.sort_by_key(|i| answer(&r.outcomes[*i]).1);
    Files {
        deadlines: r.outcomes.len() - missing.len(),
        missing: missing
            .into_iter()
            .map(|o| Missing {
                title: o.full_title(),
                why: why(o, r.today),
            })
            .collect(),
        letters: all.into_iter().filter_map(|i| letter(r, i)).collect(),
    }
}

fn why(o: &Outcome, today: Date) -> String {
    match o.action {
        _ if o.status == Status::Answer => "needs your answer".into(),
        Action::EndsIfNoticeToday => {
            let next = o.notice_by.filter(|d| *d >= today);
            let next = next.map(|d| format!(". The next one is {}", weekday(d)));
            format!("has no fixed last day{}", next.unwrap_or_default())
        }
        _ if o.date.is_none() => "has no date".into(),
        _ => "has passed".into(),
    }
}

pub fn letter(r: &Results, i: usize) -> Option<Letter> {
    let o = &r.outcomes[i];
    let (name, _) = letters::letter(o, r.today)?;
    let (label, date) = answer(o);
    Some(Letter {
        key: r.key(i),
        title: o.full_title(),
        name,
        when: format!("{label} {}", weekday(date?)),
    })
}

pub async fn get_calendar(State(app): State<Arc<App>>) -> Response {
    app.results().map_or_else(
        |_| not_found(),
        |r| download("text/calendar", calendar::ics(&r.outcomes, r.today)),
    )
}

pub async fn get_letter(State(app): State<Arc<App>>, Path(key): Path<String>) -> Response {
    let text = app.results().ok().and_then(|r| {
        let o = &r.outcomes[r.position(&key)?];
        Some(letters::letter(o, r.today)?.1)
    });
    text.map_or_else(not_found, |t| download("text/plain", t))
}

/// The link has the name for the file. A name here would have to be plain ASCII.
fn download(kind: &str, text: String) -> Response {
    let headers = [
        (header::CONTENT_TYPE, format!("{kind}; charset=utf-8")),
        (header::CONTENT_DISPOSITION, "attachment".into()),
    ];
    (headers, text).into_response()
}
