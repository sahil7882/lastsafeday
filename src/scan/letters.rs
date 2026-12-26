//! Connects a letter with the contract it changes. The AI reads one document at a
//! time, so it can't do this, and a letter that is missed leaves an old date.

use crate::facts::{Document, Unclear};
use crate::redact;
use regex::Regex;
use std::collections::BTreeSet;
use std::sync::LazyLock;

static CHANGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(?:amend(?:s|ed|ing|ment|ments)?|addendum|chang(?:e|es|ed|ing) (?:to|in|of) (?:your|the|our|this)|(?:following|agreed|these) changes?|replaces|variation (?:to|of)|supersedes?|varied)\b",
    )
    .expect("valid pattern")
});

/// What suggests that a document changes another one.
pub(super) struct Signs {
    text: String,
    /// The AI says so.
    ai: bool,
    /// Its own words say so.
    words: bool,
}

impl Signs {
    pub(super) fn new(text: &str, ai: bool) -> Self {
        let text = simple(text);
        Self {
            words: CHANGE.is_match(&text),
            text,
            ai,
        }
    }
    fn any(&self) -> bool {
        self.ai || self.words
    }
}

fn simple(s: &str) -> String {
    let words: Vec<&str> = s.split_whitespace().collect();
    words.join(" ").to_lowercase()
}

/// Links a letter only if everything fits. If something is missing, it asks, both
/// in the letter's result and in those of the contracts it may change.
pub(super) fn link(docs: &mut [Document], signs: &[Signs]) {
    for i in (0..docs.len()).filter(|i| signs[*i].any()) {
        let related: Vec<usize> = (0..docs.len())
            .filter(|j| *j != i && same_party(docs, signs, i, *j))
            .collect();
        let sure = signs[i].ai && signs[i].words;
        if let ([one], true) = (related.as_slice(), sure)
            && !signs[*one].any()
            && let ([id], true) = (ids(&docs[*one]).as_slice(), ids(&docs[i]).len() <= 1)
        {
            docs[i].amends = Some(docs[*one].file.clone());
            for f in &mut docs[i].facts {
                f.obligation_id.clone_from(id);
            }
            continue;
        }
        if related.is_empty() && !sure {
            continue;
        }
        ask(
            &mut docs[i],
            "This may change another document. Compare the two. Which date applies?".into(),
        );
        let letter = docs[i].file.clone();
        for j in related {
            ask(
                &mut docs[j],
                format!(
                    "\"{letter}\" may change this document. Compare the two. Which date applies?"
                ),
            );
        }
    }
}

/// True if one document's company is named in both, or if neither names one.
fn same_party(docs: &[Document], signs: &[Signs], i: usize, j: usize) -> bool {
    let parties: Vec<[String; 2]> = [i, j]
        .iter()
        .filter_map(|n| docs[*n].other_party.as_deref())
        // Text that was copied from a picture has no long numbers anymore.
        .map(|p| [simple(p), simple(&redact::id_numbers(p))])
        .filter(|[p, _]| p.chars().count() >= 3)
        .collect();
    if parties.is_empty() {
        return !docs[j].facts.is_empty();
    }
    parties.iter().any(|names| {
        [i, j]
            .iter()
            .all(|n| names.iter().any(|p| signs[*n].text.contains(p)))
    })
}

fn ids(d: &Document) -> Vec<String> {
    let ids: BTreeSet<&String> = d.facts.iter().map(|f| &f.obligation_id).collect();
    ids.into_iter().cloned().collect()
}

fn ask(d: &mut Document, question: String) {
    let mut to = ids(d);
    if to.is_empty() {
        to.push("changes".into());
    }
    for obligation_id in to {
        d.unclear.push(Unclear {
            obligation_id,
            question: question.clone(),
            quote: String::new(),
            page: None,
            options: vec![],
        });
    }
}
