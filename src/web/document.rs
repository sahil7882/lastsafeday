//! The documents behind a result: their own text, with the quotes marked.

use super::Results;
use crate::check::{About, Outcome};
use crate::facts::Document;
use crate::read::{self, Content};
use crate::text::{self, Text};
use crate::{folder, redact};
use std::ops::Range;

pub struct Shown {
    pub name: String,
    /// Why there is no text or picture to look at, if so.
    pub note: Option<String>,
    /// The number of the photo in its address.
    pub photo: Option<usize>,
    pub pages: Vec<Page>,
}

pub struct Page {
    /// Only for PDFs.
    pub number: Option<usize>,
    pub note: Option<&'static str>,
    pub parts: Vec<Part>,
}

/// A piece of the text, marked or not.
pub struct Part {
    pub text: String,
    pub marked: bool,
    /// Belongs to the fact that decides the date.
    pub main: bool,
    /// The facts whose quote starts here, for links to it.
    pub quotes: Vec<usize>,
}

/// The documents of a result, the one with the deciding fact first.
fn documents<'a>(r: &'a Results, o: &'a Outcome) -> Vec<(&'a Document, bool)> {
    let Some(facts) = &r.facts else {
        return vec![];
    };
    let private = redact::private(&facts.documents);
    let mut found: Vec<(&Document, bool)> = Vec::new();
    let names = o.evidence.iter().map(|e| &e.file).chain([&o.file]);
    for name in names {
        let i = facts.documents.iter().position(|d| d.file == *name);
        if let Some(i) = i.filter(|_| found.iter().all(|(d, _)| d.file != *name)) {
            found.push((&facts.documents[i], private[i]));
        }
    }
    found
}

pub fn show(r: &Results, o: &Outcome) -> Vec<Shown> {
    let all = documents(r, o);
    let all = all.iter().enumerate();
    all.map(|(number, (d, private))| one(r, o, d, *private, number))
        .collect()
}

fn one(r: &Results, o: &Outcome, d: &Document, private: bool, number: usize) -> Shown {
    let mut shown = Shown {
        name: d.file.clone(),
        note: None,
        photo: None,
        pages: vec![],
    };
    let source = folder::quietly(|| read::read(&r.folder, &d.file));
    match source.content {
        Content::Text(pages) => {
            let quotes: Vec<(usize, &str)> = o
                .evidence
                .iter()
                .enumerate()
                .filter(|(_, e)| e.file == d.file)
                .map(|(i, e)| (i, e.quote.as_str()))
                .collect();
            let main = main_fact(o);
            for (i, page) in pages.iter().enumerate() {
                let page = if private {
                    redact::id_numbers(&Text::new(std::slice::from_ref(page)).clean)
                } else {
                    page.trim().to_string()
                };
                let scanned = source.scanned.contains(&i);
                shown.pages.push(Page {
                    number: source.paged.then_some(i + 1),
                    note: scanned.then_some("This page is a picture. Open the file to see it."),
                    parts: mark(&page, &quotes, main),
                });
            }
            // A link can only go to one place, so the first one gets it.
            let mut seen = Vec::new();
            for part in shown.pages.iter_mut().flat_map(|p| &mut p.parts) {
                part.quotes.retain(|q| !seen.contains(q));
                seen.extend(&part.quotes);
            }
        }
        Content::Photo if private => {
            shown.note = Some("The photo isn't shown, because it can contain an ID number.".into());
        }
        Content::Photo if kind(&d.file).is_some() => shown.photo = Some(number),
        Content::Photo => {
            shown.note =
                Some("Browsers can't show this kind of photo. Open the file to see it.".into());
        }
        Content::Scan => {
            shown.note =
                Some("This is a scan, so it has no text to show. Open the file to see it.".into());
        }
        Content::Unreadable(why) => {
            shown.note = Some(format!("The program couldn't read this file: {why}."));
        }
    }
    shown
}

/// The fact to look at first: the one a question is about, or else the one that
/// decides the date.
pub fn main_fact(o: &Outcome) -> usize {
    let asked = o.question.as_ref().and_then(|q| match q.about {
        About::Fact(t) => o.evidence.iter().position(|e| e.label == t.label()),
        _ => None,
    });
    asked.unwrap_or(0)
}

/// Cuts a text at its quotes. Quotes that overlap become one mark.
fn mark(text: &str, quotes: &[(usize, &str)], main: usize) -> Vec<Part> {
    let mut found: Vec<(Range<usize>, usize)> = quotes
        .iter()
        .flat_map(|(i, q)| text::find(text, q).into_iter().map(move |r| (r, *i)))
        .collect();
    found.sort_by_key(|(r, i)| (r.start, r.end, *i));
    let mut marks: Vec<(Range<usize>, Vec<usize>)> = Vec::new();
    for (r, i) in found {
        match marks.last_mut() {
            Some((last, all)) if r.start < last.end => {
                last.end = last.end.max(r.end);
                all.push(i);
            }
            _ => marks.push((r, vec![i])),
        }
    }
    let part = |text: &str, quotes: Vec<usize>| Part {
        text: text.to_string(),
        marked: !quotes.is_empty(),
        main: quotes.contains(&main),
        quotes,
    };
    let mut parts = Vec::new();
    let mut at = 0;
    for (r, quotes) in marks {
        parts.push(part(&text[at..r.start], vec![]));
        parts.push(part(&text[r.clone()], quotes));
        at = r.end;
    }
    parts.push(part(&text[at..], vec![]));
    parts.retain(|p| !p.text.is_empty());
    parts
}

/// A photo and its type. Not for IDs, where it would show the number.
pub fn photo(r: &Results, o: &Outcome, number: usize) -> Option<(&'static str, Vec<u8>)> {
    let documents = documents(r, o);
    let (d, private) = documents.get(number)?;
    let kind = kind(&d.file)?;
    // Reading it first makes sure that the file is inside the folder.
    let source = read::read(&r.folder, &d.file);
    if *private || !matches!(source.content, Content::Photo) {
        return None;
    }
    Some((kind, std::fs::read(r.folder.join(&d.file)).ok()?))
}

fn kind(file: &str) -> Option<&'static str> {
    let (_, extension) = file.rsplit_once('.')?;
    Some(match extension.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_are_marked_in_the_original_lines() {
        let text = "Rules\nGive 60 days\u{2019}\nnotice before the end. Pay on time.";
        let parts = mark(
            text,
            &[
                (0, "60 days' notice"),
                (1, "notice before the end"),
                (2, "not there"),
            ],
            0,
        );
        let got: Vec<_> = parts
            .iter()
            .map(|p| (p.text.as_str(), p.main, p.quotes.clone()))
            .collect();
        assert_eq!(
            got,
            [
                ("Rules\nGive ", false, vec![]),
                ("60 days\u{2019}\nnotice before the end", true, vec![0, 1]),
                (". Pay on time.", false, vec![])
            ]
        );
    }

    #[test]
    fn nothing_is_lost_without_quotes() {
        let parts = mark("All of it", &[], 0);
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].text, "All of it");
        assert!(mark("", &[(0, "x")], 0).is_empty());
    }
}
