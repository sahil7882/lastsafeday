//! Finds dates and periods in text and works out what the words around each one
//! say it means. One file per language; a language without one is always CHECK.

pub mod en;

use crate::dates::{Anchor, Period};
use jiff::civil::Date;
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateClass {
    Start,
    End,
    TrialEnd,
    Purchase,
    /// Signing, issue, birth, payment and so on.
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeriodClass {
    Notice,
    Duration,
    Renewal,
    Other,
}

#[derive(Debug, Clone)]
pub struct FoundDate {
    pub span: Range<usize>,
    /// More than one when day and month could be swapped.
    pub options: Vec<Date>,
    /// None if the words around it don't settle what it is.
    pub class: Option<DateClass>,
    pub cue: Range<usize>,
}

/// What the document says a period is counted from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Since {
    NotSaid,
    Start,
    Purchase,
    /// One of these dates.
    Date(Vec<Date>),
    /// Delivery, signing or anything else that isn't recognized.
    SomethingElse,
}

#[derive(Debug, Clone)]
pub struct FoundPeriod {
    pub span: Range<usize>,
    pub period: Period,
    pub class: Option<PeriodClass>,
    pub cue: Range<usize>,
    pub since: Since,
}

#[derive(Debug, Clone, Default)]
pub struct Analysis {
    pub dates: Vec<FoundDate>,
    pub periods: Vec<FoundPeriod>,
    /// Something in the text may renew by itself. Looser than `auto_renews`,
    /// because it only ever lowers a result to CHECK.
    pub may_renew: bool,
}

#[derive(Debug)]
pub struct Language {
    pub analyze: fn(&str) -> Analysis,
    /// Whether the words say it renews by itself, or None if they don't settle it.
    pub auto_renews: fn(&str) -> Option<bool>,
    pub anchor: fn(&str) -> Option<Anchor>,
    /// Whether the anchor in this part of a text is about giving notice, and not
    /// about something else such as when the rent is due.
    pub anchor_is_for_notice: fn(&str, &Range<usize>) -> bool,
    /// The length that a sentence states and what it is counted from, only if
    /// the sentence leaves no doubt.
    pub length_from: fn(&str) -> Option<(Period, DateClass)>,
    pub mentions_receipt: fn(&str) -> bool,
    pub mentions_method: fn(&str) -> bool,
}

pub fn language(code: &str) -> Option<&'static Language> {
    match code.to_ascii_lowercase().split(['-', '_']).next()? {
        "en" => Some(&en::ENGLISH),
        _ => None,
    }
}
