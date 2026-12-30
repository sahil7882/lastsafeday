//! Remembers every document that was read, so that only new and changed ones are
//! read again.
//!
//! It keeps what the AI reported before letters are connected with contracts. So
//! a new letter still changes a contract that was read long ago.

use crate::facts::{Document, FactsFile};
use crate::{folder, store};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::UNIX_EPOCH;

const FILE: &str = "read.json";
/// Another number means that older memories can't be used anymore.
const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct Memory {
    version: u32,
    /// Belongs to the facts that `scan` wrote. If someone changed them, the memory
    /// isn't used, because it would undo that.
    facts: String,
    documents: Vec<Known>,
    /// Documents that the program can't read.
    #[serde(default)]
    others: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Known {
    pub mark: Mark,
    /// Without ID numbers.
    pub document: Document,
    /// The AI says that it changes another document.
    pub changes: bool,
    /// The text that the AI copied from pictures, without ID numbers. Any other
    /// text is in the file.
    pub copied: Option<String>,
    /// False if something couldn't be read. Then it is tried again.
    pub complete: bool,
}

/// Tells whether a file is still the same.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(super) struct Mark {
    hash: String,
    size: u64,
    time: u64,
}

impl Mark {
    /// The hash is empty if the file can't be opened, or if `needed` says that nothing
    /// depends on it. That is never the same as another one.
    fn new(path: &Path, before: Option<&Mark>, needed: impl Fn(u64) -> bool) -> Self {
        let Ok(m) = std::fs::metadata(path) else {
            return Self::default();
        };
        let time = m.modified().ok();
        let time = time.and_then(|t| t.duration_since(UNIX_EPOCH).ok());
        let time = time.and_then(|t| u64::try_from(t.as_nanos()).ok());
        let mut mark = Self {
            hash: String::new(),
            size: m.len(),
            time: time.unwrap_or(0),
        };
        mark.hash = match before {
            Some(b) if b.size == mark.size && b.time == mark.time && b.time > 0 => b.hash.clone(),
            _ if !needed(mark.size) => String::new(),
            _ => std::fs::read(path).map_or_else(|_| String::new(), |b| hash(&b)),
        };
        mark
    }

    /// Whether the file is still what it was when it was listed.
    pub(super) fn still(&self, path: &Path) -> bool {
        self.hash == Mark::new(path, None, |_| true).hash
    }

    fn same(&self, other: &Mark) -> bool {
        !self.hash.is_empty() && self.hash == other.hash
    }
}

fn hash(bytes: &[u8]) -> String {
    let hash = Sha256::digest(bytes);
    hash.iter().map(|b| format!("{b:02x}")).collect()
}

/// What has to be read.
#[derive(Debug)]
pub struct Plan {
    pub files: Vec<File>,
    /// Documents of a type that the program can't read.
    pub others: Vec<String>,
    /// There are results of an earlier scan to go on from.
    pub known: bool,
    /// A file is gone, has another name or is a copy, or `others` has changed.
    moved: bool,
}

#[derive(Debug)]
pub struct File {
    pub name: String,
    pub state: State,
    pub(super) mark: Mark,
    pub(super) known: Option<Known>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    New,
    Changed,
    /// It couldn't be read last time.
    Failed,
    Read,
}

impl Plan {
    pub fn to_read(&self) -> impl Iterator<Item = &File> {
        self.files.iter().filter(|f| f.state != State::Read)
    }

    /// Stands for the documents to read, or for all of them if there is nothing new.
    /// Another name or another content gives another value.
    pub fn agreement(&self) -> String {
        let new = self.to_read().next().is_some();
        let files = self.files.iter();
        let listed = files.filter(|f| !new || f.state != State::Read);
        let listed: Vec<_> = listed.map(|f| (&f.name, &f.mark.hash)).collect();
        hash(format!("{listed:?}").as_bytes())
    }

    /// There is nothing at all, not even a document that can't be read.
    pub fn is_empty(&self) -> bool {
        self.files.is_empty() && self.others.is_empty()
    }

    /// The results aren't those of the files.
    pub fn outdated(&self) -> bool {
        !self.known || self.moved || self.to_read().next().is_some()
    }
}

/// How closely to look at the files. Reading all of them can take many seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Look {
    /// Reads every file, to know for sure what is in it.
    Whole,
    /// Trusts the size and the time of a file that it has seen before. Enough to show
    /// a list.
    Quick,
    /// Reads a file only if it can be the same as one that was read, because it has
    /// the same size. Enough to count them.
    Count,
}

/// The files that this program has looked at since it started.
static SEEN: Mutex<BTreeMap<PathBuf, Mark>> = Mutex::new(BTreeMap::new());

/// Compares the documents with those that were read. `everything` forgets what was read.
pub(super) fn plan(
    folder: &Path,
    (files, others): (Vec<String>, Vec<String>),
    everything: bool,
    look: Look,
) -> Plan {
    let memory = load(folder).filter(|_| !everything);
    let known = memory.is_some();
    let (memory, others_before) = memory.map_or_else(Default::default, |m| (m.documents, m.others));
    let files: Vec<File> = files
        .into_iter()
        .map(|name| {
            let before = memory.iter().find(|k| k.document.file == name);
            let path = folder.join(&name);
            let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
            let trust = match look {
                Look::Whole => None,
                Look::Quick | Look::Count => seen.get(&path).or(before.map(|k| &k.mark)),
            };
            let size_is_known = |size| memory.iter().any(|k| k.mark.size == size);
            let needed = |size| look != Look::Count || size_is_known(size);
            let mark = Mark::new(&path, trust, needed);
            if !mark.hash.is_empty() {
                seen.insert(path, mark.clone());
            }
            drop(seen);
            // The type of a file decides how it is read.
            let kind = |n: &str| Path::new(n).extension().map(std::ffi::OsStr::to_owned);
            let same = |k: &&Known| {
                k.complete && k.mark.same(&mark) && kind(&k.document.file) == kind(&name)
            };
            let found = before.filter(same).or(memory.iter().find(same));
            let state = match (found, before) {
                (Some(_), _) => State::Read,
                (None, None) => State::New,
                (None, Some(b)) if !b.complete && b.mark.same(&mark) => State::Failed,
                (None, Some(_)) => State::Changed,
            };
            File {
                state,
                mark,
                known: found.cloned(),
                name,
            }
        })
        .collect();
    let has = |k: &Known| files.iter().any(|f| f.name == k.document.file);
    let new_name = |f: &File| f.known.as_ref().is_some_and(|k| k.document.file != f.name);
    Plan {
        moved: !memory.iter().all(has)
            || files.iter().any(new_name)
            || known && others != others_before,
        others,
        known,
        files,
    }
}

fn load(folder: &Path) -> Option<Memory> {
    let text = std::fs::read(store::path(folder, FILE)).ok()?;
    let memory: Memory = serde_json::from_slice(&text).ok()?;
    let facts = std::fs::read(folder::facts_path(folder)).ok()?;
    let own = memory.version == VERSION && memory.facts == hash(&facts);
    own.then_some(memory)
}

/// Saves the facts, and what was read.
pub(super) fn save(
    folder: &Path,
    facts: &FactsFile,
    documents: Vec<Known>,
    others: Vec<String>,
) -> Result<()> {
    let path = folder::facts_path(folder);
    folder::save_facts(&path, facts)?;
    let memory = Memory {
        version: VERSION,
        facts: hash(&std::fs::read(&path)?),
        documents,
        others,
    };
    let path = store::path(folder, FILE);
    std::fs::create_dir_all(folder.join("lastsafeday"))?;
    store::replace(&path, &serde_json::to_string(&memory)?)
}
