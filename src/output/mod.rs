//! Writes the report, calendar and letters, and prints the summary.

pub mod calendar;
pub mod letters;
pub mod report;

use crate::check::{Action, Outcome, Status};
use crate::dates::show;
use anyhow::{Context, Result};
use jiff::civil::Date;
use std::path::{Path, PathBuf};

/// Writes everything to `folder`/lastsafeday and returns that path.
pub fn write_all(folder: &Path, outcomes: &[Outcome], today: Date) -> Result<PathBuf> {
    let out = folder.join("lastsafeday");
    std::fs::create_dir_all(&out).with_context(|| format!("can't create {}", out.display()))?;
    let save = |name: &str, text: String| {
        let path = out.join(name);
        std::fs::write(&path, text).with_context(|| format!("can't write {}", path.display()))
    };
    save("report.html", report::html(outcomes, today)?)?;
    save("deadlines.ics", calendar::ics(outcomes, today))?;
    for (name, text) in letters::letters(outcomes, today) {
        let path = out.join("letters").join(name);
        std::fs::create_dir_all(out.join("letters"))?;
        // Never overwrite a letter the user may have edited.
        if !path.exists() {
            std::fs::write(&path, text)
                .with_context(|| format!("can't write {}", path.display()))?;
        }
    }
    Ok(out)
}

pub fn status_word(s: Status) -> &'static str {
    match s {
        Status::Ready => "READY",
        Status::Check => "CHECK",
        Status::Answer => "ANSWER",
    }
}

/// "cancel by 30 Dec 2026", or the question if there is no usable date.
pub fn headline(o: &Outcome) -> String {
    match (o.status, o.date, &o.question) {
        (Status::Answer, _, Some(q)) if q.options.is_empty() => q.text.clone(),
        (Status::Answer, _, Some(q)) => format!("{} ({})", q.text, q.options.join(" or ")),
        (_, Some(d), _) if o.action == Action::Due => show(d),
        (_, Some(d), _) => format!("{} {}", o.action.label(), show(d)),
        _ => "no date found".into(),
    }
}

pub fn place(file: &str, page: Option<u32>) -> String {
    page.map_or_else(|| file.to_string(), |p| format!("{file}, page {p}"))
}

pub fn summary(outcomes: &[Outcome]) -> String {
    let width = outcomes
        .iter()
        .map(|o| o.full_title().chars().count())
        .max()
        .unwrap_or(0)
        .min(40);
    let mut s = String::new();
    for o in outcomes {
        s += &format!(
            "{:<7} {:<width$}  {}\n",
            status_word(o.status),
            o.full_title(),
            headline(o)
        );
        if let Some(e) = o
            .evidence
            .first()
            .filter(|e| e.confirmed && o.status != Status::Answer)
        {
            s += &format!("        {}: \"{}\"\n", place(&e.file, e.page), e.quote);
        }
        for n in &o.notes {
            s += &format!("        {n}\n");
        }
    }
    // Text from documents must not be able to control the terminal.
    s.chars()
        .filter(|c| *c == '\n' || !c.is_control())
        .collect()
}

/// A safe file name or calendar id.
pub fn slug(s: &str) -> String {
    let s: String = s
        .chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                ' '
            }
        })
        .collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join("-");
    let s: String = s.chars().take(60).collect();
    if s.is_empty() { "deadline".into() } else { s }
}
