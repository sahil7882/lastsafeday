//! Dates that the user adds by hand: the form, and saving, changing and removing.

use super::theme::Chosen;
use super::view::{Top, top};
use super::{App, page};
use crate::added::{self, Added};
use crate::check::{Action, Outcome};
use anyhow::{Context, Result, ensure};
use askama::Template;
use axum::Form;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect, Response};
use jiff::civil::Date;
use serde::Deserialize;
use std::sync::Arc;

/// Later dates are typing mistakes. The calendar ends here, too.
const LAST: Date = Date::constant(2300, 12, 31);

/// What the fields have, or had when the user sent them.
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Fields {
    /// The name of the date that this one replaces. Empty for a new one.
    pub old: String,
    pub title: String,
    pub date: String,
}

pub struct Entry {
    pub fields: Fields,
    pub first: Date,
    pub last: Date,
    pub longest: usize,
}

#[derive(Template)]
#[template(path = "add.html")]
struct AddPage {
    top: Top,
    entry: Entry,
    problem: String,
}

fn entry(fields: Fields, today: Date) -> Entry {
    Entry {
        fields,
        first: today,
        last: LAST,
        longest: added::LONGEST,
    }
}

/// The fields to change this result, if the user added it.
pub fn change(o: &Outcome, today: Date) -> Option<Entry> {
    let date = o.date.filter(|_| o.action == Action::Due)?;
    let fields = Fields {
        old: o.title.clone(),
        title: o.title.clone(),
        date: date.to_string(),
    };
    Some(entry(fields, today))
}

fn form(app: &App, look: Chosen, fields: Fields, problem: String) -> Result<String> {
    let r = app.results()?;
    let html = AddPage {
        top: Top {
            here: "",
            ..top(app, look, &r, "")
        },
        entry: entry(fields, r.today),
        problem,
    };
    Ok(html.render()?)
}

pub async fn show(State(app): State<Arc<App>>, look: Chosen) -> Response {
    page(look, form(&app, look, Fields::default(), String::new()))
}

fn save(app: &App, sent: &Fields) -> Result<String> {
    let date: Option<Date> = sent.date.parse().ok();
    let mut new = Added::new(&sent.title, date.unwrap_or_default())?;
    new.date = date.context("Choose a date.")?;
    ensure!(new.date >= (app.today)(), "This date has passed.");
    ensure!(new.date <= LAST, "This date is too far away.");
    let title = new.title.clone();
    added::put(&app.folder(), &sent.old, new)?;
    Ok(title)
}

pub async fn add(State(app): State<Arc<App>>, look: Chosen, Form(sent): Form<Fields>) -> Response {
    let title = match save(&app, &sent) {
        Ok(title) => title,
        Err(e) => {
            let html = form(&app, look, sent, format!("{e:#}"));
            return (StatusCode::UNPROCESSABLE_ENTITY, page(look, html)).into_response();
        }
    };
    match app.refresh() {
        Ok(r) => {
            let mine = |o: &Outcome| o.action == Action::Due && o.title == title;
            let i = r.outcomes.iter().position(mine);
            let to = i.map_or_else(|| "./".into(), |i| format!("result/{}", r.key(i)));
            Redirect::to(&to).into_response()
        }
        Err(e) => page(look, Err(e)),
    }
}

pub async fn remove(
    State(app): State<Arc<App>>,
    look: Chosen,
    Form(sent): Form<Fields>,
) -> Response {
    match added::remove(&app.folder(), &sent.title).and_then(|()| app.refresh()) {
        Ok(_) => Redirect::to("./").into_response(),
        Err(e) => page(look, Err(e)),
    }
}
