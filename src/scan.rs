//! Finds the documents in a folder and has the AI read them one by one.

mod letters;
mod quotes;

use crate::ai::{Reader, Reading};
use crate::facts::{Document, FactsFile, Kind, Unclear};
use crate::read::{self, Content};
use crate::redact;
use anyhow::{Context, Result, anyhow, ensure};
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
/// shows up in the results. `progress` is asked before each one, and returns
/// false to stop. Then there is no result.
pub fn scan(
    folder: &Path,
    files: &[String],
    ai: &dyn Reader,
    progress: &dyn Fn(usize, &str) -> bool,
) -> Option<FactsFile> {
    let mut documents = Vec::new();
    let mut letters = Vec::new();
    for (i, file) in files.iter().enumerate() {
        if !progress(i + 1, file) {
            return None;
        }
        let mut source = read::read(folder, file);
        let path = folder.join(file);
        let copied = match &source.content {
            Content::Photo => Some(copy_photo(&path, ai)),
            Content::Scan => Some(copy_pages(&path, &source.scanned, ai)),
            Content::Text(pages) if !source.scanned.is_empty() => {
                // If this fails, the text is still used. `check` says which
                // pages are pictures either way.
                let copy = copy_pages(&path, &source.scanned, ai);
                copy.ok().map(|c| Ok(add(pages, &source.scanned, &c)))
            }
            _ => None,
        };
        if let Some(copied) = copied {
            if copied.is_ok() {
                source.scanned.clear();
            }
            source.content = match copied {
                Ok(pages) => Content::Text(pages),
                Err(e) => Content::Unreadable(format!("the text couldn't be copied from it: {e}")),
            };
        }
        let text = read::printable(file, &source);
        let reading = match source.content.clone() {
            Content::Text(_) => ai
                .read(&text)
                .map(|mut r| {
                    quotes::repair(source, &mut r);
                    r
                })
                .map_err(|e| format!("the AI couldn't read it: {e}")),
            Content::Unreadable(why) => Err(why),
            Content::Photo | Content::Scan => Err("it has no text".into()),
        };
        let changes = reading.as_ref().is_ok_and(|r| r.changes_another);
        letters.push(letters::Signs::new(&text, changes));
        documents.push(reading.map_or_else(|why| not_read(file, &why), |r| document(file, r)));
    }
    letters::link(&mut documents, &letters);
    let mut facts = FactsFile { documents };
    redact::facts(&mut facts);
    Some(facts)
}

/// The copy is only used to report facts. `check` looks at the file again, so
/// nothing in it is ever confirmed.
fn copy_photo(path: &Path, ai: &dyn Reader) -> Result<Vec<String>> {
    let heic = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("heic"));
    ensure!(!heic, "scan can't open HEIC photos. Save it as JPEG");
    let photo = std::fs::read(path)?;
    copy(vec![vec![photo]], ai)
}

fn add(pages: &[String], scanned: &[usize], copied: &[String]) -> Vec<String> {
    let mut pages = pages.to_vec();
    for (i, text) in scanned.iter().zip(copied) {
        pages[*i] += &format!("\n{text}");
    }
    pages
}

/// All pages or none: a page that is left out could have the date that matters.
fn copy_pages(path: &Path, scanned: &[usize], ai: &dyn Reader) -> Result<Vec<String>> {
    copy(
        read::page_pictures(path, scanned).map_err(|why| anyhow!(why))?,
        ai,
    )
}

fn copy(pages: Vec<Vec<Vec<u8>>>, ai: &dyn Reader) -> Result<Vec<String>> {
    let pages = pages
        .iter()
        .map(|images| {
            let texts: Result<Vec<String>> = images.iter().map(|i| ai.copy(i)).collect();
            Ok(texts?.join("\n"))
        })
        .collect::<Result<Vec<String>>>()?;
    ensure!(
        pages.iter().any(|p| !p.trim().is_empty()),
        "no text was found in it"
    );
    Ok(pages)
}

fn document(file: &str, r: Reading) -> Document {
    Document {
        file: file.into(),
        kind: r.kind,
        title: r.title,
        other_party: r.other_party,
        language: r.language,
        amends: None,
        facts: r.facts,
        unclear: vec![],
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
