//! Made-up documents with ready-made facts, so the program can be tried without an AI.

use anyhow::{Context, Result};
use jiff::civil::Date;
use std::path::{Path, PathBuf};

/// The demo always runs on this day, so its dates never go stale.
pub const TODAY: Date = Date::constant(2026, 12, 23);

macro_rules! documents {
    ($($name:literal),+ $(,)?) => {
        &[$(($name, include_bytes!(concat!("../examples/documents/", $name)))),+]
    };
}

const DOCUMENTS: &[(&str, &[u8])] = documents![
    "broadband-and-tv.txt",
    "car-insurance.txt",
    "cleaning.txt",
    "flat-letter.txt",
    "flat.txt",
    "gym.pdf",
    "passport.txt",
    "phone.txt",
    "storage.txt",
    "streaming.txt",
    "warranty.docx",
];

const FACTS: &[u8] = include_bytes!("../examples/demo-facts.json");

/// Puts the samples in `parent`/lastsafeday-demo and returns the facts file.
/// Files that someone changed are never overwritten.
pub fn write(parent: &Path) -> Result<PathBuf> {
    let folder = parent.join("lastsafeday-demo");
    std::fs::create_dir_all(&folder)
        .with_context(|| format!("can't create {}", folder.display()))?;
    let files = DOCUMENTS.iter().copied().chain([("facts.json", FACTS)]);
    let mut missing = Vec::new();
    for (name, bytes) in files {
        let path = folder.join(name);
        if !path.exists() {
            missing.push((path, bytes));
            continue;
        }
        let now = std::fs::read(&path).with_context(|| format!("can't read {}", path.display()))?;
        anyhow::ensure!(
            now == bytes,
            "{} was changed. Rename or delete the folder to run the demo again",
            path.display()
        );
    }
    for (path, bytes) in missing {
        std::fs::write(&path, bytes).with_context(|| format!("can't write {}", path.display()))?;
    }
    Ok(folder.join("facts.json"))
}
