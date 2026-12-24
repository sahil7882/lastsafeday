//! Small JSON files with what the user typed, kept next to the results.

use anyhow::{Context, Result};
use serde::{Serialize, de::DeserializeOwned};
use std::path::{Path, PathBuf};

pub fn path(folder: &Path, name: &str) -> PathBuf {
    folder.join("lastsafeday").join(name)
}

/// An empty list if nothing was saved yet.
pub fn load<T: DeserializeOwned>(folder: &Path, name: &str) -> Result<Vec<T>> {
    let p = path(folder, name);
    if !p.exists() {
        return Ok(vec![]);
    }
    let text =
        std::fs::read_to_string(&p).with_context(|| format!("can't read {}", p.display()))?;
    serde_json::from_str(&text).with_context(|| format!("{} is damaged", p.display()))
}

pub fn save<T: Serialize>(folder: &Path, name: &str, all: &[T]) -> Result<()> {
    let p = path(folder, name);
    std::fs::create_dir_all(p.parent().context("no parent folder")?)?;
    std::fs::write(&p, serde_json::to_string_pretty(all)?)
        .with_context(|| format!("can't write {}", p.display()))
}
