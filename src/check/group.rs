//! Collects the facts behind each obligation, across a document and the later
//! letters that change it.

use super::{About, Question};
use crate::answers::Answer;
use crate::facts::{Document, FactType, Unclear};
use crate::verify::{Checked, Value, Verdict, VerifiedFact, verify};

/// A fact and the index of the document it came from.
pub(super) type Used = (usize, VerifiedFact);

pub(super) struct Group<'a> {
    pub(super) id: String,
    pub(super) root: usize,
    pub(super) docs: Vec<usize>,
    pub(super) facts: Vec<Used>,
    pub(super) unclear: Vec<&'a Unclear>,
    pub(super) questions: Vec<Question>,
    pub(super) notes: Vec<String>,
}

/// Groups facts by original document and obligation.
pub(super) fn build<'a>(
    docs: &'a [Document],
    checked: &[Checked],
    answers: &[Answer],
) -> Vec<Group<'a>> {
    let mut groups = outline(docs);
    for g in &mut groups {
        collect(g, docs, checked);
        let file = &docs[g.root].file;
        for a in answers {
            if a.file == *file && a.obligation_id == g.id {
                apply(g, a);
            }
        }
    }
    groups
}

/// The groups, without their facts.
pub(super) fn outline(docs: &[Document]) -> Vec<Group<'_>> {
    let mut groups: Vec<Group<'_>> = Vec::new();
    for (i, d) in docs.iter().enumerate() {
        let (root, problem) = root_of(docs, i);
        let ids = d
            .facts
            .iter()
            .map(|f| &f.obligation_id)
            .chain(d.unclear.iter().map(|u| &u.obligation_id));
        for id in ids {
            if !groups.iter().any(|g| g.root == root && g.id == *id) {
                groups.push(Group {
                    id: id.clone(),
                    root,
                    docs: vec![],
                    facts: vec![],
                    unclear: vec![],
                    questions: vec![],
                    notes: vec![],
                });
            }
            let g = groups
                .iter_mut()
                .find(|g| g.root == root && g.id == *id)
                .expect("just added");
            if let Some(p) = &problem
                && g.questions.is_empty()
            {
                g.questions.push(Question {
                    text: p.clone(),
                    options: vec![],
                    about: About::Nothing,
                });
            }
        }
    }
    for g in &mut groups {
        g.docs = (0..docs.len())
            .filter(|i| root_of(docs, *i).0 == g.root)
            .collect();
    }
    groups
}

/// Follows `amends` to the original document.
fn root_of(docs: &[Document], start: usize) -> (usize, Option<String>) {
    let mut at = start;
    for _ in 0..=docs.len() {
        let Some(name) = &docs[at].amends else {
            return (at, None);
        };
        match docs.iter().position(|d| d.file == *name) {
            Some(next) => at = next,
            None => {
                return (
                    at,
                    Some(format!(
                        "This changes \"{name}\", which wasn't checked. Can you add it?"
                    )),
                );
            }
        }
    }
    (
        start,
        Some("These documents say they change each other. Which one is the original?".into()),
    )
}

/// Later letters replace facts of the same type.
fn collect<'a>(g: &mut Group<'a>, docs: &'a [Document], checked: &[Checked]) {
    let mut found: Vec<Used> = Vec::new();
    for &i in &g.docs {
        g.unclear
            .extend(docs[i].unclear.iter().filter(|u| u.obligation_id == g.id));
        for f in docs[i].facts.iter().filter(|f| f.obligation_id == g.id) {
            found.push((i, verify(f, &checked[i])));
        }
    }
    let types: Vec<FactType> = found.iter().map(|(_, f)| f.fact_type).collect();
    for (n, t) in types.iter().enumerate() {
        if types[..n].contains(t) {
            continue;
        }
        let same: Vec<&Used> = found.iter().filter(|(_, f)| f.fact_type == *t).collect();
        let mut letters: Vec<usize> = same
            .iter()
            .map(|(i, _)| *i)
            .filter(|i| *i != g.root)
            .collect();
        letters.dedup();
        if letters.len() > 1 {
            g.questions.push(Question {
                text: format!(
                    "More than one letter changes the {}. Which is the newest?",
                    t.label()
                ),
                options: letters.iter().map(|i| docs[*i].file.clone()).collect(),
                about: About::Fact(*t),
            });
        }
        let source = letters.first().copied().unwrap_or(g.root);
        let mut current = same.into_iter().filter(|(i, _)| *i == source);
        let Some(first) = current.next() else {
            continue;
        };
        let mut best = first;
        for other in current {
            if other.1.value != first.1.value {
                let options = [first, other]
                    .into_iter()
                    .map(|(_, f)| f.value.map_or(String::new(), |v| v.to_string()));
                g.questions.push(Question {
                    text: format!(
                        "Two different values were reported for the {}. Which is right?",
                        t.label()
                    ),
                    options: options.collect(),
                    about: About::Fact(*t),
                });
            } else if !best.1.confirmed() {
                best = other;
            }
        }
        g.facts.push(best.clone());
    }
}

/// Puts the user's answer in place of the fact it is about.
fn apply(g: &mut Group<'_>, a: &Answer) {
    let Some(value) = a.value() else {
        return;
    };
    let t = a.fact_type;
    let label = t.label();
    let about = About::Fact(t);
    let asked = g.questions.iter().any(|q| q.about == about);
    let mut fact = VerifiedFact {
        fact_type: t,
        value: Some(value),
        verdict: Verdict::Answered,
        span: None,
        quote: value.to_string(),
        page: None,
    };
    let mut source = g.root;
    let old = g.facts.iter().position(|(_, f)| f.fact_type == t);
    if let Some((from, old)) = old.map(|i| &g.facts[i]) {
        match &old.verdict {
            Verdict::Ambiguous(options) if !asked => {
                if !matches!(value, Value::Date(d) if options.contains(&d)) {
                    g.notes.push(format!(
                        "Your answer for the {label}, {value}, isn't one of the dates it can be."
                    ));
                    return;
                }
            }
            // The document says the same and nothing was asked, so nothing depends on the answer.
            Verdict::Confirmed if !asked && g.unclear.is_empty() && old.value == Some(value) => {
                return;
            }
            _ => {
                if let Some(v) = old.value.filter(|v| *v != value) {
                    g.notes.push(format!(
                        "Your answer for the {label} is used instead of \"{v}\", which was reported from the document."
                    ));
                }
            }
        }
        // The document's own words still show where the value comes from.
        let ambiguous = matches!(old.verdict, Verdict::Ambiguous(_)) && !asked;
        if ambiguous || old.value == Some(value) {
            source = *from;
            fact.span.clone_from(&old.span);
            fact.quote.clone_from(&old.quote);
            fact.page = old.page;
        }
    }
    g.questions.retain(|q| q.about != about);
    g.facts.retain(|(_, f)| f.fact_type != t);
    g.facts.push((source, fact));
}

/// True if this obligation's quotes overlap another's in the same document, so
/// facts from two terms may have been swapped.
pub(super) fn mixed_up(groups: &[Group<'_>], me: usize) -> bool {
    let hull = |g: &Group<'_>, doc: usize| {
        let spans = g
            .facts
            .iter()
            .filter(|(i, _)| *i == doc)
            .filter_map(|(_, f)| f.span.clone());
        spans.reduce(|a, b| a.start.min(b.start)..a.end.max(b.end))
    };
    groups.iter().enumerate().any(|(n, other)| {
        n != me
            && other.root == groups[me].root
            && groups[me]
                .docs
                .iter()
                .any(|d| match (hull(&groups[me], *d), hull(other, *d)) {
                    (Some(a), Some(b)) => a.start < b.end && b.start < a.end,
                    _ => false,
                })
    })
}
