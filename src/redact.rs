//! Removes ID numbers from text before it reaches a report, calendar or letter.

use regex::{Captures, Regex};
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
    let s = MACHINE_LINE.replace_all(s, |c: &Captures<'_>| {
        if c[0].contains("<<") || c[0].len() >= 15 {
            HIDDEN.to_string()
        } else {
            c[0].to_string()
        }
    });
    NUMBER
        .replace_all(&s, |c: &Captures<'_>| {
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
        ] {
            assert_eq!(id_numbers(keep), keep);
        }
    }
}
