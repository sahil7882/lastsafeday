//! Adds documents to the open folder. A file that is there is never replaced, and
//! the name of a new one is never trusted.

use super::App;
use crate::scan;
use anyhow::{Context, Result, bail, ensure};
use axum::extract::multipart::Field;
use axum::extract::{Multipart, State};
use axum::response::Redirect;
use std::io::{ErrorKind, Write};
use std::path::Path;
use std::sync::{Arc, PoisonError};

const LARGEST: usize = 50 * 1024 * 1024;

/// What happened to the files, shown once.
#[derive(Default)]
pub struct Added {
    pub added: usize,
    /// Names that were changed, and files that were there already.
    pub notes: Vec<String>,
    /// What couldn't be added, and why.
    pub problems: Vec<String>,
}

pub async fn upload(State(app): State<Arc<App>>, mut form: Multipart) -> Redirect {
    let folder = app.folder();
    let mut room = scan::MAX_FILES.saturating_sub(scan::find(&folder).map_or(0, |f| f.len()));
    let mut all = Added::default();
    loop {
        let field = match form.next_field().await {
            Ok(Some(field)) => field,
            Ok(None) => break,
            Err(_) => {
                all.problems
                    .push("The files didn't arrive completely. Try again.".into());
                break;
            }
        };
        let sent = field.file_name().unwrap_or_default().to_string();
        // An empty form has one file without a name.
        if sent.is_empty() {
            continue;
        }
        let result = match read(field).await {
            Ok(bytes) => add(&folder, &sent, &bytes, room),
            Err(e) => Err(e),
        };
        match result {
            Ok(Saved::As(name)) => {
                all.added += 1;
                room -= 1;
                if name != last_part(&sent) {
                    all.notes.push(format!(
                        "There is another {} in the folder, so the new one is {name}.",
                        last_part(&sent)
                    ));
                }
            }
            Ok(Saved::Known(name)) => all.notes.push(format!("{name} is already in the folder.")),
            Err(e) => all.problems.push(format!("{}: {e:#}", last_part(&sent))),
        }
    }
    *app.added.lock().unwrap_or_else(PoisonError::into_inner) = Some(all);
    Redirect::to("read")
}

/// Reads all of it even if it's too large, because the next file comes after it.
async fn read(mut field: Field<'_>) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut size = 0;
    while let Some(part) = field.chunk().await.context("it didn't arrive completely")? {
        size += part.len();
        if size <= LARGEST {
            bytes.extend_from_slice(&part);
        } else {
            bytes = Vec::new();
        }
    }
    ensure!(size > 0, "it is empty");
    ensure!(size <= LARGEST, "it is larger than 50 MB");
    Ok(bytes)
}

enum Saved {
    As(String),
    /// The same document has this name already.
    Known(String),
}

fn add(folder: &Path, sent: &str, bytes: &[u8], room: usize) -> Result<Saved> {
    let name = last_part(sent);
    ensure!(
        scan::supported(name),
        "only PDF, Word, text files and photos can be read"
    );
    ensure!(
        usable(name),
        "this name can't be used. Rename the file first"
    );
    let (stem, kind) = name.rsplit_once('.').context("it has no type")?;
    for n in 1..=scan::MAX_FILES + 1 {
        let name = if n == 1 {
            name.to_string()
        } else {
            format!("{stem} ({n}).{kind}")
        };
        let path = folder.join(&name);
        if std::fs::read(&path).is_ok_and(|old| old == bytes) {
            return Ok(Saved::Known(name));
        }
        if path.symlink_metadata().is_ok() {
            continue;
        }
        ensure!(
            room > 0,
            "the folder can't have more than {} documents",
            scan::MAX_FILES
        );
        let mut new = std::fs::File::options();
        // Fails if the file has come up in the meantime.
        let mut file = match new.write(true).create_new(true).open(&path) {
            Ok(file) => file,
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => bail!("it can't be saved in the folder: {e}"),
        };
        if let Err(e) = file.write_all(bytes) {
            drop(file);
            // Half a document could have half of the dates.
            let _ = std::fs::remove_file(&path);
            bail!("it can't be saved in the folder: {e}");
        }
        return Ok(Saved::As(name));
    }
    bail!("there are too many files with this name")
}

/// Some browsers send a path.
fn last_part(sent: &str) -> &str {
    sent.rsplit(['/', '\\']).next().unwrap_or(sent)
}

/// Works on every system, also when the folder is copied to another one.
fn usable(name: &str) -> bool {
    const TAKEN: [&str; 6] = ["con", "prn", "aux", "nul", "com", "lpt"];
    let stem = name.split('.').next().unwrap_or(name).trim().to_lowercase();
    let device = TAKEN.contains(&stem.trim_end_matches(|c: char| c.is_ascii_digit()));
    let strange = |c: char| c.is_control() || "<>:\"|?*".contains(c);
    !device && !name.starts_with('.') && !name.contains(strange) && name.len() <= 200
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_that_some_system_cannot_use_are_refused() {
        for good in [
            "a.pdf",
            "Müller & Söhne (2).txt",
            "契約.pdf",
            "contract.v2.pdf",
            "Conrad.txt",
        ] {
            assert!(usable(good), "{good}");
        }
        for bad in [
            "con.pdf",
            "COM1.txt",
            "nul.tar.txt",
            ".a.txt",
            "a|b.txt",
            "a\u{7}.txt",
        ] {
            assert!(!usable(bad), "{bad}");
        }
        assert!(!usable(&format!("{}.txt", "a".repeat(200))));
    }
}
