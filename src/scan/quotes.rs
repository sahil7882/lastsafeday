//! Repairs what small models get wrong about quotes, using only the document's
//! own words. The usual checks still decide whether a quote is good enough.

use crate::ai::Reading;
use crate::dates::term_end;
use crate::facts::{Fact, FactType};
use crate::lang::{Language, PeriodClass};
use crate::read::Source;
use crate::verify::{Checked, Verdict, date_class, verify};
use jiff::civil::Date;
use std::ops::Range;

/// How far a quote may grow on each side.
const MAX_WORDS: usize = 25;

pub(super) fn repair(source: Source, r: &mut Reading) {
    let doc = Checked::new(source, &r.language);
    let Some(lang) = doc.language() else {
        return;
    };
    for f in &mut r.facts {
        correct(f, &doc, lang);
        grow(f, &doc, lang);
    }
    only_first_term(&mut r.facts, &doc, lang);
    for i in 0..r.facts.len() {
        if let Some(length) = length_behind(&r.facts[i], &r.facts, &doc, lang) {
            r.facts[i] = length;
        }
    }
    // The sentence with the notice period often says what it counts back to.
    let mut anchors = Vec::new();
    for f in &r.facts {
        let known = r
            .facts
            .iter()
            .any(|x| x.fact_type == FactType::NoticeAnchor && x.obligation_id == f.obligation_id);
        if f.fact_type != FactType::NoticePeriod || known {
            continue;
        }
        let Some(at) = once(&doc, &f.quote) else {
            continue;
        };
        let sentence = &doc.text.clean[sentence(&doc.text.clean, &at, lang)];
        if let Some(anchor) = (lang.anchor)(sentence) {
            let mut fact = Fact {
                fact_type: FactType::NoticeAnchor,
                value: anchor.name().into(),
                unit: None,
                ..f.clone()
            };
            grow(&mut fact, &doc, lang);
            anchors.push(fact);
        }
    }
    r.facts.extend(anchors);
}

/// Small models misread "it renews, unless it isn't wanted". If the quoted words
/// clearly say something else than the model, the words count.
fn correct(f: &mut Fact, doc: &Checked, lang: &Language) {
    let Some(at) = once(doc, &f.quote) else {
        return;
    };
    let quote = &doc.text.clean[at];
    let said = match f.fact_type {
        // Only this way: a renewal that is missed is worse than one too many.
        FactType::AutoRenews => (lang.auto_renews)(quote)
            .filter(|renews| *renews)
            .map(|b| b.to_string()),
        FactType::NoticeAnchor => (lang.anchor)(quote).map(|a| a.name().to_string()),
        _ => None,
    };
    if let Some(said) = said {
        f.value = said;
    }
}

/// Many contracts have a fixed term, and can be ended at any time after it. Both
/// rules can't be the notice for one deadline, and the first one comes first.
fn only_first_term(facts: &mut Vec<Fact>, doc: &Checked, lang: &Language) {
    for t in [FactType::NoticePeriod, FactType::NoticeAnchor] {
        let later = |f: &Fact| {
            f.fact_type == t
                && once(doc, &f.quote).is_some_and(|at| (lang.after_the_term)(&doc.text.clean, &at))
        };
        let first: Vec<String> = facts
            .iter()
            .filter(|f| f.fact_type == t && !later(f))
            .map(|f| f.obligation_id.clone())
            .collect();
        facts.retain(|f| !later(f) || !first.contains(&f.obligation_id));
    }
}

/// A quote such as "24 months" is right but doesn't show its meaning. Adds words
/// around it, within the sentence, until the checks accept it.
fn grow(f: &mut Fact, doc: &Checked, lang: &Language) {
    if !matches!(verify(f, doc).verdict, Verdict::Unconfirmed(_)) {
        return;
    }
    let Some(at) = once(doc, &f.quote) else {
        return;
    };
    let clean = &doc.text.clean;
    let limit = sentence(clean, &at, lang);
    let mut starts = vec![at.start];
    let before = clean[limit.start..at.start].match_indices(' ').rev();
    starts.extend(before.skip(1).map(|(i, _)| limit.start + i + 1));
    starts.push(limit.start);
    let mut ends = vec![at.end];
    let after = clean[at.end..limit.end].match_indices(' ').skip(1);
    ends.extend(after.map(|(i, _)| at.end + i));
    ends.push(limit.end);
    starts.truncate(MAX_WORDS);
    ends.truncate(MAX_WORDS);
    let left = starts.iter().map(|s| *s..at.end);
    let right = ends.iter().map(|e| at.start..*e);
    let both = std::iter::once(starts[starts.len() - 1]..ends[ends.len() - 1]);
    for range in left.chain(right).chain(both) {
        let longer = Fact {
            quote: clean[range].to_string(),
            ..f.clone()
        };
        if verify(&longer, doc).confirmed() {
            *f = longer;
            return;
        }
    }
}

/// Small models sometimes calculate an end date from "three years from the date
/// of purchase" and get it wrong by a day. Gives the length that the sentence
/// states instead, so that code calculates the date.
fn length_behind(f: &Fact, all: &[Fact], doc: &Checked, lang: &Language) -> Option<Fact> {
    if !matches!(f.fact_type, FactType::EndDate | FactType::ExpiryDate) || confirmed(f, doc) {
        return None;
    }
    let at = once(doc, &f.quote)?;
    let within = sentence(&doc.text.clean, &at, lang);
    let (period, from) = (lang.length_from)(&doc.text.clean[within.clone()])?;
    // Another length in the document could be the one that applies.
    let mut lengths = doc.analysis().periods.iter();
    if lengths.any(|p| p.class == Some(PeriodClass::Duration) && p.period != period) {
        return None;
    }
    let same = || all.iter().filter(|x| x.obligation_id == f.obligation_id);
    if same().any(|x| x.fact_type == FactType::Duration) {
        return None;
    }
    let mut starts = same().filter(|x| date_class(x.fact_type) == Some(from));
    let (Some(start), None) = (starts.next(), starts.next()) else {
        return None;
    };
    // A date that is further off wasn't calculated from this length.
    let start_day = confirmed(start, doc).then(|| start.value.trim().parse().ok())??;
    // Lines are joined, so the start date can be in front of the sentence.
    let mut dates = doc.analysis().dates.iter();
    if dates.any(|d| within.contains(&d.span.start) && d.options != [start_day]) {
        return None;
    }
    let end = term_end(start_day, period, None, 0).ok()?;
    let reported: Date = f.value.trim().parse().ok()?;
    if reported != end && Some(reported) != end.tomorrow().ok() {
        return None;
    }
    let mut length = Fact {
        fact_type: FactType::Duration,
        value: period.n.to_string(),
        unit: Some(period.unit),
        ..f.clone()
    };
    grow(&mut length, doc, lang);
    confirmed(&length, doc).then_some(length)
}

fn confirmed(f: &Fact, doc: &Checked) -> bool {
    verify(f, doc).confirmed()
}

/// Where the quote is, if it is there exactly once. Otherwise it isn't clear
/// which place the model meant.
fn once(doc: &Checked, quote: &str) -> Option<Range<usize>> {
    match doc.text.find(quote).as_slice() {
        [one] => Some(one.clone()),
        _ => None,
    }
}

/// The sentence or paragraph around a place in the text.
fn sentence(clean: &str, at: &Range<usize>, lang: &Language) -> Range<usize> {
    let ends = |(i, c): (usize, char)| {
        let mut next = clean[i + c.len_utf8()..].chars();
        match c {
            '\n' => Some((i, i + 1)),
            '.' if (lang.goes_on)(&clean[..i]) => None,
            '.' | '!' | '?' if next.next() == Some(' ') && next.next()?.is_uppercase() => {
                Some((i + 1, i + 2))
            }
            _ => None,
        }
    };
    let start = clean[..at.start]
        .char_indices()
        .filter_map(ends)
        .next_back();
    // A quote can include the full stop that ends its sentence.
    let words = clean[at.clone()].trim_end_matches(['.', '!', '?']).len();
    let last = at.start + words;
    let end = clean[last..]
        .char_indices()
        .map(|(i, c)| (last + i, c))
        .find_map(ends);
    start.map_or(0, |(_, after)| after).min(at.start)..end.map_or(clean.len(), |(before, _)| before)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::Kind;
    use crate::read::Content;

    /// The facts after the repair, as (type, quote, confirmed).
    fn repaired(
        text: &str,
        facts: &[(FactType, &str, Option<&str>, &str)],
    ) -> Vec<(FactType, String, bool)> {
        let source = Source {
            content: Content::Text(vec![text.into()]),
            paged: false,
            scanned: vec![],
            unsure: vec![],
        };
        let facts = facts.iter().map(|(t, value, unit, quote)| Fact {
            obligation_id: "a".into(),
            fact_type: *t,
            value: value.to_string(),
            unit: unit.map(|u| serde_json::from_value(u.into()).unwrap()),
            quote: quote.to_string(),
            page: None,
        });
        let mut r = Reading {
            kind: Kind::Contract,
            title: String::new(),
            other_party: None,
            language: "en".into(),
            changes_another: false,
            facts: facts.collect(),
        };
        repair(source.clone(), &mut r);
        let doc = Checked::new(source, "en");
        let done = r.facts.iter();
        done.map(|f| (f.fact_type, f.quote.clone(), verify(f, &doc).confirmed()))
            .collect()
    }

    #[test]
    fn short_quotes_grow_until_they_show_the_meaning() {
        let text = "Minimum period: 24 months\nYou can cancel by giving 30 days' notice before the end of the minimum period.";
        let got = repaired(
            text,
            &[
                (FactType::Duration, "24", Some("months"), "24 months"),
                (FactType::NoticePeriod, "30", Some("days"), "30 days"),
            ],
        );
        assert_eq!(
            got[0],
            (FactType::Duration, "Minimum period: 24 months".into(), true)
        );
        assert_eq!(
            got[1],
            (FactType::NoticePeriod, "30 days' notice".into(), true)
        );
        // Found by code in the same sentence.
        assert_eq!(got[2].0, FactType::NoticeAnchor);
        assert!(got[2].2, "{got:?}");
    }

    /// Real mistakes of a small model with German contracts.
    #[test]
    fn what_a_small_model_misreads_is_corrected() {
        let text = "Der Vertrag beginnt am 1. März 2026. Die Mindestlaufzeit beträgt 12 Monate. Er \
                    kann mit einer Frist von einem Monat zum Ende der Mindestlaufzeit gekündigt \
                    werden. Wird er nicht gekündigt, verlängert er sich auf unbestimmte Zeit und \
                    ist dann jederzeit mit einer Frist von zwei Monaten kündbar.";
        let first = "mit einer Frist von einem Monat zum Ende der Mindestlaufzeit";
        let later = "jederzeit mit einer Frist von zwei Monaten kündbar";
        let renews = "verlängert er sich auf unbestimmte Zeit";
        let got = repaired(
            text,
            &[
                (FactType::NoticePeriod, "1", Some("months"), first),
                (FactType::NoticeAnchor, "end_of_term", None, first),
                (FactType::NoticePeriod, "2", Some("months"), later),
                (FactType::NoticeAnchor, "any_time", None, "jederzeit"),
                (FactType::AutoRenews, "false", None, renews),
            ],
        );
        let types: Vec<FactType> = got.iter().map(|f| f.0).collect();
        assert_eq!(
            types,
            [
                FactType::NoticePeriod,
                FactType::NoticeAnchor,
                FactType::AutoRenews
            ]
        );
        assert!(got.iter().all(|f| f.2), "{got:?}");
        // The rule for later stays if it is the only one, and isn't confirmed.
        let got = repaired(
            text,
            &[(FactType::NoticePeriod, "2", Some("months"), later)],
        );
        assert!(got.iter().any(|f| f.0 == FactType::NoticePeriod && !f.2));
        // Never the other way round: a missed renewal is worse than one too many.
        let text = "The contract does not renew automatically.";
        let got = repaired(text, &[(FactType::AutoRenews, "true", None, text)]);
        assert!(!got[0].2, "{got:?}");
    }

    #[test]
    fn growing_never_gives_a_quote_another_meaning() {
        for (text, fact) in [
            // The wrong kind of date or period.
            (
                "Signed on 1 March 2026.",
                (FactType::StartDate, "2026-03-01", None, "1 March 2026"),
            ),
            (
                "Does not expire on 1 May 2027.",
                (FactType::ExpiryDate, "2027-05-01", None, "1 May 2027"),
            ),
            (
                "We will give you 60 days' notice.",
                (FactType::NoticePeriod, "60", Some("days"), "60 days"),
            ),
            // The meaning is in another sentence.
            (
                "It lasts for a while. Pay within 24 months.",
                (FactType::Duration, "24", Some("months"), "24 months"),
            ),
            // Another value than the document's.
            (
                "The term is 24 months.",
                (FactType::Duration, "12", Some("months"), "24 months"),
            ),
            // Twice, so it isn't clear which one is meant.
            (
                "The term is 24 months. Pay within 24 months.",
                (FactType::Duration, "24", Some("months"), "24 months"),
            ),
        ] {
            let got = repaired(text, &[fact]);
            assert!(!got[0].2, "{text}: {got:?}");
        }
    }

    #[test]
    fn no_anchor_from_another_sentence() {
        for next in [
            "Rent is due at the end of the month.",
            "\nRent is due at the end of the month.",
        ] {
            let text = format!("You must give 30 days' notice. {next}");
            for quote in [
                "30 days' notice",
                "30 days' notice.",
                "You must give 30 days' notice.",
            ] {
                let fact = (FactType::NoticePeriod, "30", Some("days"), quote);
                let got = repaired(&text, &[fact]);
                assert_eq!(got.len(), 1, "{got:?}");
            }
        }
    }
}
