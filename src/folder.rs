//! A folder with documents: its facts, and the results calculated from them.

use crate::answers::Answer;
use crate::check::{self, Outcome};
use crate::facts::FactsFile;
use crate::{added, read, redact};
use anyhow::{Context, Result};
use jiff::civil::Date;
use std::path::{Path, PathBuf};

pub fn facts_path(folder: &Path) -> PathBuf {
    folder.join("facts.json")
}

/// Reads the facts and removes ID numbers from the file. Returns whether there
/// were any.
pub fn load_facts(path: &Path) -> Result<(FactsFile, bool)> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("can't read {}", path.display()))?;
    let mut facts = serde_json::from_str(&text)
        .with_context(|| format!("{} doesn't follow the facts format", path.display()))?;
    let changed = redact::facts(&mut facts);
    if changed {
        save_facts(path, &facts)?;
    }
    Ok((facts, changed))
}

/// Marks that the report has results from documents. Then it isn't replaced by one
/// without them if the facts are gone.
pub fn checked_path(folder: &Path) -> PathBuf {
    folder.join("lastsafeday").join(".checked")
}

pub fn save_facts(path: &Path, facts: &FactsFile) -> Result<()> {
    std::fs::write(path, serde_json::to_string_pretty(facts)?)
        .with_context(|| format!("can't write {}", path.display()))
}

/// The results for the documents and the dates added by hand, soonest first.
pub fn results(
    folder: &Path,
    facts: Option<&FactsFile>,
    answers: &[Answer],
    today: Date,
) -> Result<Vec<Outcome>> {
    let mut all = facts.map_or_else(Vec::new, |f| check(folder, f, answers, today));
    let added = added::load(folder)?;
    all.extend(added.iter().map(|a| added::outcome(a, today)));
    all.sort_by_key(|o| (o.date.is_none(), o.date));
    Ok(all)
}

/// The results for the documents alone.
pub fn check(folder: &Path, facts: &FactsFile, answers: &[Answer], today: Date) -> Vec<Outcome> {
    quietly(|| check::run(facts, answers, &|name| read::read(folder, name), today))
}

/// Damaged files are reported in the results, not as a crash message.
pub fn quietly<T>(f: impl FnOnce() -> T) -> T {
    std::panic::set_hook(Box::new(|_| {}));
    let result = f();
    let _ = std::panic::take_hook();
    result
}
