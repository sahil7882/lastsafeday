//! The user's answers to questions, kept in lastsafeday/answers.json.
//!
//! An answer isn't in the document, so a result that uses one is never READY.

use crate::dates::Unit;
use crate::facts::FactType;
use crate::store;
use crate::verify::{Value, parse_value};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::path::Path;

const FILE: &str = "answers.json";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Answer {
    /// The original document, not a letter that changes it.
    pub file: String,
    pub obligation_id: String,
    #[serde(rename = "type")]
    pub fact_type: FactType,
    pub value: String,
    #[serde(default)]
    pub unit: Option<Unit>,
}

impl Answer {
    /// Reads an answer as a person types it, such as "30 days" or "yes".
    pub fn new(file: String, obligation_id: String, t: FactType, typed: &str) -> Result<Self> {
        let words: Vec<String> = typed
            .split([' ', '_'])
            .map(str::to_ascii_lowercase)
            .filter(|w| !w.is_empty())
            .collect();
        let (value, unit) = match t {
            FactType::Duration | FactType::NoticePeriod | FactType::RenewalLength => {
                let (n, unit) = words.split_first().context(expected(t))?;
                (n.clone(), read_unit(unit))
            }
            FactType::AutoRenews => (
                match typed.trim().to_ascii_lowercase().as_str() {
                    "yes" => "true".into(),
                    "no" => "false".into(),
                    other => other.into(),
                },
                None,
            ),
            FactType::NoticeAnchor => {
                let main = words.iter().filter(|w| !matches!(w.as_str(), "the" | "a"));
                (main.cloned().collect::<Vec<_>>().join("_"), None)
            }
            _ => (typed.trim().to_string(), None),
        };
        let answer = Self {
            file,
            obligation_id,
            fact_type: t,
            value,
            unit,
        };
        ensure!(answer.value().is_some(), expected(t));
        Ok(answer)
    }

    /// Whether both answer the same question. Then the new one replaces the old one.
    pub fn same_question(&self, other: &Self) -> bool {
        (&self.file, &self.obligation_id, self.fact_type)
            == (&other.file, &other.obligation_id, other.fact_type)
    }

    pub fn value(&self) -> Option<Value> {
        parse_value(self.fact_type, &self.value, self.unit).filter(|v| *v != Value::Text)
    }
}

fn read_unit(words: &[String]) -> Option<Unit> {
    let mut name = words.join("_");
    if !name.ends_with('s') {
        name.push('s');
    }
    serde_json::from_value(name.into()).ok()
}

fn expected(t: FactType) -> String {
    let form = match t {
        FactType::Duration | FactType::NoticePeriod | FactType::RenewalLength => {
            "a number and days, business_days, weeks, months or years, such as: 6 weeks"
        }
        FactType::AutoRenews => "yes or no",
        FactType::NoticeAnchor => {
            "end_of_term, end_of_month, end_of_quarter, end_of_year or any_time"
        }
        FactType::NoticeMethod | FactType::ReceivedByRule => {
            return "This fact doesn't change a date, so it needs no answer.".into();
        }
        _ => "a date written as YYYY-MM-DD",
    };
    format!("The answer for the {} has to be {form}.", t.label())
}

/// Reads a fact's name, such as "notice_period" or "notice-period".
pub fn parse_fact(name: &str) -> Result<FactType, String> {
    serde_json::from_value(name.to_ascii_lowercase().replace('-', "_").into()).map_err(|_| {
        "use start_date, end_date, expiry_date, purchase_date, trial_end, duration, \
         notice_period, notice_anchor, auto_renews or renewal_length"
            .to_string()
    })
}

pub fn load(folder: &Path) -> Result<Vec<Answer>> {
    let all: Vec<Answer> = store::load(folder, FILE)?;
    ensure!(
        all.iter().all(|a| a.value().is_some()),
        "{} is damaged",
        store::path(folder, FILE).display()
    );
    Ok(all)
}

/// Saves an answer. A new answer to the same question replaces the old one.
pub fn save(folder: &Path, new: Answer) -> Result<()> {
    let mut all = load(folder)?;
    all.retain(|a| !a.same_question(&new));
    all.push(new);
    store::save(folder, FILE, &all)
}

pub fn remove(folder: &Path, file: &str, id: &str, t: FactType) -> Result<()> {
    let mut all = load(folder)?;
    all.retain(|a| (a.file.as_str(), a.obligation_id.as_str(), a.fact_type) != (file, id, t));
    store::save(folder, FILE, &all)
}
