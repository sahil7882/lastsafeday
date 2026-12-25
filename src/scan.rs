//! Finds the documents in a folder and has the AI read them one by one.

mod letters;
mod quotes;

use crate::ai::Reading;
use crate::facts::{Document, FactsFile, Kind, Unclear};
use crate::read::{self, Content};
use crate::redact;
use anyhow::{Context, Result, ensure};
use std::path::Path;

const TYPES: &[&str] = &[
    "pdf", "docx", "txt", "md", "jpg", "jpeg", "png", "webp", "gif", "heic",
];
/// More than this is probably the wrong folder, such as the home folder.
const MAX_FILES: usize = 100;

/// Supported files in the folder and below, as paths relative to it. Hidden
/// folders, links and our own results are left out.
pub fn find(folder: &Path) -> Result<Vec<String>> {
    let mut found = Vec::new();
    let mut open = vec![folder.to_path_buf()];
    while let Some(dir) = open.pop() {
        let entries =
            std::fs::read_dir(&dir).with_context(|| format!("can't open {}", dir.display()))?;
        for entry in entries {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let kind = entry.file_type()?;
            if name.starts_with('.') || name == "lastsafeday" {
                continue;
            }
            if kind.is_dir() {
                open.push(entry.path());
            } else if kind.is_file() && supported(&name) {
                let path = entry.path();
                let relative = path.strip_prefix(folder)?.to_string_lossy();
                found.push(relative.replace('\\', "/"));
                ensure!(
                    found.len() <= MAX_FILES,
                    "there are more than {MAX_FILES} documents in {}. Choose a smaller folder",
                    folder.display()
                );
            }
        }
    }
    found.sort();
    Ok(found)
}

fn supported(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|e| TYPES.contains(&e.to_string_lossy().to_lowercase().as_str()))
}

/// Reads every document. One that can't be read becomes a question, so it still
/// shows up in the results.
pub fn scan(
    folder: &Path,
    files: &[String],
    ai: &dyn Fn(&str) -> Result<Reading>,
    progress: &dyn Fn(usize, &str),
) -> FactsFile {
    let mut documents = Vec::new();
    let mut letters = Vec::new();
    for (i, file) in files.iter().enumerate() {
        progress(i + 1, file);
        let source = read::read(folder, file);
        let text = read::printable(file, &source);
        let reading = match source.content.clone() {
            Content::Text(_) => ai(&text)
                .map(|mut r| {
                    quotes::repair(source, &mut r);
                    r
                })
                .map_err(|e| format!("the AI couldn't read it: {e}")),
            Content::Photo => Err("scan can't read photos yet".into()),
            Content::Scan => Err("it is a scan without text, which scan can't read yet".into()),
            Content::Unreadable(why) => Err(why),
        };
        let changes = reading.as_ref().is_ok_and(|r| r.changes_another);
        letters.push(letters::Signs::new(&text, changes));
        documents.push(reading.map_or_else(|why| not_read(file, &why), |r| document(file, r)));
    }
    letters::link(&mut documents, &letters);
    FactsFile { documents }
}

fn document(file: &str, r: Reading) -> Document {
    let mut d = Document {
        file: file.into(),
        kind: r.kind,
        title: r.title,
        other_party: r.other_party,
        language: r.language,
        amends: None,
        facts: r.facts,
        unclear: vec![],
    };
    if d.kind == Kind::Id {
        hide_numbers(&mut d);
    }
    d
}

/// The facts are saved, so an ID number mustn't be in them.
fn hide_numbers(d: &mut Document) {
    let hide = |s: &mut String| *s = redact::id_numbers(s);
    hide(&mut d.title);
    d.other_party.iter_mut().for_each(hide);
    for f in &mut d.facts {
        hide(&mut f.obligation_id);
        hide(&mut f.quote);
        hide(&mut f.value);
    }
}

fn not_read(file: &str, why: &str) -> Document {
    Document {
        file: file.into(),
        kind: Kind::Other,
        title: file.into(),
        other_party: None,
        language: "en".into(),
        amends: None,
        facts: vec![],
        unclear: vec![Unclear {
            obligation_id: "not-read".into(),
            question: format!("This document wasn't read: {why}. Does it have a deadline?"),
            quote: String::new(),
            page: None,
            options: vec![],
        }],
    }
}
