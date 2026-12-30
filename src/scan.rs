//! Finds the documents in a folder and has the AI read them one by one.

mod letters;
mod memory;
mod quotes;

use crate::ai::{Reader, Reading, Stop};
use crate::facts::{Document, FactsFile, Kind, NOT_READ, Unclear};
use crate::read::{self, Content};
use crate::redact;
use anyhow::{Context, Result, anyhow, ensure};
pub use memory::{File, Plan, State};
use memory::{Known, Look};
use std::path::Path;

const TYPES: &[&str] = &[
    "pdf", "docx", "txt", "md", "jpg", "jpeg", "png", "webp", "gif", "heic",
];
/// Documents that people have, but that the program can't read.
const OTHER_TYPES: &[&str] = &["doc", "docm", "odt", "rtf", "pages", "tif", "tiff", "bmp"];
/// More than this is probably the wrong folder, such as the home folder.
pub const MAX_FILES: usize = 100;
/// Files of any kind, because looking at a whole disk takes minutes.
const MAX_ENTRIES: usize = 20_000;

/// Supported files in the folder and below, as paths relative to it. Hidden
/// folders, links and our own results are left out.
pub fn find(folder: &Path) -> Result<Vec<String>> {
    Ok(list(folder)?.0)
}

/// The supported files, and documents of other types.
fn list(folder: &Path) -> Result<(Vec<String>, Vec<String>)> {
    let mut found = Vec::new();
    let mut others = Vec::new();
    let mut open = vec![folder.to_path_buf()];
    let mut seen = 0;
    while let Some(dir) = open.pop() {
        let entries =
            std::fs::read_dir(&dir).with_context(|| format!("can't open {}", dir.display()))?;
        for entry in entries {
            let entry = entry?;
            seen += 1;
            ensure!(
                seen <= MAX_ENTRIES,
                "there are too many files in {}. Choose a smaller folder",
                folder.display()
            );
            let name = entry.file_name().to_string_lossy().into_owned();
            let kind = entry.file_type()?;
            if name.starts_with('.') || name == "lastsafeday" {
                continue;
            }
            if kind.is_dir() {
                open.push(entry.path());
            } else if kind.is_file() && (supported(&name) || is_type(&name, OTHER_TYPES)) {
                let path = entry.path();
                let relative = path.strip_prefix(folder)?.to_string_lossy();
                let relative = relative.replace('\\', "/");
                if supported(&name) {
                    found.push(relative);
                } else {
                    others.push(relative);
                }
                ensure!(
                    found.len() <= MAX_FILES && others.len() <= MAX_FILES,
                    "there are more than {MAX_FILES} documents in {}. Choose a smaller folder",
                    folder.display()
                );
            }
        }
    }
    found.sort();
    others.sort();
    // The user may have saved it as PDF and kept the old file.
    let stem = |name: &str| {
        Path::new(name)
            .with_extension("")
            .to_string_lossy()
            .to_lowercase()
    };
    others.retain(|o| found.iter().all(|f| stem(f) != stem(o)));
    Ok((found, others))
}

pub fn supported(name: &str) -> bool {
    is_type(name, TYPES)
}

fn is_type(name: &str, types: &[&str]) -> bool {
    let path = Path::new(name);
    // Word makes a file such as "~$lease.docx" while a document is open.
    let lock = path
        .file_name()
        .is_some_and(|n| n.to_string_lossy().starts_with("~$"));
    let ending = path.extension().map(|e| e.to_string_lossy().to_lowercase());
    !lock && ending.is_some_and(|e| types.contains(&e.as_str()))
}

/// Becomes a question, so that nobody thinks the document was checked.
fn other_type(file: &str) -> Document {
    let ending = Path::new(file).extension().unwrap_or_default();
    let ending = ending.to_string_lossy().to_lowercase();
    not_read(
        file,
        &format!("the program can't read .{ending} files. Save it as PDF, and read again"),
    )
}

/// Compares the documents in the folder with those that were read before.
/// `everything` reads all of them again.
pub fn plan(folder: &Path, everything: bool) -> Result<Plan> {
    Ok(memory::plan(folder, list(folder)?, everything, Look::Whole))
}

/// The same, but faster and only good enough to show it.
pub fn look(folder: &Path) -> Result<Plan> {
    Ok(memory::plan(folder, list(folder)?, false, Look::Quick))
}

/// The same, but only good enough to count the documents. It must not be used to read
/// them.
pub fn count(folder: &Path) -> Result<Plan> {
    Ok(memory::plan(folder, list(folder)?, false, Look::Count))
}

/// New facts that aren't saved yet.
#[derive(Debug)]
pub struct Scanned {
    facts: FactsFile,
    documents: Vec<Known>,
    others: Vec<String>,
}

impl Scanned {
    pub fn save(self, folder: &Path) -> Result<()> {
        memory::save(folder, &self.facts, self.documents, self.others)
    }
}

/// Reads the documents of the plan. One that can't be read becomes a question, so
/// it still shows up in the results. `progress` is asked before each one, and
/// returns false to stop. Then there is no result. Without an AI, nothing new is
/// read. An error means that nothing can be read anymore.
pub fn scan(
    folder: &Path,
    plan: &Plan,
    ai: Option<&dyn Reader>,
    progress: &dyn Fn(usize, &str) -> bool,
) -> Result<Option<Scanned>> {
    let mut known = Vec::new();
    let mut signs = Vec::new();
    let mut n = 0;
    for f in &plan.files {
        let (k, text) = if let Some(k) = &f.known {
            let mut k = k.clone();
            k.document.file.clone_from(&f.name);
            k.mark = f.mark.clone();
            let text = k.copied.clone();
            let from_file = || read::printable(&f.name, &read::read(folder, &f.name));
            (k, text.unwrap_or_else(from_file))
        } else {
            n += 1;
            if !progress(n, &f.name) {
                return Ok(None);
            }
            one(folder, f, ai)?
        };
        signs.push(letters::Signs::new(&text, k.changes));
        known.push(k);
    }
    let mut documents: Vec<Document> = known.iter().map(|k| k.document.clone()).collect();
    letters::link(&mut documents, &signs);
    // What is remembered has no links yet. But they decide which documents may
    // have an ID number.
    let mut plain = FactsFile {
        documents: known.iter().map(|k| k.document.clone()).collect(),
    };
    for (d, linked) in plain.documents.iter_mut().zip(&documents) {
        d.amends.clone_from(&linked.amends);
    }
    redact::facts(&mut plain);
    for (k, mut d) in known.iter_mut().zip(plain.documents) {
        d.amends = None;
        k.document = d;
    }
    documents.extend(plan.others.iter().map(|name| other_type(name)));
    let mut facts = FactsFile { documents };
    redact::facts(&mut facts);
    Ok(Some(Scanned {
        facts,
        documents: known,
        others: plan.others.clone(),
    }))
}

/// Reads one document. Returns it with its text.
fn one(folder: &Path, f: &File, ai: Option<&dyn Reader>) -> Result<(Known, String)> {
    let file = &f.name;
    let known = |document, changes, copied, complete| Known {
        mark: f.mark.clone(),
        document,
        changes,
        copied,
        complete,
    };
    let Some(ai) = ai else {
        let d = not_read(file, "there is no model to read it");
        return Ok((known(d, false, None, false), String::new()));
    };
    let mut source = read::read(folder, file);
    let path = folder.join(file);
    // The user agreed to send what was listed. Reading many documents takes a while.
    if !f.mark.still(&path) {
        let d = not_read(file, "it changed after the reading started. Read it again");
        return Ok((known(d, false, None, false), String::new()));
    }
    let mut complete = true;
    let copied = match &source.content {
        Content::Photo => Some(goes_on(copy_photo(&path, ai))?),
        Content::Scan => Some(goes_on(copy_pages(&path, &source.scanned, ai))?),
        Content::Text(pages) if !source.scanned.is_empty() => {
            // If this fails, the text is still used. `check` says which
            // pages are pictures either way.
            let copy = goes_on(copy_pages(&path, &source.scanned, ai))?;
            complete = copy.is_ok();
            copy.ok().map(|c| Ok(add(pages, &source.scanned, &c)))
        }
        _ => None,
    };
    let from_pictures = copied.is_some();
    if let Some(copied) = copied {
        if copied.is_ok() {
            source.scanned.clear();
        }
        source.content = match copied {
            Ok(pages) => Content::Text(pages),
            Err(e) => Content::Unreadable(format!("the text couldn't be copied from it: {e}")),
        };
    }
    let mut text = read::printable(file, &source);
    let reading = match source.content.clone() {
        Content::Text(_) => goes_on(ai.read(&text))?
            .map(|mut r| {
                quotes::repair(source, &mut r);
                r
            })
            .map_err(|e| format!("the AI couldn't read it: {e}")),
        Content::Unreadable(why) => Err(why),
        Content::Photo | Content::Scan => Err("it has no text".into()),
    };
    if from_pictures {
        // The same text as later, when it is remembered.
        text = redact::id_numbers(&text);
    }
    let copied = from_pictures.then(|| text.clone());
    let changes = reading.as_ref().is_ok_and(|r| r.changes_another);
    complete &= reading.is_ok();
    let document = reading.map_or_else(|why| not_read(file, &why), |r| document(file, r));
    Ok((known(document, changes, copied, complete), text))
}

/// Separates an error about one document from one that ends the reading.
fn goes_on<T>(result: Result<T>) -> Result<Result<T>> {
    match result {
        Err(e) if e.is::<Stop>() => Err(e),
        other => Ok(other),
    }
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
            obligation_id: NOT_READ.into(),
            question: format!("This document wasn't read: {why}. Does it have a deadline?"),
            quote: String::new(),
            page: None,
            options: vec![],
        }],
    }
}
