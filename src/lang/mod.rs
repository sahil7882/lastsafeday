//! Finds dates and periods in text and works out what the words around each one
//! say it means. One file per language; a language without one is always CHECK.

pub mod de;
pub mod en;

use crate::dates::{Anchor, Period};
use jiff::civil::Date;
use regex::Regex;
use std::ops::Range;
use std::sync::LazyLock;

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
    /// False if the words leave a doubt, such as "at the earliest". It can't confirm a
    /// fact then, but it still speaks against another one.
    pub clear: bool,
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
    /// As for a date.
    pub clear: bool,
    pub cue: Range<usize>,
    pub since: Since,
}

#[derive(Debug, Clone, Default)]
pub struct Analysis {
    pub dates: Vec<FoundDate>,
    pub periods: Vec<FoundPeriod>,
    /// Where the text says that something may renew by itself. Looser than `auto_renews`,
    /// because it only ever lowers a result to CHECK.
    pub renewals: Vec<Range<usize>>,
}

#[derive(Debug)]
pub struct Language {
    /// Two letters, as in `facts.json`.
    pub code: &'static str,
    /// For the user.
    pub name: &'static str,
    /// Its results can be READY. Only after a test with documents that the rules weren't
    /// written for.
    pub tested: bool,
    /// Words that most texts in it have many of, in lower case.
    pub common: &'static [&'static str],
    /// Whether a full stop after this text doesn't end the sentence, as in "31. Mai".
    pub goes_on: fn(&str) -> bool,
    /// The words of a letter that changes a contract.
    pub changes_another: fn(&str) -> bool,
    pub analyze: fn(&str) -> Analysis,
    /// `renewals` of the analysis alone, which is much faster.
    pub renewals: fn(&str) -> Vec<Range<usize>>,
    /// Whether a sentence is about more than one contract, such as "both contracts".
    pub about_several: fn(&str) -> bool,
    /// Whether the words say it renews by itself, or None if they don't settle it.
    pub auto_renews: fn(&str) -> Option<bool>,
    pub anchor: fn(&str) -> Option<Anchor>,
    /// Whether the anchor in this part of a text is about giving notice, and not
    /// about something else such as when the rent is due.
    pub anchor_is_for_notice: fn(&str, &Range<usize>) -> bool,
    /// Whether the words at a place are only about the time after the first term.
    pub after_the_term: fn(&str, &Range<usize>) -> bool,
    /// The length that a sentence states and what it is counted from, only if
    /// the sentence leaves no doubt.
    pub length_from: fn(&str) -> Option<(Period, DateClass)>,
    pub mentions_receipt: fn(&str) -> bool,
    pub mentions_method: fn(&str) -> bool,
}

const ALL: [&Language; 2] = [&en::ENGLISH, &de::GERMAN];

pub fn language(code: &str) -> Option<&'static Language> {
    let code = code.to_ascii_lowercase();
    let code = code.split(['-', '_']).next()?;
    ALL.into_iter().find(|l| l.code == code)
}

/// The language of a text. An AI can report the wrong one, and rules for another
/// language would miss a renewal. None if there are no rules for what it reported.
pub fn language_of(text: &str, reported: &str) -> Option<&'static Language> {
    let reported = language(reported)?;
    let text = text.to_lowercase();
    let words: Vec<&str> = text.split(|c: char| !c.is_alphabetic()).collect();
    let count = |l: &Language| words.iter().filter(|w| l.common.contains(w)).count();
    let expected = count(reported);
    let other = ALL.into_iter().find(|l| {
        let n = count(l);
        n >= 5 && n > 3 * expected
    });
    Some(other.unwrap_or(reported))
}

/// Where something in the text may renew by itself in any language besides `own`,
/// because a document can use two.
pub fn other_renewals(text: &str, own: &Language) -> Vec<Range<usize>> {
    let others = ALL.into_iter().filter(|l| l.code != own.code);
    others.flat_map(|l| (l.renewals)(text)).collect()
}

/// Whether the sentence around a place is about more than one contract.
pub fn about_several(text: &str, at: &Range<usize>) -> bool {
    ALL.into_iter()
        .any(|l| (l.about_several)(&text[sentence(text, at, l.goes_on)]))
}

/// Whether the words say that it changes another document, in any language.
pub fn changes_another(text: &str) -> bool {
    ALL.into_iter().any(|l| (l.changes_another)(text))
}

/// Passports get an earlier reminder, because renewing one takes long.
pub fn is_passport(title: &str) -> bool {
    let title = title.to_lowercase();
    title.contains("passport") || title.contains("reisepass")
}

type Dates = Vec<(Range<usize>, Vec<Date>)>;

/// Three searches through the same text, at the same time. A book has millions of
/// letters, and each search takes a second or more.
fn together<A: Send, B: Send, C>(
    a: impl FnOnce() -> A + Send,
    b: impl FnOnce() -> B + Send,
    c: impl FnOnce() -> C,
) -> (A, B, C) {
    use std::panic::resume_unwind;
    std::thread::scope(|s| {
        let (a, b) = (s.spawn(a), s.spawn(b));
        let c = c();
        let a = a.join().unwrap_or_else(|e| resume_unwind(e));
        (a, b.join().unwrap_or_else(|e| resume_unwind(e)), c)
    })
}

static NUMERIC: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(\d{1,2})([./-])(\d{1,2})([./-])(\d{4}|\d{2})\b").expect("valid pattern")
});

/// Dates such as 03/04/2026, with both ways to read them if the document doesn't
/// settle it. With `dots`, the day comes first in 03.04.2026.
fn numeric_dates(text: &str, dots: bool) -> Dates {
    let small = |s: &str| s.parse::<i8>().unwrap_or(0);
    let mut numeric = Vec::new();
    for c in NUMERIC.captures_iter(text) {
        if c[2] != c[4] {
            continue;
        }
        let (a, b) = (small(&c[1]), small(&c[3]));
        let mut y = c[5].parse::<i16>().unwrap_or(0);
        if y < 100 {
            y += 2000;
        }
        let day_first = Date::new(y, b, a).ok();
        let settled = dots && &c[2] == ".";
        let month_first = Date::new(y, a, b)
            .ok()
            .filter(|d| Some(*d) != day_first && !settled);
        if day_first.is_some() || month_first.is_some() {
            let settled = settled || a == b;
            numeric.push((c.get_match().range(), day_first, month_first, settled));
        }
    }
    // A date that only works one way settles the order for the whole document.
    let only_day_first = numeric
        .iter()
        .any(|(_, d, m, settled)| d.is_some() && m.is_none() && !settled);
    let only_month_first = numeric
        .iter()
        .any(|(_, d, m, _)| d.is_none() && m.is_some());
    let choose = |(span, day_first, month_first, _)| {
        let options = match (day_first, month_first) {
            (Some(d), Some(_)) if only_day_first && !only_month_first => vec![d],
            (Some(_), Some(m)) if only_month_first && !only_day_first => vec![m],
            (d, m) => d.into_iter().chain(m).collect(),
        };
        (span, options)
    };
    numeric.into_iter().map(choose).collect()
}

/// In the order of the text, without those inside another one.
fn first_ones(mut found: Dates) -> Dates {
    found.sort_by_key(|(s, _)| (s.start, std::cmp::Reverse(s.end)));
    let mut end = 0;
    found.retain(|(s, options)| {
        let keep = s.start >= end && !options.is_empty();
        if keep {
            end = s.end;
        }
        keep
    });
    found
}

/// The sentence around a span. Paragraph breaks and semicolons also end one.
fn sentence(text: &str, span: &Range<usize>, goes_on: fn(&str) -> bool) -> Range<usize> {
    let stop = |i: usize, c: char| {
        c == '\n'
            || (matches!(c, '.' | '!' | '?' | ';')
                && text[i + 1..].starts_with([' ', '\n'])
                && !(c == '.' && goes_on(&text[..i])))
    };
    let start = text[..span.start]
        .char_indices()
        .rev()
        .find(|(i, c)| stop(*i, *c))
        .map_or(0, |(i, _)| i + 1);
    let end = text[span.end..]
        .char_indices()
        .find(|(i, c)| stop(span.end + i, *c))
        .map_or(text.len(), |(i, _)| span.end + i);
    start..end
}

fn words(s: &str) -> usize {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_text_settles_the_language() {
        let german = "Der Vertrag beginnt am 1. März 2026 und ist für die Dauer von zwei Jahren \
                      mit dem Anbieter geschlossen.";
        let english = "The contract begins on 1 March 2026 and is for a term of two years with \
                       the provider.";
        let code = |text, reported| language_of(text, reported).map(|l| l.code);
        assert_eq!(code(german, "en"), Some("de"));
        assert_eq!(code(german, "de-DE"), Some("de"));
        assert_eq!(code(english, "de"), Some("en"));
        // Too little to tell, and a language without rules.
        assert_eq!(code("Ende: 31.12.2026", "en"), Some("en"));
        assert_eq!(code(german, "fr"), None);
    }

    #[test]
    fn letters_and_passports_are_known_in_both_languages() {
        for text in [
            "Amendment to your contract",
            "Nachtrag zum Mietvertrag",
            "Wir ändern Ihren Vertrag",
            "Der Vertrag wird wie folgt geändert",
            "Diese Vereinbarung ersetzt den Vertrag vom 1. März",
        ] {
            assert!(changes_another(text), "{text}");
        }
        for text in [
            "Änderungen dieses Vertrags bedürfen der Schriftform.",
            "Any change of address must be reported.",
        ] {
            assert!(!changes_another(text), "{text}");
        }
        assert!(is_passport("My Passport") && is_passport("Reisepass (Utopia)"));
        assert!(!is_passport("Personalausweis"));
    }
}
