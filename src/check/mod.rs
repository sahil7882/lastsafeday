//! Combines verified facts into deadlines and decides READY, CHECK or ANSWER.

mod calculate;
mod group;

use crate::dates::Reminder;
use crate::facts::{Document, FactsFile, Kind};
use crate::read::Source;
use crate::redact;
use crate::verify::Checked;
use calculate::Calculator;
use jiff::civil::Date;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    Ready,
    Check,
    Answer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    CancelBy,
    Ends,
    Expires,
    TrialEnds,
    EndsIfNoticeToday,
    /// Added by hand.
    Due,
    Unknown,
}

impl Action {
    pub fn label(self) -> &'static str {
        match self {
            Action::CancelBy => "cancel by",
            Action::Ends => "ends",
            Action::Expires => "expires",
            Action::TrialEnds => "trial ends",
            Action::EndsIfNoticeToday => "if you give notice today, ends on",
            Action::Due => "date",
            Action::Unknown => "",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Question {
    pub text: String,
    pub options: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Evidence {
    pub label: &'static str,
    pub value: String,
    pub quote: String,
    pub file: String,
    pub page: Option<u32>,
    pub confirmed: bool,
}

#[derive(Debug, Clone)]
pub struct Outcome {
    pub id: String,
    pub file: String,
    pub title: String,
    /// Tells apart results with the same title, such as two contracts in one document.
    pub part: Option<String>,
    /// Only set if the name is in the document.
    pub other_party: Option<String>,
    pub status: Status,
    pub action: Action,
    pub date: Option<Date>,
    /// The end of the term that a "cancel by" date belongs to.
    pub term_end: Option<Date>,
    pub notes: Vec<String>,
    pub question: Option<Question>,
    /// The fact behind the deadline comes first.
    pub evidence: Vec<Evidence>,
    pub reminders: Vec<Reminder>,
}

pub fn run(input: &FactsFile, read: &dyn Fn(&str) -> Source, today: Date) -> Vec<Outcome> {
    let docs = &input.documents;
    let checked: Vec<Checked> = docs
        .iter()
        .map(|d| Checked::new(read(&d.file), &d.language))
        .collect();
    let groups = group::build(docs, &checked);
    let mixed: Vec<bool> = (0..groups.len())
        .map(|i| group::mixed_up(&groups, i))
        .collect();
    let mut out = Vec::new();
    for (i, g) in groups.iter().enumerate() {
        let c = Calculator {
            g,
            docs,
            checked: &checked,
            groups: &groups,
            today,
            mixed: mixed[i],
        };
        out.extend(c.outcomes());
    }
    for (i, d) in docs.iter().enumerate() {
        if !groups.iter().any(|g| g.docs.contains(&i)) {
            out.push(empty(d, checked[i].problem.clone()));
        }
    }
    name_parts(&mut out);
    out.sort_by_key(|o| (o.date.is_none(), o.date));
    out
}

fn name_parts(out: &mut [Outcome]) {
    let names: Vec<(String, String)> = out
        .iter()
        .map(|o| (o.title.clone(), o.id.clone()))
        .collect();
    for o in out {
        if names.iter().any(|(t, id)| *t == o.title && *id != o.id) {
            o.part = Some(o.id.replace(['-', '_'], " "));
        }
    }
}

impl Outcome {
    pub fn full_title(&self) -> String {
        match &self.part {
            Some(part) => format!("{} ({part})", self.title),
            None => self.title.clone(),
        }
    }
}

fn empty(d: &Document, problem: Option<String>) -> Outcome {
    let text =
        "No deadline was found. Is there an end date, expiry date or notice period?".to_string();
    Outcome {
        id: d.file.clone(),
        file: d.file.clone(),
        title: clean_title(d),
        part: None,
        other_party: None,
        status: Status::Answer,
        action: Action::Unknown,
        date: None,
        term_end: None,
        notes: problem.into_iter().collect(),
        question: Some(Question {
            text,
            options: vec![],
        }),
        evidence: vec![],
        reminders: vec![],
    }
}

fn clean_title(d: &Document) -> String {
    if d.kind == Kind::Id {
        redact::id_numbers(&d.title)
    } else {
        d.title.clone()
    }
}
