//! The page that `open` shows in the browser, and the desktop app in its window. It
//! shows what `check` calculated.
//! It can save the user's answers, and read the documents again.
//!
//! Other programs and websites on this computer must not be able to read the
//! documents through it. So it listens only on this computer, unless someone asks for
//! more as a container needs it, every address contains a new secret, and requests
//! under another host name are refused.

mod by_hand;
mod calendar;
mod choose;
mod document;
mod files;
mod question;
mod reading;
mod theme;
mod upload;
mod view;

use crate::answers::{self, Answer};
use crate::check::Outcome;
use crate::facts::FactsFile;
use crate::{ai, folder, output};
use anyhow::{Context, Result};
use axum::extract::{DefaultBodyLimit, Path as UrlPath, Query, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Form, Router};
use jiff::civil::Date;
use question::Sent;
use reading::Reading;
use serde::Deserialize;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::SystemTime;
use theme::{Chosen, Theme};
use tokio::net::TcpListener;
use tokio::runtime::Runtime;
use tokio::sync::oneshot;

const STYLE: &str = include_str!("style.css");
/// The horizon with the last light.
const ICON: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="8" fill="#08080a"/><path d="M3 22Q16 13 29 20" fill="none" stroke="#5a5650" stroke-width="2"/><path d="M3 22Q12 16 19 16.8" fill="none" stroke="#ffb84d" stroke-width="3"/><circle cx="19" cy="16.8" r="4" fill="#fff0d0"/></svg>"##;
// Under the SIL Open Font License, see fonts/OFL.txt.
const GROTESK: &[u8] = include_bytes!("fonts/martian-grotesk.woff2");
const SCRIPT: &str = include_str!("script.js");
const READING: &str = include_str!("reading.js");
const UPLOAD: &str = include_str!("upload.js");
const POPUP: &str = include_str!("popup.js");
const THEME: &str = include_str!("theme.js");
const POLICY: &str = "default-src 'none'; style-src 'self'; script-src 'self'; img-src 'self'; font-src 'self'; connect-src 'self'; \
base-uri 'none'; form-action 'self'; frame-ancestors 'none'";

/// The name of a result in an address, see `Results::key`.
#[derive(Deserialize)]
struct Key {
    key: String,
}

#[derive(Deserialize)]
struct Photo {
    key: String,
    number: usize,
}

/// The month that the calendar should show, such as "2026-12".
#[derive(Deserialize)]
struct Wanted {
    month: Option<String>,
}

struct App {
    open: RwLock<Opened>,
    secret: String,
    /// What the browser has to send as the host, such as "127.0.0.1:50123".
    host: String,
    today: Box<dyn Fn() -> Date + Send + Sync>,
    /// The model that reads documents, and where Ollama runs.
    model: String,
    ollama: ai::Address,
    reading: Reading,
    /// What happened to the documents that were added last.
    added: Mutex<Option<upload::Added>>,
    /// Why the API key of a service couldn't be saved. Shown once.
    key_problem: Mutex<Option<(ai::Service, String)>>,
    last: Mutex<Option<(Stamp, Arc<Results>)>>,
}

/// The folder that the page shows.
struct Opened {
    /// None until the user has chosen one.
    folder: Option<PathBuf>,
    /// Part of every address. It changes with the folder, so that a page of the
    /// folder from before can't save something into this one.
    number: usize,
}

/// Everything that one version of the files leads to.
struct Results {
    folder: PathBuf,
    today: Date,
    /// None if the documents weren't read yet.
    facts: Option<FactsFile>,
    answers: Vec<Answer>,
    outcomes: Vec<Outcome>,
}

/// The day, and the size and time of every file that the results depend on.
type Stamp = (Date, Vec<Option<(u64, SystemTime)>>);

/// Where the page is. Only a container needs another place than the usual one.
#[derive(Debug)]
pub struct Place {
    pub listen: SocketAddr,
    /// What the browser uses, if that is something else, such as "localhost:8080".
    pub host: Option<String>,
}

impl Default for Place {
    /// Only for this computer, on a port that is free.
    fn default() -> Self {
        Self {
            listen: (Ipv4Addr::LOCALHOST, 0).into(),
            host: None,
        }
    }
}

/// A browser can't open the address that stands for all of them.
fn reached_at(mut listens: SocketAddr) -> SocketAddr {
    if listens.ip().is_unspecified() {
        listens.set_ip(Ipv4Addr::LOCALHOST.into());
    }
    listens
}

/// A name and a port, as browsers send them.
pub fn parse_host(text: &str) -> Result<String> {
    let allowed = |c: char| c.is_ascii_alphanumeric() || ".-:[]".contains(c);
    anyhow::ensure!(
        !text.is_empty() && text.chars().all(allowed),
        "use only the name and the port, such as localhost:8080"
    );
    Ok(text.to_ascii_lowercase())
}

/// Shows the page until the program is stopped. `ready` gets its address. Without
/// a folder, it starts with the one that was chosen last, or asks for one.
pub fn serve(
    folder: Option<PathBuf>,
    today: Box<dyn Fn() -> Date + Send + Sync>,
    model: String,
    ollama: ai::Address,
    place: Place,
    ready: impl FnOnce(&str),
) -> Result<()> {
    let (runtime, listener, app) = prepare(folder, today, model, ollama, place)?;
    ready(&app.address());
    runtime.block_on(async { axum::serve(listener, routes(app)).await })?;
    Ok(())
}

/// The page while the desktop app shows it. It ends when this is dropped, without
/// waiting for a page that is still being made: with large documents, that takes long.
pub struct Server {
    pub address: String,
    app: Arc<App>,
    /// The page ends when this is gone.
    _stop: oneshot::Sender<()>,
}

/// Shows the page like `serve`, but next to the rest of the program.
pub fn start(
    folder: Option<PathBuf>,
    today: Box<dyn Fn() -> Date + Send + Sync>,
    model: String,
    ollama: ai::Address,
) -> Result<Server> {
    let (runtime, listener, app) = prepare(folder, today, model, ollama, Place::default())?;
    let address = first_page(&app.address());
    let (stop, stopped) = oneshot::channel();
    let shown = Arc::clone(&app);
    std::thread::Builder::new().spawn(move || {
        runtime.block_on(async {
            tokio::select! {
                _ = axum::serve(listener, routes(shown)) => {}
                _ = stopped => {}
            }
        });
        // Doesn't wait for a service on the internet that is slow to answer.
        runtime.shutdown_background();
    })?;
    Ok(Server {
        address,
        app,
        _stop: stop,
    })
}

impl Server {
    /// Documents are being read. Nothing of that is saved if the program ends now.
    pub fn is_reading(&self) -> bool {
        self.app.reading.is_running()
    }
}

// The rest has the secret, and the contents of documents.
impl std::fmt::Debug for Server {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Server").finish_non_exhaustive()
    }
}

fn prepare(
    folder: Option<PathBuf>,
    today: Box<dyn Fn() -> Date + Send + Sync>,
    model: String,
    ollama: ai::Address,
    place: Place,
) -> Result<(Runtime, TcpListener, Arc<App>)> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let listener = runtime
        .block_on(TcpListener::bind(place.listen))
        .with_context(|| format!("can't open the page at {}", place.listen))?;
    let listens = reached_at(listener.local_addr()?);
    let app = App {
        open: RwLock::new(Opened {
            folder: folder.or_else(|| choose::recent().into_iter().next()),
            number: 1,
        }),
        secret: secret()?,
        host: place.host.unwrap_or_else(|| listens.to_string()),
        today,
        model,
        ollama,
        reading: Reading::default(),
        added: Mutex::new(None),
        key_problem: Mutex::default(),
        last: Mutex::new(None),
    };
    Ok((runtime, listener, Arc::new(app)))
}

fn secret() -> Result<String> {
    let mut bytes = [0_u8; 16];
    getrandom::fill(&mut bytes).map_err(|e| anyhow::anyhow!("no random numbers: {e}"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

fn routes(app: Arc<App>) -> Router {
    let pages = Router::new()
        .route("/", get(home))
        .route("/start", get(start_page))
        .route("/result/{key}", get(result))
        .route("/result/{key}/answer", post(answer).get(back))
        .route("/result/{key}/remove", post(remove).get(back))
        .route("/photo/{key}/{number}", get(photo))
        .route("/folder", get(choose::show).post(choose::choose))
        .route("/add", get(by_hand::show).post(by_hand::add))
        .route("/remove", post(by_hand::remove))
        .route("/files", get(all_files))
        .route("/files/calendar", get(files::get_calendar))
        .route("/files/letter/{key}", get(files::get_letter))
        .route("/read", get(read))
        .route("/key", post(save_key))
        .route("/key/remove", post(remove_key))
        // Each file has its own limit, see `upload`.
        .route(
            "/upload",
            post(upload::upload).layer(DefaultBodyLimit::disable()),
        )
        .route("/upload.js", get(|| asset("text/javascript", UPLOAD)))
        .route("/read/state", get(read_state))
        .route("/read/start", post(read_start))
        .route("/read/stop", post(read_stop))
        .route("/theme.js", get(|| asset("text/javascript", THEME)))
        .route("/reading.js", get(|| asset("text/javascript", READING)))
        .route("/popup.js", get(|| asset("text/javascript", POPUP)))
        .route("/theme", post(set_theme))
        .route("/style.css", get(|| asset("text/css", STYLE)))
        .route("/icon.svg", get(|| asset("image/svg+xml", ICON)))
        .route("/grotesk.woff2", get(|| font(GROTESK)))
        .route("/script.js", get(|| asset("text/javascript", SCRIPT)));
    Router::new()
        .nest(&format!("/{}/{{folder}}/", app.secret), pages)
        .fallback(|| async { not_found() })
        .layer(from_fn_with_state(Arc::clone(&app), guard))
        .with_state(app)
}

/// Another website can point its own name at this computer. Its requests then
/// have that name as the host. Browsers also say which website sends a form, so
/// only this page can change something.
async fn guard(State(app): State<Arc<App>>, request: Request, next: Next) -> Response {
    let own = is_own(&app.host, request.method(), request.headers());
    let mut response = if !own {
        not_found()
    } else if let Some(other) = app.elsewhere(&request) {
        other
    } else {
        next.run(request).await
    };
    let headers = response.headers_mut();
    for (name, value) in [
        (header::CONTENT_SECURITY_POLICY, POLICY),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        // No other website sees the address. With "no-referrer", browsers would
        // leave out the origin of our own forms, too.
        (header::REFERRER_POLICY, "same-origin"),
        (header::CACHE_CONTROL, "no-store"),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    for name in ["cross-origin-resource-policy", "cross-origin-opener-policy"] {
        headers.insert(name, HeaderValue::from_static("same-origin"));
    }
    response
}

fn is_own(host: &str, method: &Method, headers: &HeaderMap) -> bool {
    let is = |name, wanted: &str| {
        let value: Option<&HeaderValue> = headers.get(name);
        value.is_some_and(|v| v.as_bytes() == wanted.as_bytes())
    };
    let reads = matches!(*method, Method::GET | Method::HEAD);
    is(header::HOST, host) && (reads || is(header::ORIGIN, &format!("http://{host}")))
}

async fn asset(kind: &'static str, text: &'static str) -> impl IntoResponse {
    ([(header::CONTENT_TYPE, kind)], text)
}

async fn font(bytes: &'static [u8]) -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "font/woff2")], bytes)
}

/// Apart from the other pages, because checking long documents takes seconds.
async fn home(State(app): State<Arc<App>>, look: Chosen, Query(wanted): Query<Wanted>) -> Response {
    let work = move || {
        let month = wanted.month.as_deref();
        app.results()
            .and_then(|r| view::home(&app, look, &r, month))
    };
    let html = tokio::task::spawn_blocking(work).await;
    page(look, html.unwrap_or_else(|e| Err(e.into())))
}

/// Shown until the results are there. It goes on to them by itself.
async fn start_page(look: Chosen) -> Response {
    page(look, view::start(look))
}

async fn all_files(State(app): State<Arc<App>>, look: Chosen) -> Response {
    page(
        look,
        app.results().and_then(|r| view::files(&app, look, &r)),
    )
}

async fn result(
    State(app): State<Arc<App>>,
    look: Chosen,
    UrlPath(Key { key }): UrlPath<Key>,
) -> Response {
    let r = match app.results() {
        Ok(r) => r,
        Err(e) => return page(look, Err(e)),
    };
    let i = r.position(&key);
    i.map_or_else(not_found, |i| {
        page(look, view::result(&app, look, &r, i, None))
    })
}

/// Loading the address of a form again only shows the result.
async fn back(State(app): State<Arc<App>>, UrlPath(Key { key }): UrlPath<Key>) -> Response {
    match app.results() {
        Ok(r) if r.position(&key).is_some() => Redirect::to(&format!("../{key}")).into_response(),
        _ => not_found(),
    }
}

async fn answer(
    State(app): State<Arc<App>>,
    look: Chosen,
    UrlPath(Key { key }): UrlPath<Key>,
    Form(sent): Form<Sent>,
) -> Response {
    app.change(look, &key, &sent, question::save)
}

async fn remove(
    State(app): State<Arc<App>>,
    look: Chosen,
    UrlPath(Key { key }): UrlPath<Key>,
    Form(sent): Form<Sent>,
) -> Response {
    app.change(look, &key, &sent, question::remove)
}

async fn read(State(app): State<Arc<App>>, look: Chosen) -> Response {
    page(look, reading::page(&app, look))
}

#[derive(Deserialize)]
struct Look {
    theme: Theme,
}

/// Remembers light or dark, and goes back to where the button was.
async fn set_theme(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Form(look): Form<Look>,
) -> Response {
    let from = headers.get(header::REFERER).and_then(|r| r.to_str().ok());
    let own = format!("http://{}/", app.host);
    let from = from.filter(|r| r.starts_with(&own)).unwrap_or("./");
    (
        [(header::SET_COOKIE, look.theme.cookie())],
        Redirect::to(from),
    )
        .into_response()
}

async fn read_state(State(app): State<Arc<App>>) -> impl IntoResponse {
    axum::Json(app.reading.progress())
}

#[derive(Deserialize)]
struct NewKey {
    service: String,
    /// Empty to remove the key.
    #[serde(default)]
    key: String,
}

/// Asks the service if the key works before it is saved. That costs nothing.
async fn save_key(State(app): State<Arc<App>>, Form(sent): Form<NewKey>) -> Redirect {
    app.change_key(&sent.service, move |service| {
        let key = ai::key::check(service, &sent.key)?;
        ai::Online::with_key(service, service.default_model(), key)?;
        ai::key::save(service, key)
    })
    .await
}

async fn remove_key(State(app): State<Arc<App>>, Form(sent): Form<NewKey>) -> Redirect {
    app.change_key(&sent.service, ai::key::remove).await
}

async fn read_start(State(app): State<Arc<App>>, Form(wish): Form<reading::Start>) -> Redirect {
    reading::start(&app, wish);
    Redirect::to("../read")
}

async fn read_stop(State(app): State<Arc<App>>) -> Redirect {
    app.reading.stop();
    Redirect::to("../read")
}

async fn photo(
    State(app): State<Arc<App>>,
    UrlPath(Photo { key, number }): UrlPath<Photo>,
) -> Response {
    let photo = app
        .results()
        .ok()
        .and_then(|r| document::photo(&r, r.outcomes.get(r.position(&key)?)?, number));
    photo.map_or_else(not_found, |(kind, bytes)| {
        ([(header::CONTENT_TYPE, kind)], bytes).into_response()
    })
}

fn page(look: Chosen, html: Result<String>) -> Response {
    match html.or_else(|e| view::problem(look, &format!("{e:#}"))) {
        Ok(html) => Html(html).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

fn not_found() -> Response {
    (StatusCode::NOT_FOUND, "Not found").into_response()
}

impl App {
    /// Only without a folder it's empty. Then `elsewhere` lets no page use it.
    fn folder(&self) -> PathBuf {
        let open = self.open.read().unwrap_or_else(PoisonError::into_inner);
        open.folder.clone().unwrap_or_default()
    }

    fn has_folder(&self) -> bool {
        let open = self.open.read().unwrap_or_else(PoisonError::into_inner);
        open.folder.is_some()
    }

    fn address(&self) -> String {
        format!("http://{}{}", self.host, self.root())
    }

    /// The start of every address, such as "/0123.../1/".
    fn root(&self) -> String {
        let open = self.open.read().unwrap_or_else(PoisonError::into_inner);
        format!("/{}/{}/", self.secret, open.number)
    }

    /// Shows another folder. Not while documents are read, because they belong to
    /// this one.
    fn switch(&self, folder: PathBuf) -> Result<()> {
        self.reading.pause(|| {
            let mut open = self.open.write().unwrap_or_else(PoisonError::into_inner);
            open.folder = Some(folder);
            open.number += 1;
        })
    }

    /// Where a request has to go instead, if its page is of another folder or
    /// needs one.
    fn elsewhere(&self, request: &Request) -> Option<Response> {
        const ALWAYS: [&str; 7] = [
            "folder",
            "theme",
            "style.css",
            "theme.js",
            "popup.js",
            "icon.svg",
            "grotesk.woff2",
        ];
        let path = request.uri().path().strip_prefix('/')?;
        let (number, rest) = path
            .strip_prefix(&self.secret)?
            .strip_prefix('/')?
            .split_once('/')?;
        let root = self.root();
        if !root.ends_with(&format!("/{number}/")) {
            let wrote = *request.method() == Method::POST;
            let refused = "Another folder is open now, so nothing was saved. Load the page again.";
            return Some(if wrote {
                (StatusCode::CONFLICT, refused).into_response()
            } else {
                Redirect::to(&root).into_response()
            });
        }
        let needs = !self.has_folder() && !ALWAYS.contains(&rest);
        needs.then(|| Redirect::to(&format!("{root}folder")).into_response())
    }

    /// Runs apart from the pages, because it can wait for the network or for the
    /// user to unlock the password store.
    async fn change_key(
        &self,
        service: &str,
        work: impl FnOnce(ai::Service) -> Result<()> + Send + 'static,
    ) -> Redirect {
        // An absolute address, because the pages are at different depths.
        let back = Redirect::to(&format!("{}read", self.root()));
        let Some(service) = ai::Service::from_id(service) else {
            return back;
        };
        let problem = match tokio::task::spawn_blocking(move || work(service)).await {
            Ok(Ok(())) => None,
            Ok(Err(e)) => Some(format!("{e:#}.")),
            Err(_) => Some("The key couldn't be changed.".into()),
        };
        *self
            .key_problem
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = problem.map(|p| (service, p));
        back
    }

    /// The name of the folder, for the user.
    fn name(&self) -> String {
        let folder = self.folder().canonicalize().ok();
        let name = folder.as_ref().and_then(|f| f.file_name());
        name.map_or_else(String::new, |f| f.to_string_lossy().into_owned())
    }

    /// Checks again after a change, and writes the report and the calendar.
    fn refresh(&self) -> Result<Arc<Results>> {
        // A file can have the same size and time as before.
        *self.last.lock().unwrap_or_else(PoisonError::into_inner) = None;
        let r = self.results()?;
        let checked = folder::checked_path(&r.folder);
        if r.facts.is_some() || !checked.exists() {
            output::write_all(&r.folder, &r.outcomes, r.today)?;
        }
        if r.facts.is_some() {
            std::fs::write(checked, "")?;
        }
        Ok(r)
    }

    /// Saves a change, writes the report and the calendar again, and goes to the
    /// new result.
    fn change(
        &self,
        look: Chosen,
        key: &str,
        sent: &Sent,
        save: impl Fn(&Results, &Outcome, &Sent) -> Result<()>,
    ) -> Response {
        let old = match self.results() {
            Ok(r) => r,
            Err(e) => return page(look, Err(e)),
        };
        let Some(at) = old.position(key) else {
            return not_found();
        };
        let o = &old.outcomes[at];
        if let Err(e) = save(&old, o, sent) {
            let html = view::result(self, look, &old, at, Some((sent, format!("{e:#}"))));
            return (StatusCode::UNPROCESSABLE_ENTITY, page(look, html)).into_response();
        }
        match self.refresh() {
            Ok(r) => {
                let i = question::find(&r.outcomes, &o.file, &o.id);
                let next = i.map_or_else(|| "../../".into(), |i| format!("../{}", r.key(i)));
                Redirect::to(&next).into_response()
            }
            Err(e) => page(look, Err(e)),
        }
    }

    /// Reads the documents again only if a file or the day has changed.
    fn results(&self) -> Result<Arc<Results>> {
        let today = (self.today)();
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        let folder = self.folder();
        if let Some((stamp, results)) = &*last
            && results.folder == folder
            && *stamp == stamp_of(&folder, today, results.facts.as_ref())
        {
            return Ok(Arc::clone(results));
        }
        let path = folder::facts_path(&folder);
        let facts = if path.exists() {
            Some(folder::load_facts(&path)?.0)
        } else {
            None
        };
        // Taken first, so a change while reading isn't missed.
        let stamp = stamp_of(&folder, today, facts.as_ref());
        let answers = answers::load(&folder)?;
        let outcomes = folder::results(&folder, facts.as_ref(), &answers, today)?;
        let results = Arc::new(Results {
            folder,
            today,
            facts,
            answers,
            outcomes,
        });
        *last = Some((stamp, Arc::clone(&results)));
        Ok(results)
    }
}

fn stamp_of(folder: &Path, today: Date, facts: Option<&FactsFile>) -> Stamp {
    let own = [
        "facts.json",
        "lastsafeday/answers.json",
        "lastsafeday/added.json",
    ];
    let documents = facts.into_iter().flat_map(|f| &f.documents);
    let files = own
        .into_iter()
        .chain(documents.map(|d| d.file.as_str()))
        .map(|name| {
            let m = std::fs::metadata(folder.join(name)).ok()?;
            Some((m.len(), m.modified().ok()?))
        });
    (today, files.collect())
}

impl Results {
    fn key(&self, index: usize) -> String {
        crate::output::key(&self.outcomes, index)
    }

    fn position(&self, key: &str) -> Option<usize> {
        (0..self.outcomes.len()).find(|i| self.key(*i) == key)
    }
}

/// The page to open first, so that nobody looks at an empty window.
fn first_page(address: &str) -> String {
    format!("{address}start")
}

/// Opens the page in the user's browser.
pub fn browse(address: &str) -> Result<()> {
    open::that_detached(first_page(address)).context("can't open the browser")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpStream;

    #[test]
    fn the_page_ends_with_the_app() {
        let today = Box::new(|| crate::demo::TODAY);
        let folder = Some(std::env::temp_dir());
        let server = start(folder, today, String::new(), ai::Address::here(9)).unwrap();
        let host = server.address.split('/').nth(2).unwrap().to_string();

        // The browser keeps its connection, which must not hold up the end.
        let mut browser = TcpStream::connect(&host).unwrap();
        write!(browser, "GET / HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
        let mut reply = [0; 12];
        browser.read_exact(&mut reply).unwrap();
        assert_eq!(&reply, b"HTTP/1.1 404");

        drop(server);
        let limit = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while TcpStream::connect(&host).is_ok() {
            assert!(std::time::Instant::now() < limit, "it never ended");
        }
    }

    #[test]
    fn the_address_can_be_opened() {
        for (listens, opened) in [
            ("0.0.0.0:8080", "127.0.0.1:8080"),
            ("[::]:8080", "127.0.0.1:8080"),
            ("127.0.0.1:50123", "127.0.0.1:50123"),
            ("192.168.1.5:8080", "192.168.1.5:8080"),
        ] {
            let got = reached_at(listens.parse().unwrap()).to_string();
            assert_eq!(got, opened, "{listens}");
        }
    }

    #[test]
    fn nothing_waits_for_slow_results() {
        // Asking for the day takes as long as checking large documents.
        let (busy, is_busy) = std::sync::mpsc::channel();
        let today = Box::new(move || {
            busy.send(()).unwrap();
            std::thread::sleep(std::time::Duration::from_secs(60));
            crate::demo::TODAY
        });
        let server = start(
            Some(std::env::temp_dir()),
            today,
            String::new(),
            ai::Address::here(9),
        )
        .unwrap();
        let (host, path) = server.address["http://".len()..].split_once('/').unwrap();
        let ask = |path: &str| {
            let mut browser = TcpStream::connect(host).unwrap();
            let request = format!("GET /{path} HTTP/1.1\r\nHost: {host}\r\n\r\n");
            browser.write_all(request.as_bytes()).unwrap();
            browser
        };
        let _results = ask(path.strip_suffix("start").unwrap());
        is_busy.recv().unwrap();

        // The first page and its look don't wait for the results either.
        let start = std::time::Instant::now();
        for page in [path.to_string(), path.replace("start", "style.css")] {
            let mut reply = [0; 12];
            ask(&page).read_exact(&mut reply).unwrap();
            assert_eq!(&reply, b"HTTP/1.1 200", "{page}");
        }
        drop(server);
        // Far less than the minute, but enough for a busy computer.
        assert!(start.elapsed() < std::time::Duration::from_secs(20));
    }

    #[test]
    fn the_app_knows_when_documents_are_read() {
        // Stands for Ollama, and lets the program wait for the first answer.
        let model = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = model.local_addr().unwrap().port();
        let parent = std::env::temp_dir().join(format!("lastsafeday-read-{}", std::process::id()));
        std::fs::create_dir_all(&parent).unwrap();
        let folder = crate::demo::write(&parent).unwrap();
        let folder = folder.parent().map(Path::to_path_buf);
        let today = Box::new(|| crate::demo::TODAY);
        let server = start(folder, today, "none".into(), ai::Address::here(port)).unwrap();
        assert!(!server.is_reading());

        let all = serde_json::from_str(r#"{"all": "1"}"#).unwrap();
        reading::start(&server.app, all);
        assert!(server.is_reading());

        // No answer from the model ends it.
        drop(model);
        let limit = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while server.is_reading() {
            assert!(std::time::Instant::now() < limit, "it never ended");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        drop(server);
        std::fs::remove_dir_all(&parent).unwrap();
    }
}
