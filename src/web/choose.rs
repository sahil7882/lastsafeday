//! Choosing the folder in the page, so that nobody needs a terminal. A browser
//! doesn't tell a page the path of a folder, so this page lists the folders.

use super::theme::Chosen;
use super::view::{self, Top};
use super::{App, page};
use crate::{scan, store};
use anyhow::{Context, Result, ensure};
use askama::Template;
use axum::Form;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect, Response};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// How many folders are remembered.
const RECENT: usize = 5;

struct Entry {
    name: String,
    path: String,
}

#[derive(Template)]
#[template(path = "folder.html")]
struct FolderPage {
    top: Top,
    /// The folder that is shown, and the one above it.
    at: String,
    name: String,
    above: Option<String>,
    documents: usize,
    folders: Vec<Entry>,
    recent: Vec<Entry>,
    problem: String,
    typed: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Place {
    at: String,
}

#[derive(Deserialize)]
pub struct Wanted {
    path: String,
}

pub async fn show(
    State(app): State<Arc<App>>,
    look: Chosen,
    Query(place): Query<Place>,
) -> Response {
    let at = PathBuf::from(place.at);
    page(look, list(&app, look, &at, String::new(), String::new()))
}

pub async fn choose(
    State(app): State<Arc<App>>,
    look: Chosen,
    Form(wanted): Form<Wanted>,
) -> Response {
    match open(&app, &wanted.path) {
        Ok(()) => Redirect::to(&super::first_page(&app.root())).into_response(),
        Err(e) => {
            let at = PathBuf::from(&wanted.path);
            let html = list(&app, look, &at, format!("{e:#}"), wanted.path);
            (StatusCode::UNPROCESSABLE_ENTITY, page(look, html)).into_response()
        }
    }
}

fn open(app: &App, typed: &str) -> Result<()> {
    let typed = typed.trim().trim_matches('"');
    let folder = match (typed.strip_prefix('~'), std::env::home_dir()) {
        (Some(rest), Some(home)) => home.join(rest.trim_start_matches(['/', '\\'])),
        _ => PathBuf::from(typed),
    };
    ensure!(
        folder.is_absolute(),
        "Type the whole path of the folder, from its start."
    );
    ensure!(folder.is_dir(), "{typed} isn't a folder on this computer.");
    // Such as a whole disk.
    scan::find(&folder)?;
    app.switch(folder.clone())?;
    // Only a convenience, so a problem with it doesn't matter.
    let _ = remember(&folder);
    Ok(())
}

fn list(app: &App, look: Chosen, at: &Path, problem: String, typed: String) -> Result<String> {
    let home = std::env::home_dir().unwrap_or_default();
    let documents = home.join("Documents");
    let start = if documents.is_dir() { documents } else { home };
    let at = if at.is_absolute() && at.is_dir() {
        at
    } else {
        &start
    };
    let mut folders = Vec::new();
    let mut count = 0;
    let mut problem = problem;
    match std::fs::read_dir(at) {
        Ok(entries) => {
            for entry in entries.filter_map(Result::ok) {
                let name = entry.file_name().to_string_lossy().into_owned();
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if kind.is_file() && scan::supported(&name) {
                    count += 1;
                } else if kind.is_dir() && !hidden(&entry, &name) {
                    let path = entry.path().to_string_lossy().into_owned();
                    folders.push(Entry { name, path });
                }
            }
        }
        Err(e) => problem = format!("This folder can't be opened: {e}"),
    }
    folders.sort_by_key(|f| f.name.to_lowercase());
    let html = FolderPage {
        top: if app.has_folder() {
            view::menu(app, look, "folder")
        } else {
            Top {
                theme: look.name(),
                ..Top::default()
            }
        },
        at: at.to_string_lossy().into_owned(),
        name: name(at),
        above: at.parent().map(|p| p.to_string_lossy().into_owned()),
        documents: count,
        folders,
        recent: recent()
            .iter()
            .map(|p| Entry {
                name: name(p),
                path: p.to_string_lossy().into_owned(),
            })
            .collect(),
        problem,
        typed,
    };
    Ok(html.render()?)
}

/// The last part of a path. A disk has only the path.
fn name(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

fn hidden(entry: &std::fs::DirEntry, name: &str) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const HIDDEN_OR_SYSTEM: u32 = 0x2 | 0x4;
        if entry
            .metadata()
            .is_ok_and(|m| m.file_attributes() & HIDDEN_OR_SYSTEM != 0)
        {
            return true;
        }
    }
    #[cfg(not(windows))]
    let _ = entry;
    name.starts_with('.') || name == "lastsafeday"
}

/// Where the program keeps the folders that were chosen, for this user.
fn own_file() -> Option<PathBuf> {
    let set = |name| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let base = if cfg!(windows) {
        set("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        std::env::home_dir().map(|h| h.join("Library/Application Support"))
    } else {
        set("XDG_DATA_HOME").or_else(|| Some(std::env::home_dir()?.join(".local/share")))
    };
    Some(base?.join("lastsafeday").join("folders.json"))
}

/// The folders that were chosen before and still exist, the last one first.
pub fn recent() -> Vec<PathBuf> {
    let text = own_file().and_then(|f| std::fs::read(f).ok());
    let all: Option<Vec<PathBuf>> = text.and_then(|t| serde_json::from_slice(&t).ok());
    let mut all = all.unwrap_or_default();
    all.retain(|p| p.is_absolute() && p.is_dir());
    all
}

fn remember(folder: &Path) -> Result<()> {
    let file = own_file().context("no place to remember the folder")?;
    let mut all = recent();
    all.retain(|p| p != folder);
    all.insert(0, folder.to_path_buf());
    all.truncate(RECENT);
    std::fs::create_dir_all(file.parent().context("no parent folder")?)?;
    store::replace(&file, &serde_json::to_string(&all)?)
}
