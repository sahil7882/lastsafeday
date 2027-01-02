//! Checks one reported fact against the document.
//!
//! A deadline is READY only if all of these hold for every fact behind it:
//!
//! 1. The quote is in the document.
//! 2. The quote contains the stated date or period.
//! 3. The words in the quote support what the fact claims, so a signing date
//!    can't pass as a start date.
//! 4. Nothing else in the document fits the same fact.
//!
//! Rules 1 to 3 are here. Rule 4 needs the other facts, so it is in
//! `check::calculate`.

use crate::dates::{Anchor, Period, Unit, show};
use crate::facts::{Fact, FactType};
use crate::lang::{
    Analysis, DateClass, Language, PeriodClass, about_several, language_of, other_renewals,
};
use crate::read::{Content, Source};
use crate::text::Text;
use jiff::civil::Date;
use std::ops::Range;
use std::sync::OnceLock;

/// A document that code has read for itself.
#[derive(Debug)]
pub struct Checked {
    pub text: Text,
    analysis: OnceLock<Analysis>,
    paged: bool,
    language: Option<&'static Language>,
    /// Why nothing in this document can be confirmed.
    pub problem: Option<String>,
    /// Pages that are pictures, from 0. The program can't look at them.
    scanned: Vec<usize>,
    /// Pages whose text may not be what a person sees there.
    unsure: Vec<usize>,
}

impl Checked {
    pub fn new(source: Source, lang: &str) -> Self {
        let (pages, problem) = match source.content {
            Content::Text(pages) => (pages, None),
            Content::Photo => (
                vec![],
                Some("Read from a photo, so compare it with the original.".into()),
            ),
            Content::Scan => (
                vec![],
                Some("Read from a scan, so compare it with the original.".into()),
            ),
            Content::Unreadable(why) => (
                vec![],
                Some(format!("The program couldn't read this file: {why}")),
            ),
        };
        let text = Text::new(&pages);
        let language = language_of(&text.clean, lang);
        let problem = problem.or_else(|| {
            language
                .is_none()
                .then(|| format!("There is no tested reader for this language yet ({lang})."))
        });
        Self {
            text,
            analysis: OnceLock::new(),
            paged: source.paged,
            language,
            problem,
            scanned: source.scanned,
            unsure: source.unsure,
        }
    }

    /// What the text says. A book takes seconds, so it waits until a result needs it.
    pub fn analysis(&self) -> &Analysis {
        self.analysis.get_or_init(|| {
            let Some(l) = self.language else {
                return Analysis::default();
            };
            let mut found = (l.analyze)(&self.text.clean);
            found.renewals.extend(other_renewals(&self.text.clean, l));
            found
        })
    }

    /// Whether the sentence around a place is about more than one contract.
    pub fn is_about_several(&self, at: &Range<usize>) -> bool {
        about_several(&self.text.clean, at)
    }

    #[cfg(test)]
    pub fn was_searched(&self) -> bool {
        self.analysis.get().is_some()
    }

    pub fn language(&self) -> Option<&'static Language> {
        self.language
    }

    /// Why no date in this document can be READY, such as a page that is a picture.
    pub fn page_notes(&self, file: &str) -> Vec<String> {
        if self.problem.is_some() {
            return vec![];
        }
        let name = |pages: &[usize]| {
            let numbers: Vec<String> = pages.iter().map(|p| (p + 1).to_string()).collect();
            let word = if pages.len() == 1 { "Page" } else { "Pages" };
            format!("{word} {} of {file}", numbers.join(", "))
        };
        let mut notes = Vec::new();
        if let Some(new) = self.language.filter(|l| !l.tested) {
            notes.push(format!(
                "{file} is in {}. The program is new to that language, so compare the date with the document.",
                new.name
            ));
        }
        if !self.scanned.is_empty() {
            let are = if self.scanned.len() == 1 {
                "is a picture"
            } else {
                "are pictures"
            };
            notes.push(format!(
                "{} {are}, so the program couldn't check the text there. Look at the original.",
                name(&self.scanned)
            ));
        }
        if !self.unsure.is_empty() && !self.paged {
            notes.push(format!(
                "{file} has hidden text, which you don't see in Word. Compare the date with what you see."
            ));
        } else if !self.unsure.is_empty() {
            let have = if self.unsure.len() == 1 {
                "has"
            } else {
                "have"
            };
            notes.push(format!(
                "{} {have} a large picture or invisible text, as scans often do. The text may have mistakes, so compare it with what you see.",
                name(&self.unsure)
            ));
        }
        notes
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Value {
    Date(Date),
    Period(Period),
    Bool(bool),
    Anchor(Anchor),
    /// Shown through its quote only.
    Text,
}

impl std::fmt::Display for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Value::Date(d) => f.write_str(&show(*d)),
            Value::Period(p) => p.fmt(f),
            Value::Bool(b) => f.write_str(if *b { "yes" } else { "no" }),
            Value::Anchor(a) => f.write_str(match a {
                Anchor::EndOfTerm => "end of the term",
                Anchor::EndOfMonth => "end of a month",
                Anchor::EndOfQuarter => "end of a quarter",
                Anchor::EndOfYear => "end of a year",
                Anchor::AnyTime => "any time",
            }),
            Value::Text => Ok(()),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    Confirmed,
    Unconfirmed(String),
    /// The document allows more than one date.
    Ambiguous(Vec<Date>),
    /// The user supplied the value, so the document doesn't confirm it.
    Answered,
}

#[derive(Debug, Clone)]
pub struct VerifiedFact {
    pub fact_type: FactType,
    pub value: Option<Value>,
    pub verdict: Verdict,
    /// Where the quote is, if code found it.
    pub span: Option<Range<usize>>,
    /// The document's own words if found, otherwise what the AI reported.
    pub quote: String,
    pub page: Option<u32>,
}

impl VerifiedFact {
    pub fn confirmed(&self) -> bool {
        self.verdict == Verdict::Confirmed
    }
}

pub fn parse_value(t: FactType, value: &str, unit: Option<Unit>) -> Option<Value> {
    let v = value.trim();
    Some(match t {
        FactType::StartDate
        | FactType::EndDate
        | FactType::ExpiryDate
        | FactType::PurchaseDate
        | FactType::TrialEnd => Value::Date(v.parse().ok()?),
        FactType::Duration | FactType::NoticePeriod | FactType::RenewalLength => {
            Value::Period(Period::new(v.parse().ok().filter(|n| *n > 0)?, unit?))
        }
        FactType::AutoRenews => Value::Bool(v.to_ascii_lowercase().parse().ok()?),
        FactType::NoticeAnchor => Value::Anchor(Anchor::parse(v)?),
        FactType::NoticeMethod | FactType::ReceivedByRule => Value::Text,
    })
}

pub fn date_class(t: FactType) -> Option<DateClass> {
    Some(match t {
        FactType::StartDate => DateClass::Start,
        FactType::EndDate | FactType::ExpiryDate => DateClass::End,
        FactType::PurchaseDate => DateClass::Purchase,
        FactType::TrialEnd => DateClass::TrialEnd,
        _ => return None,
    })
}

pub fn period_class(t: FactType) -> Option<PeriodClass> {
    Some(match t {
        FactType::Duration => PeriodClass::Duration,
        FactType::NoticePeriod => PeriodClass::Notice,
        FactType::RenewalLength => PeriodClass::Renewal,
        _ => return None,
    })
}

fn inside(outer: &Range<usize>, inner: &Range<usize>) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
}

/// Applies rules 1 to 3.
pub fn verify(fact: &Fact, doc: &Checked) -> VerifiedFact {
    let value = parse_value(fact.fact_type, &fact.value, fact.unit);
    let mut out = VerifiedFact {
        fact_type: fact.fact_type,
        value,
        verdict: Verdict::Confirmed,
        span: None,
        quote: fact.quote.trim().to_string(),
        page: fact.page.filter(|_| doc.paged || doc.problem.is_some()),
    };
    let label = fact.fact_type.label();
    let no = |why: String| Verdict::Unconfirmed(why);
    let hidden =
        doc.problem.is_some() || !doc.scanned.is_empty() && doc.text.find(&fact.quote).is_empty();
    if hidden && let (Some(Value::Date(d)), Some(lang)) = (value, doc.language) {
        // There is no text to look at, but the reported words can show that the
        // date can be read two ways.
        let mut dates = (lang.analyze)(&fact.quote).dates.into_iter();
        if let Some(f) = dates.find(|f| f.options.len() > 1 && f.options.contains(&d)) {
            out.verdict = Verdict::Ambiguous(f.options);
            return out;
        }
    }
    let (Some(value), None, Some(lang)) = (value, &doc.problem, doc.language) else {
        out.verdict = no(match (&doc.problem, value) {
            (Some(p), Some(_)) => p.clone(),
            _ => format!("The {label} \"{}\" isn't a usable value.", fact.value),
        });
        return out;
    };
    let spans = doc.text.find(&fact.quote);
    let Some(first) = spans.first() else {
        out.page = None;
        out.verdict = no(format!("The quote for the {label} isn't in the document."));
        return out;
    };
    out.span = Some(first.clone());
    out.quote = doc.text.clean[first.clone()].replace('\n', " ");
    out.page = doc.paged.then(|| doc.text.page_at(first.start));

    // The same words can appear twice. Every occurrence has to support the fact.
    for span in &spans {
        let verdict = supports(value, fact.fact_type, span, doc, lang);
        if verdict != Verdict::Confirmed {
            out.verdict = verdict;
            break;
        }
    }
    out
}

fn supports(
    value: Value,
    t: FactType,
    span: &Range<usize>,
    doc: &Checked,
    lang: &Language,
) -> Verdict {
    let label = t.label();
    let quote = &doc.text.clean[span.clone()];
    let no = |why: String| Verdict::Unconfirmed(why);
    let missing = || {
        no(format!(
            "The quote for the {label} doesn't contain \"{value}\"."
        ))
    };
    let unclear = || {
        no(format!(
            "The words in the quote don't clearly show that \"{value}\" is the {label}."
        ))
    };
    match value {
        Value::Date(d) => {
            let inside_quote: Vec<_> = doc
                .analysis()
                .dates
                .iter()
                .filter(|f| inside(span, &f.span))
                .collect();
            let class = date_class(t);
            // The date with the right meaning, if it can be read two ways.
            if let Some(f) = inside_quote
                .iter()
                .find(|f| f.options.len() > 1 && f.options.contains(&d))
            {
                return Verdict::Ambiguous(f.options.clone());
            }
            let Some(f) = inside_quote.iter().find(|f| f.options == [d]) else {
                return missing();
            };
            if f.class == class
                && f.clear
                && inside(span, &f.cue)
                && inside_quote.iter().all(|f| f.class.is_some())
            {
                Verdict::Confirmed
            } else {
                unclear()
            }
        }
        Value::Period(p) => {
            let mut hits = doc
                .analysis()
                .periods
                .iter()
                .filter(|f| inside(span, &f.span) && f.period == p)
                .peekable();
            if hits.peek().is_none() {
                return missing();
            }
            if hits.any(|f| f.class == period_class(t) && f.clear && inside(span, &f.cue)) {
                Verdict::Confirmed
            } else {
                unclear()
            }
        }
        Value::Bool(b) if (lang.auto_renews)(quote) == Some(b) => Verdict::Confirmed,
        Value::Anchor(a)
            if (lang.anchor)(quote) == Some(a)
                && (lang.anchor_is_for_notice)(&doc.text.clean, span) =>
        {
            Verdict::Confirmed
        }
        Value::Text if t == FactType::ReceivedByRule && (lang.mentions_receipt)(quote) => {
            Verdict::Confirmed
        }
        Value::Text if t == FactType::NoticeMethod && (lang.mentions_method)(quote) => {
            Verdict::Confirmed
        }
        Value::Text => no(format!("The quote doesn't clearly show {label}.")),
        _ => no(format!(
            "The words in the quote don't clearly show {label}."
        )),
    }
}
