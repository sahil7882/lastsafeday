//! The HTML report. Askama escapes everything that comes from a document.

use super::{headline, place, status_word};
use crate::check::{Outcome, Status};
use crate::dates::show;
use anyhow::Result;
use askama::Template;
use jiff::civil::Date;

struct Card {
    status: &'static str,
    title: String,
    headline: String,
    days: String,
    notes: Vec<String>,
    evidence: Vec<Row>,
    reminders: Vec<String>,
}

struct Row {
    label: &'static str,
    value: String,
    quote: String,
    place: String,
    confirmed: bool,
}

#[derive(Template)]
#[template(path = "report.html")]
struct Page {
    today: String,
    cards: Vec<Card>,
}

fn days_left(o: &Outcome, today: Date) -> String {
    let Some(d) = o.date.filter(|_| o.status != Status::Answer) else {
        return String::new();
    };
    match today.duration_until(d).as_hours() / 24 {
        0 => "today".into(),
        1 => "tomorrow".into(),
        n if n > 0 => format!("in {n} days"),
        -1 => "yesterday".into(),
        n => format!("{} days ago", -n),
    }
}

pub fn html(outcomes: &[Outcome], today: Date) -> Result<String> {
    let cards = outcomes
        .iter()
        .map(|o| Card {
            status: status_word(o.status),
            title: o.full_title(),
            headline: headline(o),
            days: days_left(o, today),
            notes: o.notes.clone(),
            evidence: o
                .evidence
                .iter()
                .map(|e| Row {
                    label: e.label,
                    value: e.value.clone(),
                    quote: e.quote.clone(),
                    place: place(&o.public_name(&e.file), e.page),
                    confirmed: e.confirmed,
                })
                .collect(),
            reminders: o
                .reminders
                .iter()
                .map(|r| {
                    if r.act_now {
                        "Act now".to_string()
                    } else {
                        show(r.on)
                    }
                })
                .collect(),
        })
        .collect();
    Ok(Page {
        today: show(today),
        cards,
    }
    .render()?)
}
