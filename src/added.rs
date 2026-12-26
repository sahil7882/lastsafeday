//! Dates added by hand, kept in lastsafeday/added.json.

use crate::check::{Action, Evidence, Outcome, Status};
use crate::dates::{reminders, show};
use crate::store;
use anyhow::Result;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use std::path::Path;

const FILE: &str = "added.json";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Added {
    pub title: String,
    pub date: Date,
}

pub fn load(folder: &Path) -> Result<Vec<Added>> {
    store::load(folder, FILE)
}

/// Saves a date. The same title again replaces the old date.
pub fn save(folder: &Path, new: Added) -> Result<()> {
    let mut all = load(folder)?;
    all.retain(|a| !a.title.eq_ignore_ascii_case(&new.title));
    all.push(new);
    store::save(folder, FILE, &all)
}

pub fn outcome(a: &Added, today: Date) -> Outcome {
    Outcome {
        id: a.title.clone(),
        file: "added by you".into(),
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
        reminders: reminders(a.date, today, a.title.to_lowercase().contains("passport")),
    }
}
