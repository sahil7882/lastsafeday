//! Tidies document text and finds quotes in it, ignoring only spacing, line
//! breaks, hyphenation, quote marks and letter case.

use std::ops::Range;

/// Document text with pages joined. A newline marks a paragraph or page break;
/// every other run of whitespace is one space.
#[derive(Debug, Clone, Default)]
pub struct Text {
    pub clean: String,
    /// Where each page starts in `clean`.
    pages: Vec<usize>,
}

impl Text {
    pub fn new(pages: &[String]) -> Self {
        let mut t = Text::default();
        for p in pages {
            if !t.clean.is_empty() {
                t.clean.push('\n');
            }
            t.pages.push(t.clean.len());
            t.clean.push_str(&tidy(p));
        }
        t
    }

    /// 1-based page of a position.
    pub fn page_at(&self, pos: usize) -> u32 {
        u32::try_from(self.pages.partition_point(|p| *p <= pos).max(1)).unwrap_or(u32::MAX)
    }

    /// Every place the quote appears as whole words.
    pub fn find(&self, quote: &str) -> Vec<Range<usize>> {
        let (needle, _) = canonical(&tidy(quote));
        let (hay, at) = canonical(&self.clean);
        if needle.is_empty() {
            return vec![];
        }
        hay.windows(needle.len())
            .enumerate()
            .filter(|(_, w)| *w == needle)
            .map(|(i, _)| {
                let last = at[i + needle.len() - 1];
                let len = self.clean[last..].chars().next().map_or(0, char::len_utf8);
                at[i]..last + len
            })
            .filter(|r| self.whole_words(r))
            .collect()
    }

    fn whole_words(&self, r: &Range<usize>) -> bool {
        let mut before = self.clean[..r.start].chars().rev();
        let mut after = self.clean[r.end..].chars();
        let first = self.clean[r.clone()].chars().next().unwrap_or(' ');
        let last = self.clean[r.clone()].chars().next_back().unwrap_or(' ');
        let joined = |edge: char, a: Option<char>, b: Option<char>| match a {
            Some(a) if a.is_alphanumeric() => edge.is_alphanumeric(),
            // "5 years" must not match inside "1.5 years" or "1/5 years".
            Some('.' | ',' | '/' | '-') => {
                edge.is_ascii_digit() && b.is_some_and(|b| b.is_ascii_digit())
            }
            _ => false,
        };
        !joined(first, before.next(), before.next()) && !joined(last, after.next(), after.next())
    }
}

fn tidy(s: &str) -> String {
    let mut chars = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\u{ad}' | '\u{200b}'..='\u{200d}' | '\u{2060}' | '\u{feff}' | '\r' => {}
            '\u{2018}' | '\u{2019}' | '\u{201a}' | '\u{201b}' | '\u{2032}' | '`' | '\u{b4}' => {
                chars.push('\'')
            }
            '\u{201c}'..='\u{201f}' | '\u{2033}' | '\u{ab}' | '\u{bb}' => chars.push('"'),
            '\u{2010}'..='\u{2015}' | '\u{2212}' => chars.push('-'),
            '\u{fb00}' => chars.push_str("ff"),
            '\u{fb01}' => chars.push_str("fi"),
            '\u{fb02}' => chars.push_str("fl"),
            '\u{fb03}' => chars.push_str("ffi"),
            '\u{fb04}' => chars.push_str("ffl"),
            '\u{fb05}' | '\u{fb06}' => chars.push_str("st"),
            _ => chars.push(c),
        }
    }
    let mut out = String::with_capacity(chars.len());
    let mut rest = chars.trim();
    while let Some(i) = rest.find(char::is_whitespace) {
        out.push_str(&rest[..i]);
        let end = rest[i..]
            .find(|c: char| !c.is_whitespace())
            .map_or(rest.len(), |n| i + n);
        let breaks = rest[i..end].matches('\n').count();
        rest = &rest[end..];
        let split_word = breaks == 1
            && out.ends_with('-')
            && out[..out.len() - 1].ends_with(char::is_alphabetic)
            && rest.starts_with(char::is_lowercase);
        if split_word {
            out.pop();
        } else {
            out.push(if breaks > 1 { '\n' } else { ' ' });
        }
    }
    out.push_str(rest);
    out
}

/// Letters and other marks in lower case, each with its position. Spaces and
/// hyphens are kept only between digits, so "1 2" never equals "12".
fn canonical(s: &str) -> (Vec<char>, Vec<usize>) {
    let (mut out, mut at) = (Vec::new(), Vec::new());
    let mut gap: Option<(char, usize)> = None;
    for (i, c) in s.char_indices() {
        match c {
            '-' => gap = Some(('-', i)),
            c if c.is_whitespace() => gap = gap.or(Some((' ', i))),
            '\'' | '"' => {}
            c => {
                if let Some((g, pos)) = gap.take()
                    && c.is_ascii_digit()
                    && out.last().is_some_and(char::is_ascii_digit)
                {
                    out.push(g);
                    at.push(pos);
                }
                for l in c.to_lowercase() {
                    out.push(l);
                    at.push(i);
                }
            }
        }
    }
    (out, at)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str, quote: &str) -> bool {
        !Text::new(&[text.into()]).find(quote).is_empty()
    }

    #[test]
    fn layout_is_ignored_but_words_are_not() {
        assert!(found(
            "term of twelve (12)months",
            "Term of  twelve (12) months"
        ));
        assert!(found(
            "60 days\u{2019} writ-\nten notice",
            "60 days' written notice"
        ));
        assert!(found("a \u{fb01}xed term", "fixed term"));
        assert!(!found("60 days' notice", "60 days' written notice"));
        assert!(!found("anything", " "));
    }

    #[test]
    fn numbers_match_whole_only() {
        assert!(!found("12 months", "2 months"));
        assert!(!found("1.5 years", "5 years"));
        assert!(!found("1 2 months", "12 months"));
        assert!(!found("2026-03-01", "20260301"));
    }

    #[test]
    fn pages() {
        let t = Text::new(&["one".into(), "two".into(), "three".into()]);
        assert_eq!(t.page_at(t.find("two")[0].start), 2);
        assert_eq!(t.page_at(t.find("three")[0].start), 3);
        assert_eq!(t.page_at(0), 1);
    }
}
