//! Reads the documents again, started from the page. It runs next to the page,
//! so that the page can show how far it is and stop it.

use super::App;
use super::theme::Chosen;
use super::view::{Top, weekday};
use crate::facts::FactsFile;
use crate::{ai, folder, scan};
use anyhow::{Context, Result, ensure};
use askama::Template;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

/// The facts from before, in case the new ones are worse.
pub const BEFORE: &str = "facts-before.json";

#[derive(Default)]
pub struct Reading {
    state: Mutex<State>,
    stop: AtomicBool,
}

#[derive(Default)]
enum State {
    #[default]
    Idle,
    Running {
        files: Vec<String>,
        /// How many are done.
        done: usize,
        since: Instant,
    },
    Done,
    Stopped,
    Failed(String),
}

#[derive(Serialize)]
pub struct Progress {
    running: bool,
    done: usize,
    all: usize,
    left: String,
    stopping: bool,
    /// There are new results.
    finished: bool,
}

#[derive(Template)]
#[template(path = "read.html")]
struct Page {
    top: Top,
    model: String,
    files: Vec<File>,
    progress: Option<Progress>,
    finished: bool,
    /// There are results already, which reading replaces.
    replaces: bool,
    /// Why it isn't running, or can't.
    note: String,
}

struct File {
    name: String,
    /// "done", "now" or "".
    state: &'static str,
}

impl Reading {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn progress(&self) -> Progress {
        let stopping = self.stop.load(Ordering::Relaxed);
        match &*self.state() {
            State::Running { files, done, since } => Progress {
                running: true,
                done: *done,
                all: files.len(),
                left: time_left(since.elapsed().as_secs(), *done, files.len()),
                stopping,
                finished: false,
            },
            state => Progress {
                running: false,
                done: 0,
                all: 0,
                left: String::new(),
                stopping: false,
                finished: matches!(state, State::Done),
            },
        }
    }
}

/// A guess from the documents that are done, or empty if there is none yet.
fn time_left(seconds: u64, done: usize, all: usize) -> String {
    let done = done as u64;
    let Some(each) = seconds.checked_div(done) else {
        return String::new();
    };
    match (each * (all as u64).saturating_sub(done)).div_ceil(60) {
        0 => String::new(),
        1 => "about a minute left".into(),
        n => format!("about {n} minutes left"),
    }
}

/// Starts to read all documents of the folder. Nothing is saved before all are read.
pub fn start(app: &Arc<App>) {
    let mut state = app.reading.state();
    if matches!(*state, State::Running { .. }) {
        return;
    }
    let files = scan::find(&app.folder).and_then(|files| {
        ensure!(!files.is_empty(), "There are no documents in this folder.");
        Ok(files)
    });
    let files = match files {
        Ok(files) => files,
        Err(e) => {
            *state = State::Failed(format!("{e:#}"));
            return;
        }
    };
    app.reading.stop.store(false, Ordering::Relaxed);
    *state = State::Running {
        files: files.clone(),
        done: 0,
        since: Instant::now(),
    };
    drop(state);
    let app = Arc::clone(app);
    std::thread::spawn(move || {
        // A crash must not leave the page waiting forever.
        let work = std::panic::AssertUnwindSafe(|| read(&app, &files));
        let end = match std::panic::catch_unwind(work) {
            Ok(Ok(true)) => State::Done,
            Ok(Ok(false)) => State::Stopped,
            Ok(Err(e)) => State::Failed(format!("{e:#}")),
            Err(_) => State::Failed("Reading stopped because of an error in the program.".into()),
        };
        *app.reading.state() = end;
    });
}

/// Returns false if it was stopped. Then nothing has changed.
fn read(app: &App, files: &[String]) -> Result<bool> {
    let model = ai::Ollama::connect(app.port, &app.model)?;
    let progress = |n: usize, _: &str| {
        if let State::Running { done, .. } = &mut *app.reading.state() {
            *done = n - 1;
        }
        !app.reading.stop.load(Ordering::Relaxed)
    };
    let Some(facts) = scan::scan(&app.folder, files, &model, &progress) else {
        return Ok(false);
    };
    let path = folder::facts_path(&app.folder);
    if path.exists() {
        let own = app.folder.join("lastsafeday");
        std::fs::create_dir_all(&own)?;
        std::fs::copy(&path, own.join(BEFORE)).context("can't keep a copy of the old facts")?;
    }
    folder::save_facts(&path, &facts)?;
    app.refresh()?;
    Ok(true)
}

/// The link to this page, which says if there is something to do.
pub fn link(app: &App, facts: Option<&FactsFile>) -> String {
    let p = app.reading.progress();
    if p.running {
        return format!("Reading {} of {}", p.done + 1, p.all);
    }
    let known = facts.map_or(&[][..], |f| &f.documents);
    let mut files = scan::find(&app.folder).unwrap_or_default();
    files.retain(|f| known.iter().all(|d| d.file != *f));
    match files.len() {
        _ if facts.is_none() => "Read documents".into(),
        0 => "Read again".into(),
        1 => "1 new document".into(),
        n => format!("{n} new documents"),
    }
}

pub fn page(app: &App, look: Chosen) -> Result<String> {
    let progress = app.reading.progress();
    let finished = progress.finished;
    let progress = Some(progress).filter(|p| p.running);
    let (files, note) = match &*app.reading.state() {
        State::Running { files, .. } => (Ok(files.clone()), String::new()),
        State::Idle | State::Done => (scan::find(&app.folder), String::new()),
        State::Stopped => (
            scan::find(&app.folder),
            "Stopped. Nothing was changed.".into(),
        ),
        State::Failed(why) => (scan::find(&app.folder), why.clone()),
    };
    let (files, note) = match files {
        Ok(files) => (files, note),
        Err(e) => (vec![], format!("{e:#}")),
    };
    let done = progress.as_ref().map(|p| p.done);
    let files = files.into_iter().enumerate().map(|(i, name)| File {
        name,
        state: match done {
            Some(done) if i < done => "done",
            Some(done) if i == done => "now",
            _ => "",
        },
    });
    Ok(Page {
        top: Top {
            theme: look.name(),
            folder: app.name(),
            today: weekday((app.today)()),
            ..Top::default()
        },
        model: app.model.clone(),
        files: files.collect(),
        progress,
        finished,
        replaces: folder::facts_path(&app.folder).exists(),
        note,
    }
    .render()?)
}

#[cfg(test)]
mod tests {
    use super::time_left;

    #[test]
    fn the_time_left_is_only_guessed_from_finished_documents() {
        assert_eq!(time_left(50, 0, 10), "");
        assert_eq!(time_left(60, 2, 4), "about a minute left");
        assert_eq!(time_left(60, 2, 12), "about 5 minutes left");
        assert_eq!(time_left(60, 4, 4), "");
    }
}
