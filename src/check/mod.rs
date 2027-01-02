//! Combines verified facts into deadlines and decides READY, CHECK or ANSWER.

mod calculate;
mod group;

use crate::answers::Answer;
use crate::dates::Reminder;
use crate::facts::{Document, FactType, FactsFile};
use crate::output::plain;
use crate::read::Source;
use crate::redact;
use crate::verify::Checked;
use calculate::Calculator;
use jiff::civil::Date;

/// How the note about an answer begins.
pub const USES_ANSWER: &str = "This uses your answer for";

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
    pub about: About,
}

/// What the user can answer a question with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum About {
    Fact(FactType),
    /// The AI asked in its own words, so the fact isn't known.
    AnyFact,
    /// No single fact answers it, such as a missing document.
    Nothing,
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
    /// About an ID document, so its file name may have an ID number.
    pub private: bool,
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
    /// The last day to give notice for `date`, if there is one and it isn't past.
    pub notice_by: Option<Date>,
    pub notes: Vec<String>,
    pub question: Option<Question>,
    /// The fact behind the deadline comes first.
    pub evidence: Vec<Evidence>,
    pub reminders: Vec<Reminder>,
}

pub fn run(
    input: &FactsFile,
    answers: &[Answer],
    read: &dyn Fn(&str) -> Source,
    today: Date,
) -> Vec<Outcome> {
    let docs = &input.documents;
    let checked: Vec<Checked> = docs
        .iter()
        .map(|d| Checked::new(read(&d.file), &d.language))
        .collect();
    results(docs, &checked, answers, today)
}

fn results(
    docs: &[Document],
    checked: &[Checked],
    answers: &[Answer],
    today: Date,
) -> Vec<Outcome> {
    let groups = group::build(docs, checked, answers);
    let mixed: Vec<bool> = (0..groups.len())
        .map(|i| group::mixed_up(&groups, i))
        .collect();
    let private = redact::private(docs);
    let mut out = Vec::new();
    for (i, g) in groups.iter().enumerate() {
        let c = Calculator {
            g,
            docs,
            checked,
            groups: &groups,
            today,
            mixed: mixed[i],
            private: private[g.root],
        };
        out.extend(c.outcomes());
    }
    for (i, d) in docs.iter().enumerate() {
        if !groups.iter().any(|g| g.docs.contains(&i)) {
            out.push(empty(
                d,
                private[i],
                checked[i]
                    .problem
                    .clone()
                    .into_iter()
                    .chain(checked[i].page_notes(&d.file))
                    .collect(),
            ));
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
    /// The last day to act. That isn't always the date of the result: a contract
    /// that you can leave with notice ends later, or has no last day at all.
    pub fn last_day(&self) -> Option<Date> {
        match self.action {
            _ if self.status == Status::Answer => None,
            Action::EndsIfNoticeToday => self.notice_by,
            _ => self.date,
        }
    }

    /// The name of a document for files that people share, such as the calendar.
    pub fn public_name(&self, file: &str) -> String {
        if self.private {
            redact::id_numbers(file)
        } else {
            file.to_string()
        }
    }

    pub fn full_title(&self) -> String {
        match &self.part {
            Some(part) => format!("{} ({part})", self.title),
            None => self.title.clone(),
        }
    }
}

fn empty(d: &Document, private: bool, notes: Vec<String>) -> Outcome {
    let hide = |s: &str| {
        if private {
            redact::id_numbers(s)
        } else {
            s.to_string()
        }
    };
    let text =
        "No deadline was found. Is there an end date, expiry date or notice period?".to_string();
    Outcome {
        id: hide(&d.file),
        file: d.file.clone(),
        private,
        title: plain(&hide(&d.title)),
        part: None,
        other_party: None,
        status: Status::Answer,
        action: Action::Unknown,
        date: None,
        term_end: None,
        notice_by: None,
        notes: notes.iter().map(|n| hide(n)).collect(),
        question: Some(Question {
            text,
            options: vec![],
            about: About::Nothing,
        }),
        evidence: vec![],
        reminders: vec![],
    }
}

/// The original document and id behind each result.
pub fn obligations(input: &FactsFile) -> Vec<(&Document, String)> {
    let docs = &input.documents;
    let groups = group::outline(docs);
    groups.into_iter().map(|g| (&docs[g.root], g.id)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read::Content;

    #[test]
    fn a_document_without_facts_is_not_searched() {
        // A book in the same folder would take seconds.
        let searched = |facts: &str| {
            let text = format!(
                r#"{{"documents": [{{"file": "a.txt", "kind": "contract", "title": "A", "language": "en", "facts": [{facts}]}}]}}"#
            );
            let input: FactsFile = serde_json::from_str(&text).unwrap();
            let source = Source {
                content: Content::Text(vec!["It ends on 1 May 2027.".into()]),
                paged: false,
                scanned: vec![],
                unsure: vec![],
            };
            let checked = [Checked::new(source, "en")];
            let found = results(&input.documents, &checked, &[], crate::demo::TODAY);
            assert_eq!(found.len(), 1);
            checked[0].was_searched()
        };
        assert!(!searched(""));
        assert!(searched(
            r#"{"obligation_id": "a", "type": "end_date", "value": "2027-05-01", "quote": "ends on 1 May 2027"}"#
        ));
    }
}
