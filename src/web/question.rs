//! Answering a question in the page: the form, and what an answer leads to.
//!
//! An answer never makes a result READY. That rule is in `check`, not here.

use super::Results;
use super::view::{self, days};
use crate::answers::{self, Answer};
use crate::check::{About, Action, Outcome, Status};
use crate::dates::{Anchor, show};
use crate::facts::{Document, FactType, FactsFile};
use crate::folder;
use anyhow::{Context, Result, ensure};
use jiff::civil::Date;
use serde::Deserialize;

/// The facts that change a date, for a question that isn't about a known one.
const FACTS: [FactType; 10] = [
    FactType::EndDate,
    FactType::ExpiryDate,
    FactType::StartDate,
    FactType::PurchaseDate,
    FactType::TrialEnd,
    FactType::Duration,
    FactType::NoticePeriod,
    FactType::NoticeAnchor,
    FactType::AutoRenews,
    FactType::RenewalLength,
];

pub struct Form {
    pub kind: Kind,
    /// The name of the fact. If the user has to choose it, the last choice.
    pub fact: String,
    pub choices: Vec<Choice>,
    pub facts: Vec<(String, &'static str)>,
    /// Why the last answer couldn't be used, and what it was.
    pub problem: String,
    pub typed: String,
    pub unit: String,
}

#[derive(PartialEq)]
pub enum Kind {
    /// Only buttons.
    Choices,
    Date,
    Period,
    AnyFact,
    /// No single fact answers it.
    Nothing,
}

pub struct Choice {
    pub value: String,
    pub text: String,
    /// What the result would be, such as "Cancel by 3 Mar 2028".
    pub then: String,
    pub days: Option<i64>,
}

/// An answer that the user gave.
pub struct Given {
    pub fact: String,
    pub label: &'static str,
    pub value: String,
}

#[derive(Debug, Deserialize)]
pub struct Sent {
    #[serde(default)]
    pub fact: String,
    #[serde(default)]
    pub value: String,
    /// Only for a period.
    #[serde(default)]
    pub unit: String,
}

impl Sent {
    fn typed(&self) -> String {
        format!("{} {}", self.value, self.unit).trim().to_string()
    }
}

/// The name of a fact in the facts format.
fn name(t: FactType) -> String {
    let value = serde_json::to_value(t).unwrap_or_default();
    value.as_str().unwrap_or_default().to_string()
}

pub fn form(r: &Results, o: &Outcome, failed: Option<(&Sent, String)>) -> Option<Form> {
    let q = o.question.as_ref().filter(|_| o.status == Status::Answer)?;
    let choice = |t: FactType, value: String, text: String| {
        let answer = Answer::new(o.file.clone(), o.id.clone(), t, &value).ok();
        let (then, days) = answer.map_or_else(Default::default, |a| consequence(r, o, a));
        Choice {
            value,
            text,
            then,
            days,
        }
    };
    let (kind, fact, choices) = match q.about {
        About::Fact(t) => match t {
            FactType::NoticeAnchor => {
                let all = [
                    (Anchor::EndOfTerm, "End of the term"),
                    (Anchor::EndOfMonth, "End of a month"),
                    (Anchor::EndOfQuarter, "End of a quarter"),
                    (Anchor::EndOfYear, "End of a year"),
                    (Anchor::AnyTime, "Any time"),
                ];
                let all = all.map(|(a, text)| choice(t, a.name().into(), text.into()));
                (Kind::Choices, name(t), all.into())
            }
            FactType::AutoRenews => {
                let all = [("yes", "It renews"), ("no", "It doesn't renew")];
                let all = all.map(|(v, text)| choice(t, v.into(), text.into()));
                (Kind::Choices, name(t), all.into())
            }
            FactType::Duration | FactType::NoticePeriod | FactType::RenewalLength => {
                (Kind::Period, name(t), vec![])
            }
            _ => {
                let dates = q.options.iter().filter_map(|text| {
                    let date = Date::strptime("%d %b %Y", text).ok()?;
                    Some(choice(t, date.to_string(), text.clone()))
                });
                (Kind::Date, name(t), dates.collect())
            }
        },
        About::AnyFact => {
            let chosen = failed.as_ref().map_or("", |(s, _)| s.fact.as_str());
            (Kind::AnyFact, chosen.to_string(), vec![])
        }
        About::Nothing => (Kind::Nothing, String::new(), vec![]),
    };
    let (typed, unit, problem) = failed.map_or_else(
        || (String::new(), "months".into(), String::new()),
        |(s, why)| (s.value.clone(), s.unit.clone(), why),
    );
    Some(Form {
        kind,
        fact,
        choices,
        facts: FACTS.map(|t| (name(t), t.label())).into(),
        problem,
        typed,
        unit,
    })
}

/// The answers behind a result.
pub fn given(r: &Results, o: &Outcome) -> Vec<Given> {
    let mine = r.answers.iter();
    mine.filter(|a| a.file == o.file && a.obligation_id == o.id)
        .map(|a| Given {
            fact: name(a.fact_type),
            label: a.fact_type.label(),
            value: a.value().map_or_else(String::new, |v| v.to_string()),
        })
        .collect()
}

/// What the result would be with this answer. Only the documents that belong
/// together are checked again.
fn consequence(r: &Results, o: &Outcome, new: Answer) -> (String, Option<i64>) {
    let Some(facts) = &r.facts else {
        return Default::default();
    };
    let mut files = vec![o.file.as_str()];
    loop {
        let before = files.len();
        for d in &facts.documents {
            let linked = d.amends.as_deref().is_some_and(|a| files.contains(&a));
            if linked && !files.contains(&d.file.as_str()) {
                files.push(&d.file);
            }
        }
        if files.len() == before {
            break;
        }
    }
    let documents = facts.documents.iter();
    let documents: Vec<Document> = documents
        .filter(|d| files.contains(&d.file.as_str()))
        .cloned()
        .collect();
    let mut answers = r.answers.clone();
    answers.retain(|a| !a.same_question(&new));
    answers.push(new);
    let all = folder::check(&r.folder, &FactsFile { documents }, &answers, r.today);
    match find(&all, &o.file, &o.id).map(|i| &all[i]) {
        Some(x) if x.status == Status::Answer => ("Then one more question".into(), None),
        Some(x) => {
            let (label, date) = view::answer(x);
            let text = date.map_or(label.clone(), |d| format!("{label} {}", show(d)));
            (text, view::last_day(x).and_then(|d| days(d, r.today)))
        }
        None => Default::default(),
    }
}

/// The result of an obligation. A trial has its own, which needs no answer.
pub fn find(all: &[Outcome], file: &str, id: &str) -> Option<usize> {
    let same = |o: &Outcome| o.file == file && o.id == id;
    let main = |o: &Outcome| same(o) && o.action != Action::TrialEnds;
    all.iter().position(main).or(all.iter().position(same))
}

/// Saves an answer to the question of this result.
pub fn save(r: &Results, o: &Outcome, sent: &Sent) -> Result<()> {
    let q = o.question.as_ref().filter(|_| o.status == Status::Answer);
    let t = match q.context("This question was answered already.")?.about {
        About::Fact(t) => t,
        About::AnyFact => {
            answers::parse_fact(&sent.fact).map_err(|_| anyhow::anyhow!("Choose what you know."))?
        }
        About::Nothing => anyhow::bail!("This question can't be answered here."),
    };
    ensure!(!sent.value.trim().is_empty(), "Type your answer first.");
    let answer = Answer::new(o.file.clone(), o.id.clone(), t, &sent.typed())?;
    answers::save(&r.folder, answer)
}

pub fn remove(r: &Results, o: &Outcome, sent: &Sent) -> Result<()> {
    let t = answers::parse_fact(&sent.fact).map_err(|e| anyhow::anyhow!(e))?;
    answers::remove(&r.folder, &o.file, &o.id, t)
}
