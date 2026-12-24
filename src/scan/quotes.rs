//! Repairs what small models get wrong about quotes, using only the document's
//! own words. The usual checks still decide whether a quote is good enough.

use crate::ai::Reading;
use crate::facts::{Fact, FactType};
use crate::lang::language;
use crate::read::Source;
use crate::verify::{Checked, Verdict, verify};
use std::ops::Range;

/// How far a quote may grow on each side.
const MAX_WORDS: usize = 25;

pub(super) fn repair(source: Source, r: &mut Reading) {
    let doc = Checked::new(source, &r.language);
    let Some(lang) = language(&r.language) else {
        return;
    };
    for f in &mut r.facts {
        grow(f, &doc);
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
        let sentence = &doc.text.clean[sentence(&doc.text.clean, &at)];
        if let Some(anchor) = (lang.anchor)(sentence) {
            let mut fact = Fact {
                fact_type: FactType::NoticeAnchor,
                value: anchor.name().into(),
                unit: None,
                ..f.clone()
            };
            grow(&mut fact, &doc);
            anchors.push(fact);
        }
    }
    r.facts.extend(anchors);
}

/// A quote such as "24 months" is right but doesn't show its meaning. Adds words
/// around it, within the sentence, until the checks accept it.
fn grow(f: &mut Fact, doc: &Checked) {
    if !matches!(verify(f, doc).verdict, Verdict::Unconfirmed(_)) {
        return;
    }
    let Some(at) = once(doc, &f.quote) else {
        return;
    };
    let clean = &doc.text.clean;
    let limit = sentence(clean, &at);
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

/// Where the quote is, if it is there exactly once. Otherwise it isn't clear
/// which place the model meant.
fn once(doc: &Checked, quote: &str) -> Option<Range<usize>> {
    match doc.text.find(quote).as_slice() {
        [one] => Some(one.clone()),
        _ => None,
    }
}

/// The sentence or paragraph around a place in the text.
fn sentence(clean: &str, at: &Range<usize>) -> Range<usize> {
    let ends = |(i, c): (usize, char)| {
        let mut next = clean[i + c.len_utf8()..].chars();
        match c {
            '\n' => Some((i, i + 1)),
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
    let end = clean[at.end..]
        .char_indices()
        .map(|(i, c)| (at.end + i, c))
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
        let text = "You must give 30 days' notice. Rent is due at the end of the month.";
        let got = repaired(
            text,
            &[(
                FactType::NoticePeriod,
                "30",
                Some("days"),
                "30 days' notice",
            )],
        );
        assert_eq!(got.len(), 1, "{got:?}");
    }
}
