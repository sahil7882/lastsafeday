//! Dates added by hand, kept in lastsafeday/added.json.

use crate::check::{Action, Evidence, Outcome, Status};
use crate::dates::{reminders, show};
use crate::lang::is_passport;
use crate::{redact, store};
use anyhow::{Result, ensure};
use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use std::path::Path;

const FILE: &str = "added.json";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Added {
    pub title: String,
    pub date: Date,
}

/// The longest name, in characters.
pub const LONGEST: usize = 100;

impl Added {
    /// The name goes into the report and the calendar file, so it can't have an ID
    /// number.
    pub fn new(title: &str, date: Date) -> Result<Self> {
        let words = title.split(|c: char| c.is_whitespace() || c.is_control());
        let words: Vec<&str> = words.filter(|w| !w.is_empty()).collect();
        let title = words.join(" ");
        ensure!(!title.is_empty(), "Type a name, such as Passport.");
        ensure!(title.chars().count() <= LONGEST, "Use a shorter name.");
        ensure!(
            redact::id_numbers(&title) == title,
            "Leave out the long number, because the report and the calendar file show this name."
        );
        Ok(Self { title, date })
    }

    fn is(&self, title: &str) -> bool {
        self.title.eq_ignore_ascii_case(title)
    }
}

pub fn load(folder: &Path) -> Result<Vec<Added>> {
    store::load(folder, FILE)
}

/// Saves a date. The same title again replaces the old date.
pub fn save(folder: &Path, new: Added) -> Result<()> {
    let mut all = load(folder)?;
    all.retain(|a| !a.is(&new.title));
    all.push(new);
    store::save(folder, FILE, &all)
}

/// Saves a new date, or one in place of `old`. Never replaces another one.
pub fn put(folder: &Path, old: &str, new: Added) -> Result<()> {
    let mut all = load(folder)?;
    all.retain(|a| !a.is(old));
    if let Some(same) = all.iter().find(|a| a.is(&new.title)) {
        anyhow::bail!(
            "You already have a reminder with this name: {}. Add a word that tells them apart, such as whose it is.",
            show(same.date)
        );
    }
    all.push(new);
    store::save(folder, FILE, &all)
}

pub fn remove(folder: &Path, title: &str) -> Result<()> {
    let mut all = load(folder)?;
    all.retain(|a| !a.is(title));
    store::save(folder, FILE, &all)
}

pub fn outcome(a: &Added, today: Date) -> Outcome {
    Outcome {
        id: a.title.clone(),
        file: "added by you".into(),
        private: false,
        title: a.title.clone(),
        part: None,
        other_party: None,
        status: Status::Ready,
        action: Action::Due,
        date: Some(a.date),
        term_end: None,
        notice_by: None,
        notes: if a.date < today {
            vec!["This date has passed.".into()]
        } else {
            vec![]
        },
        question: None,
        evidence: vec![Evidence {
            label: "date",
            value: show(a.date),
            quote: a.title.clone(),
            file: "added by you".into(),
            page: None,
            confirmed: true,
        }],
        reminders: reminders(a.date, today, is_passport(&a.title)),
    }
}
