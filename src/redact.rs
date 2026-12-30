//! Removes ID numbers from text before it is saved, or reaches a report, calendar or letter.

use crate::facts::{Document, FactType, FactsFile, Kind, NOT_READ};
use crate::lang::language;
use regex::{Captures, Regex};
use std::collections::HashMap;
use std::sync::LazyLock;

const HIDDEN: &str = "[number removed]";

static MACHINE_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[A-Za-z0-9<]*<<?[A-Za-z0-9<]*(?:\s+[A-Z0-9<]*<[A-Z0-9<]*)*")
        .expect("valid pattern")
});
static DATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:\d{4}-\d{2}-\d{2}|\d{1,2}([./ -])\d{1,2}([./ -])(?:19|20)\d{2})$")
        .expect("valid pattern")
});
/// Dates with the name of a month. In capitals, as on passports, "MAY 2031" looks like
/// the letters and digits of an ID number.
static NAMED_DATE: LazyLock<Regex> = LazyLock::new(|| {
    const MONTH: &str = r"(?:jan(?:uary|uar)?|jän(?:ner)?|feb(?:ruary|ruar)?|mar(?:ch)?|märz?|mrz|apr(?:il)?|may|mai|june?|juni|july?|juli|aug(?:ust)?|sept?(?:ember)?|o[ck]t(?:ober)?|nov(?:ember)?|de[cz](?:ember)?)";
    const YEAR: &str = r"(?:19|20)\d{2}\b";
    let day_first = format!(r"(?:\d{{1,2}}(?:st|nd|rd|th)?[ .-]*)?{MONTH}\.?[ -]*{YEAR}");
    let month_first = format!(r"{MONTH}\.?[ -]*\d{{1,2}}(?:st|nd|rd|th)?,?[ -]+{YEAR}");
    Regex::new(&format!(r"(?i)\b(?:{day_first}|{month_first})")).expect("valid pattern")
});
/// More digits right after it, so it is a part of a number and not a date.
static GOES_ON: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:[-.]\d|/\d{3})").expect("valid pattern"));
/// Runs of letters and digits, including groups such as "HX 4471 2290".
static NUMBER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\b(?:[A-Z]{1,3}[ -]?)?[A-Za-z]*\d[A-Za-z0-9]*(?:[ ./-]?[A-Z]{0,2}\d[A-Za-z0-9]*)*\b",
    )
    .expect("valid pattern")
});

/// For ID documents: hides anything with six or more letters and digits that
/// contains at least four digits, except dates.
pub fn id_numbers(s: &str) -> String {
    // "passport_123456789.pdf": the pattern takes an underscore for a letter.
    if s.contains('_') {
        let spaced = s.replace('_', " ");
        let hidden = id_numbers(&spaced);
        return if hidden == spaced {
            s.to_string()
        } else {
            hidden
        };
    }
    let s = MACHINE_LINE.replace_all(s, |c: &Captures<'_>| {
        if c[0].contains("<<") || c[0].len() >= 15 {
            HIDDEN.to_string()
        } else {
            c[0].to_string()
        }
    });
    let mut out = String::new();
    let mut end = 0;
    for date in NAMED_DATE.find_iter(&s) {
        if !GOES_ON.is_match(&s[date.end()..]) {
            out += &without_numbers(&s[end..date.start()]);
            out += date.as_str();
            end = date.end();
        }
    }
    out += &without_numbers(&s[end..]);
    out
}

fn without_numbers(s: &str) -> String {
    NUMBER
        .replace_all(s, |c: &Captures<'_>| {
            let t = &c[0];
            let digits = t.chars().filter(char::is_ascii_digit).count();
            let all = t.chars().filter(char::is_ascii_alphanumeric).count();
            if digits < 4 || all < 6 || DATE.is_match(t) {
                t.to_string()
            } else {
                HIDDEN.to_string()
            }
        })
        .into_owned()
}

/// Removes ID numbers from the facts about ID documents, and about documents
/// linked to one. Returns whether anything changed.
pub fn facts(all: &mut FactsFile) -> bool {
    let private = private(&all.documents);
    let mut taken: Vec<String> = all
        .documents
        .iter_mut()
        .flat_map(ids)
        .map(|i| i.clone())
        .collect();
    let mut names: HashMap<String, String> = HashMap::new();
    let mut changed = false;
    for (d, _) in all.documents.iter_mut().zip(private).filter(|(_, p)| *p) {
        for id in ids(d) {
            let Some(base) = name_without_number(id) else {
                continue;
            };
            // Two deadlines must not end up with the same id.
            let new = names.entry(id.clone()).or_insert_with(|| {
                let mut new = base.clone();
                let mut n = 2;
                while taken.contains(&new) {
                    new = format!("{base}-{n}");
                    n += 1;
                }
                taken.push(new.clone());
                new
            });
            id.clone_from(new);
            changed = true;
        }
        for f in &mut d.facts {
            if id_numbers(&f.quote) != f.quote
                && let Some(short) = without_number(&f.quote, f.fact_type, &d.language)
            {
                f.quote = short;
                changed = true;
            }
        }
        let texts = std::iter::once(&mut d.title)
            .chain(&mut d.other_party)
            .chain(
                d.facts
                    .iter_mut()
                    .flat_map(|f| [&mut f.quote, &mut f.value]),
            )
            .chain(d.unclear.iter_mut().flat_map(|u| {
                [&mut u.question, &mut u.quote]
                    .into_iter()
                    .chain(&mut u.options)
            }));
        for s in texts {
            let hidden = id_numbers(s);
            changed |= hidden != *s;
            *s = hidden;
        }
    }
    changed
}

/// ID documents, documents that change one or are changed by one, and documents that
/// nobody has read, because they may be one.
pub fn private(docs: &[Document]) -> Vec<bool> {
    let mut private: Vec<bool> = docs
        .iter()
        .map(|d| d.kind == Kind::Id || unread(d))
        .collect();
    loop {
        let before = private.clone();
        for (i, d) in docs.iter().enumerate() {
            for (j, other) in docs.iter().enumerate() {
                if d.amends.as_ref() == Some(&other.file) && private[i] != private[j] {
                    private[i] = true;
                    private[j] = true;
                }
            }
        }
        if private == before {
            return private;
        }
    }
}

fn unread(d: &Document) -> bool {
    d.unclear.iter().any(|u| u.obligation_id == NOT_READ)
}

fn ids(d: &mut Document) -> impl Iterator<Item = &mut String> {
    let facts = d.facts.iter_mut().map(|f| &mut f.obligation_id);
    facts.chain(d.unclear.iter_mut().map(|u| &mut u.obligation_id))
}

fn name_without_number(id: &str) -> Option<String> {
    let plain = id.replace('_', "-");
    let hidden = id_numbers(&plain);
    if hidden == plain {
        return None;
    }
    let rest = hidden.replace(HIDDEN, "");
    let rest = rest.trim_matches(|c: char| !c.is_alphanumeric());
    Some(if rest.is_empty() { "id" } else { rest }.to_string())
}

/// The part of a quote with its dates and periods, so that it can still be found
/// in the document. It has to keep all of them: leaving one out could hide a
/// reason for CHECK. Other facts depend on every word, so they aren't shortened.
fn without_number(quote: &str, t: FactType, lang: &str) -> Option<String> {
    use FactType as F;
    if matches!(
        t,
        F::AutoRenews | F::NoticeAnchor | F::NoticeMethod | F::ReceivedByRule
    ) {
        return None;
    }
    let found = (language(lang)?.analyze)(quote);
    let dates = found.dates.iter().flat_map(|d| [&d.span, &d.cue]);
    let periods = found.periods.iter().flat_map(|p| [&p.span, &p.cue]);
    let parts: Vec<_> = dates.chain(periods).filter(|r| !r.is_empty()).collect();
    let start = parts.iter().map(|r| r.start).min()?;
    let end = parts.iter().map(|r| r.end).max()?;
    let short = quote.get(start..end)?;
    (id_numbers(short) == short).then(|| short.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_go_and_dates_stay() {
        for (input, secret) in [
            (
                "Passport No. 123456789 Date of expiry 2 May 2031",
                "123456789",
            ),
            ("Passport X1234567 expires 02 MAY 2031", "1234567"),
            ("No HX 4471 2290 expires 2031-05-02", "4471"),
            ("ID 123-45-6789 valid until 02.05.2031", "6789"),
            ("Nr. L01X00T47 gültig bis 02.05.2031", "L01X00T47"),
            ("my_passport_123456789.pdf", "123456789"),
            ("No 533380006 02 MAY 2031", "533380006"),
            ("02 MAY 2031 533380006", "533380006"),
            // Only looks like a month.
            ("Passport MAR 20314471", "20314471"),
            ("Passport MAY-2031-4471", "4471"),
            ("Passport MAY 2031/4471", "4471"),
            ("Passport XMAY2031447", "2031447"),
            ("Passport DE 2031 4471", "4471"),
            (
                "P<GBREXAMPLE<<ALEX<<<<<<<<<<<<<<<<<<<<<<<<<<\n1234567890GBR9001011M3105022<<<<<<<<<<<<<<04",
                "1234567890",
            ),
        ] {
            let out = id_numbers(input);
            assert!(!out.contains(secret), "{out}");
            assert!(out.contains(HIDDEN), "{out}");
        }
        for keep in [
            "Date of expiry 2 May 2031",
            "expires 2031-05-02",
            "until 02.05.2031",
            "Expiry 02 05 2031",
            "Expiry 02 MAY 2031",
            "Expiry 02-MAY-2031",
            "Expiry 02MAY2031",
            "Expiry 02 MAY/MAI 2031",
            "Expiry MAY 2031",
            "Expiry MAY 02 2031",
            "Expiry MAY 2nd, 2031",
            "Gültig bis 02. OKT. 2031",
            "Gültig bis 02 MÄR 2031",
            "Signed: ____ 2 May 2031",
            "my_passport_2031-05-02.pdf",
        ] {
            assert_eq!(id_numbers(keep), keep);
        }
    }
}
