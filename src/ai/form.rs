//! The form an AI fills in for one document, made for small models. Tried with
//! Qwen 3.5 4B: with free text for values it wrote sentences into them, and with
//! a field for every fact it left them all empty. Copying the sentences first and
//! then listing typed facts worked.

use crate::dates::{Anchor, Unit};
use crate::facts::{Fact, FactType, Kind};
use crate::output::slug;
use crate::redact;
use anyhow::{Context, Result};
use schemars::{JsonSchema, Schema, generate::SchemaSettings};
use serde::Deserialize;

/// What the AI reported about one document. Code adds the file name.
#[derive(Debug, Clone)]
pub struct Reading {
    pub kind: Kind,
    pub title: String,
    pub other_party: Option<String>,
    pub language: String,
    /// The AI says it changes an earlier document.
    pub changes_another: bool,
    pub facts: Vec<Fact>,
}

// The fields are in alphabetical order in the schema, and a model fills them in in
// that order. So the sentences come first, and each quote before its value.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Form {
    /// Only there to make the model look before it answers.
    #[serde(rename = "all_sentences_with_dates_or_periods")]
    #[schemars(length(max = 30))]
    _sentences: Vec<String>,
    /// True only for a letter that changes the terms of an earlier contract.
    changes_an_earlier_contract: bool,
    #[schemars(length(min = 1, max = 5))]
    contracts: Vec<Contract>,
    kind: Kind,
    /// Two letters, such as "en".
    #[schemars(regex(pattern = r"^[a-z]{2}$"))]
    language: String,
    /// The company or office, exactly as written. Not optional, because small
    /// models always choose null if they may.
    other_party: String,
    /// Two to five words that tell the user what it is.
    title: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Contract {
    /// One or two words, such as "piano lessons".
    about: String,
    #[schemars(length(max = 12))]
    facts: Vec<FormFact>,
}

/// Every kind of fact only allows its own kind of value.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(tag = "fact", rename_all = "snake_case", deny_unknown_fields)]
enum FormFact {
    StartDate {
        quote: String,
        value: Day,
    },
    EndDate {
        quote: String,
        value: Day,
    },
    ExpiryDate {
        quote: String,
        value: Day,
    },
    PurchaseDate {
        quote: String,
        value: Day,
    },
    TrialEnd {
        quote: String,
        value: Day,
    },
    Duration {
        quote: String,
        unit: Unit,
        value: u16,
    },
    NoticePeriod {
        quote: String,
        unit: Unit,
        value: u16,
    },
    RenewalLength {
        quote: String,
        unit: Unit,
        value: u16,
    },
    NoticeCountsBackTo {
        quote: String,
        value: Anchor,
    },
    RenewsByItself {
        quote: String,
        value: bool,
    },
    NoticeMustArriveByTheDeadline {
        quote: String,
    },
}

/// YYYY-MM-DD
#[derive(Debug, Deserialize, JsonSchema)]
struct Day(#[schemars(regex(pattern = r"^[0-9]{4}-[0-9]{2}-[0-9]{2}$"))] String);

/// Has no references, which small models handle badly.
pub(super) fn schema() -> Schema {
    let settings = SchemaSettings::draft2020_12().with(|s| s.inline_subschemas = true);
    settings.into_generator().into_root_schema_for::<Form>()
}

/// Reads the filled-in form. The names of contracts become ids here, so two
/// contracts never share one.
pub fn parse(json: &str) -> Result<Reading> {
    let form: Form =
        serde_json::from_str(json).context("its reply doesn't follow the facts format")?;
    let mut ids: Vec<String> = Vec::new();
    let mut facts = Vec::new();
    for c in form.contracts {
        let name = if form.kind == Kind::Id {
            redact::id_numbers(&c.about)
        } else {
            c.about.clone()
        };
        let base = slug(&name);
        let mut id = base.clone();
        let mut n = 2;
        while ids.contains(&id) {
            id = format!("{base}-{n}");
            n += 1;
        }
        ids.push(id.clone());
        // "0 months" is how a small model says that there is no such period.
        let stated = |f: &Fact| f.unit.is_none() || f.value != "0";
        facts.extend(c.facts.into_iter().map(|f| f.into_fact(&id)).filter(stated));
    }
    Ok(Reading {
        kind: form.kind,
        title: form.title,
        other_party: Some(form.other_party).filter(|p| !p.trim().is_empty()),
        language: form.language,
        changes_another: form.changes_an_earlier_contract,
        facts,
    })
}

impl FormFact {
    fn into_fact(self, id: &str) -> Fact {
        let (fact_type, quote, value, unit) = match self {
            Self::StartDate { quote, value } => (FactType::StartDate, quote, value.0, None),
            Self::EndDate { quote, value } => (FactType::EndDate, quote, value.0, None),
            Self::ExpiryDate { quote, value } => (FactType::ExpiryDate, quote, value.0, None),
            Self::PurchaseDate { quote, value } => (FactType::PurchaseDate, quote, value.0, None),
            Self::TrialEnd { quote, value } => (FactType::TrialEnd, quote, value.0, None),
            Self::Duration { quote, unit, value } => {
                (FactType::Duration, quote, value.to_string(), Some(unit))
            }
            Self::NoticePeriod { quote, unit, value } => {
                (FactType::NoticePeriod, quote, value.to_string(), Some(unit))
            }
            Self::RenewalLength { quote, unit, value } => (
                FactType::RenewalLength,
                quote,
                value.to_string(),
                Some(unit),
            ),
            Self::NoticeCountsBackTo { quote, value } => {
                (FactType::NoticeAnchor, quote, value.name().into(), None)
            }
            Self::RenewsByItself { quote, value } => {
                (FactType::AutoRenews, quote, value.to_string(), None)
            }
            Self::NoticeMustArriveByTheDeadline { quote } => {
                (FactType::ReceivedByRule, quote, "true".into(), None)
            }
        };
        Fact {
            obligation_id: id.to_string(),
            fact_type,
            value,
            unit,
            quote,
            page: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    /// The model learns the form from the example, so it has to be right.
    #[test]
    fn the_example_in_the_instructions_fits_the_form() {
        let example = super::super::INSTRUCTIONS.lines().last().unwrap();
        let reading = parse(example).unwrap();
        assert_eq!(reading.facts.len(), 6);
        let names = schema().to_value()["properties"].clone();
        let filled: Value = serde_json::from_str(example).unwrap();
        for field in names.as_object().unwrap().keys() {
            assert!(filled.get(field).is_some(), "{field}");
        }
    }
}
