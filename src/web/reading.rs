//! Reads the documents again, started from the page. It runs next to the page,
//! so that the page can show how far it is and stop it.

use super::App;
use super::theme::Chosen;
use super::upload::Added;
use super::view::{self, Top};
use crate::ai::Service;
use crate::facts::FactsFile;
use crate::scan::{Plan, State as FileState};
use crate::{ai, folder, scan, store};
use anyhow::{Context, Result, ensure};
use askama::Template;
use serde::{Deserialize, Serialize};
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
    /// Where Ollama runs, if documents are sent to another computer for it.
    elsewhere: Option<String>,
    files: Vec<File>,
    progress: Option<Progress>,
    finished: bool,
    /// There are results already, which reading replaces.
    replaces: bool,
    /// Only new and changed documents have to be read.
    known: bool,
    /// Nothing has to be read, but a file is gone, has another name or is a copy.
    moved: bool,
    /// How many have to be read.
    new: usize,
    /// Why it isn't running, or can't.
    note: String,
    added: Added,
    /// How many documents a service would get: the new ones, or all if none is new.
    count: usize,
    /// How many documents the program can't read.
    others: usize,
    /// Stands for the documents that are sent.
    agreed: String,
    services: Vec<Online>,
}

/// An online service that can read the documents.
struct Online {
    service: Service,
    /// There is an API key for it.
    key: bool,
    /// It is in the environment, so the page can't remove it.
    fixed_key: bool,
    problem: String,
    /// Shown without a click.
    open: bool,
}

/// The services, with the first one open that the user has to look at or can use.
fn services(app: &App) -> Vec<Online> {
    let problem = app
        .key_problem
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    let mut all: Vec<Online> = Service::ALL
        .into_iter()
        .map(|service| Online {
            service,
            key: ai::key::get(service).is_some(),
            fixed_key: ai::key::from_environment(service).is_some(),
            problem: match &problem {
                Some((s, why)) if *s == service => why.clone(),
                _ => String::new(),
            },
            open: false,
        })
        .collect();
    let first = all
        .iter()
        .position(|s| !s.problem.is_empty())
        .or_else(|| all.iter().position(|s| s.key));
    if let Some(first) = first {
        all[first].open = true;
    }
    all
}

struct File {
    name: String,
    /// "done", "now" or "".
    state: &'static str,
    /// What the user sees.
    word: &'static str,
}

impl Reading {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn is_running(&self) -> bool {
        matches!(*self.state(), State::Running { .. })
    }

    /// Does something that must not happen while documents are read.
    pub fn pause(&self, work: impl FnOnce()) -> Result<()> {
        let mut state = self.state();
        ensure!(
            !matches!(*state, State::Running { .. }),
            "Documents are being read. Stop that first, or wait until it has ended."
        );
        // The last message was about something else.
        *state = State::Idle;
        work();
        Ok(())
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

/// What the user chose.
#[derive(Deserialize)]
pub struct Start {
    /// Set if unchanged documents should be read, too.
    all: Option<String>,
    /// A model of an online service, if the documents may be sent there.
    model: Option<String>,
    /// Stands for the documents that the page listed.
    agreed: Option<String>,
}

/// Starts to read new and changed documents, or all of them. Nothing is saved
/// before every document is read.
pub fn start(app: &Arc<App>, wish: Start) {
    let everything = wish.all.is_some();
    let mut state = app.reading.state();
    if matches!(*state, State::Running { .. }) {
        return;
    }
    let plan = scan::plan(&app.folder(), everything).and_then(|plan| {
        ensure!(!plan.is_empty(), "There are no documents in this folder.");
        if let Some(model) = &wish.model {
            ensure!(
                Service::of_model(model).is_some(),
                "Choose one of the models."
            );
            // The user has agreed to send these documents, and no other ones.
            ensure!(
                wish.agreed == Some(plan.agreement()),
                "The documents have changed, so nothing was sent. Look at the list again."
            );
        }
        Ok(plan)
    });
    let plan = match plan {
        Ok(plan) => plan,
        Err(e) => {
            *state = State::Failed(format!("{e:#}"));
            return;
        }
    };
    if !plan.outdated() {
        *state = State::Idle;
        return;
    }
    app.reading.stop.store(false, Ordering::Relaxed);
    *state = State::Running {
        files: plan.to_read().map(|f| f.name.clone()).collect(),
        done: 0,
        since: Instant::now(),
    };
    drop(state);
    let app = Arc::clone(app);
    std::thread::spawn(move || {
        // A crash must not leave the page waiting forever.
        let work = std::panic::AssertUnwindSafe(|| read(&app, &plan, wish.model));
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
fn read(app: &App, plan: &Plan, online: Option<String>) -> Result<bool> {
    let reader: Option<Box<dyn ai::Reader>> = match online {
        _ if plan.to_read().next().is_none() => None,
        Some(model) => {
            let service = Service::of_model(&model).context("Choose one of the models.")?;
            Some(Box::new(ai::Online::connect(service, &model)?))
        }
        None => Some(Box::new(ai::Ollama::connect(&app.ollama, &app.model)?)),
    };
    let progress = |n: usize, _: &str| {
        if let State::Running { done, .. } = &mut *app.reading.state() {
            *done = n - 1;
        }
        !app.reading.stop.load(Ordering::Relaxed)
    };
    let Some(new) = scan::scan(&app.folder(), plan, reader.as_deref(), &progress)? else {
        return Ok(false);
    };
    let path = folder::facts_path(&app.folder());
    if path.exists() {
        let own = app.folder().join("lastsafeday");
        std::fs::create_dir_all(&own)?;
        let old = std::fs::read_to_string(&path).context("can't keep a copy of the old facts")?;
        store::replace(&own.join(BEFORE), &old)?;
    }
    new.save(&app.folder())?;
    app.refresh()?;
    Ok(true)
}

/// What there is to do here, in words and as a short sign for the menu. Both are
/// empty if there is nothing.
pub fn link(app: &App, facts: Option<&FactsFile>) -> (String, String) {
    let p = app.reading.progress();
    if p.running && p.all > 0 {
        let (n, all) = (p.done + 1, p.all);
        return (format!("Reading {n} of {all}"), format!("{n}/{all}"));
    }
    let Ok(plan) = scan::count(&app.folder()) else {
        return Default::default();
    };
    let count = |s| plan.files.iter().filter(|f| f.state == s).count();
    let (new, changed) = if plan.known {
        (count(FileState::New), count(FileState::Changed))
    } else {
        let documents = facts.map_or(&[][..], |f| &f.documents);
        let new = |f: &&scan::File| documents.iter().all(|d| d.file != f.name);
        (plan.files.iter().filter(new).count(), 0)
    };
    let words = match (new, changed) {
        (0, 0) if plan.known && plan.outdated() && plan.to_read().next().is_none() => {
            return ("Update the results".into(), "!".into());
        }
        (0, 0) => return Default::default(),
        (1, 0) => "1 new document".into(),
        (n, 0) => format!("{n} new documents"),
        (0, 1) => "1 changed document".into(),
        (n, m) => format!("{} documents to read", n + m),
    };
    (words, (new + changed).to_string())
}

pub fn page(app: &App, look: Chosen) -> Result<String> {
    let progress = app.reading.progress();
    let finished = progress.finished;
    let progress = Some(progress).filter(|p| p.running);
    let (running, mut note) = match &*app.reading.state() {
        State::Running { files, .. } => (Some(files.clone()), String::new()),
        State::Idle | State::Done => (None, String::new()),
        State::Stopped => (None, "Stopped. Nothing was changed.".into()),
        State::Failed(why) => (None, why.clone()),
    };
    let done = progress.as_ref().map_or(0, |p| p.done);
    let mut page = Page {
        top: view::menu(app, look, "documents"),
        model: app.model.clone(),
        elsewhere: view::elsewhere(app),
        files: vec![],
        progress,
        finished,
        replaces: folder::facts_path(&app.folder()).exists(),
        known: false,
        moved: false,
        new: 0,
        note: String::new(),
        added: app
            .added
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
            .unwrap_or_default(),
        count: 0,
        others: 0,
        agreed: String::new(),
        services: services(app),
    };
    if let Some(files) = running {
        let files = files.into_iter().enumerate().map(|(i, name)| File {
            name,
            state: match i {
                _ if i < done => "done",
                _ if i == done => "now",
                _ => "",
            },
            word: match i {
                _ if i < done => "read",
                _ if i == done => "reading",
                _ => "",
            },
        });
        page.files = files.collect();
    } else {
        match scan::look(&app.folder()) {
            Ok(plan) => {
                // Without anything to read, there are only results to make.
                page.known = plan.known || plan.files.is_empty() && !plan.others.is_empty();
                page.others = plan.others.len();
                page.new = plan.to_read().count();
                page.agreed = plan.agreement();
                page.moved = page.new == 0 && plan.outdated();
                page.count = match page.new {
                    0 => plan.files.len(),
                    n => n,
                };
                let others = plan.others.into_iter().map(|name| File {
                    name,
                    state: "",
                    word: "can't be read",
                });
                let mut files = plan.files;
                // What has to be read comes first.
                files.sort_by_key(|f| f.state == FileState::Read);
                let files = files.into_iter().map(|f| File {
                    name: f.name,
                    state: if f.state == FileState::Read {
                        ""
                    } else {
                        "now"
                    },
                    word: match f.state {
                        _ if !plan.known => "",
                        FileState::New => "new",
                        FileState::Changed => "changed",
                        FileState::Failed => "couldn't be read",
                        FileState::Read => "read",
                    },
                });
                page.files = files.chain(others).collect();
            }
            Err(e) => note = format!("{e:#}"),
        }
    }
    page.note = note;
    Ok(page.render()?)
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
