//! Dates added by hand, kept in lastsafeday/added.json.

use crate::check::{Action, Evidence, Outcome, Status};
use crate::dates::{reminders, show};
use anyhow::{Context, Result};
use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Added {
    pub title: String,
    pub date: Date,
}

fn path(folder: &Path) -> PathBuf {
    folder.join("lastsafeday").join("added.json")
}

pub fn load(folder: &Path) -> Result<Vec<Added>> {
    let p = path(folder);
    if !p.exists() {
        return Ok(vec![]);
    }
    let text =
        std::fs::read_to_string(&p).with_context(|| format!("can't read {}", p.display()))?;
    serde_json::from_str(&text).with_context(|| format!("{} is damaged", p.display()))
}

/// Saves a date. The same title again replaces the old date.
pub fn save(folder: &Path, new: Added) -> Result<Vec<Added>> {
    let mut all = load(folder)?;
    all.retain(|a| !a.title.eq_ignore_ascii_case(&new.title));
    all.push(new);
    let p = path(folder);
    std::fs::create_dir_all(p.parent().context("no parent folder")?)?;
    std::fs::write(&p, serde_json::to_string_pretty(&all)?)
        .with_context(|| format!("can't write {}", p.display()))?;
    Ok(all)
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
