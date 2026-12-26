//! The page that `open` shows in the browser. It only shows what `check`
//! calculated, and changes nothing.
//!
//! Other programs and websites on this computer must not be able to read the
//! documents through it. So it listens only on this computer, every address
//! contains a new secret, and requests under another host name are refused.

mod document;
mod view;

use crate::check::Outcome;
use crate::facts::FactsFile;
use crate::{answers, folder, output};
use anyhow::{Context, Result};
use axum::Router;
use axum::extract::{Path as UrlPath, Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use jiff::civil::Date;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

const STYLE: &str = include_str!("style.css");
/// The horizon with the last light.
const ICON: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="8" fill="#08080a"/><path d="M3 22Q16 13 29 20" fill="none" stroke="#5a5650" stroke-width="2"/><path d="M3 22Q12 16 19 16.8" fill="none" stroke="#ffb84d" stroke-width="3"/><circle cx="19" cy="16.8" r="4" fill="#fff0d0"/></svg>"##;
// Under the SIL Open Font License, see fonts/OFL.txt.
const GROTESK: &[u8] = include_bytes!("fonts/martian-grotesk.woff2");
const SCRIPT: &str = include_str!("script.js");
const POLICY: &str = "default-src 'none'; style-src 'self'; script-src 'self'; img-src 'self'; font-src 'self'; \
base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

struct App {
    folder: PathBuf,
    /// What the browser has to send as the host, such as "127.0.0.1:50123".
    host: String,
    today: Box<dyn Fn() -> Date + Send + Sync>,
    last: Mutex<Option<(Stamp, Arc<Results>)>>,
}

/// Everything that one version of the files leads to.
struct Results {
    folder: PathBuf,
    today: Date,
    /// None if the documents weren't read yet.
    facts: Option<FactsFile>,
    outcomes: Vec<Outcome>,
}

/// The day, and the size and time of every file that the results depend on.
type Stamp = (Date, Vec<Option<(u64, SystemTime)>>);

/// Shows the page until the program is stopped. `ready` gets its address.
pub fn serve(
    folder: PathBuf,
    today: Box<dyn Fn() -> Date + Send + Sync>,
    ready: impl FnOnce(&str),
) -> Result<()> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .context("can't open a port on this computer")?;
        let host = listener.local_addr()?.to_string();
        let secret = secret()?;
        let address = format!("http://{host}/{secret}/");
        let app = Arc::new(App {
            folder,
            host,
            today,
            last: Mutex::new(None),
        });
        ready(&address);
        axum::serve(listener, routes(&secret, app)).await?;
        Ok(())
    })
}

fn secret() -> Result<String> {
    let mut bytes = [0_u8; 16];
    getrandom::fill(&mut bytes).map_err(|e| anyhow::anyhow!("no random numbers: {e}"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

fn routes(secret: &str, app: Arc<App>) -> Router {
    let pages = Router::new()
        .route("/", get(home))
        .route("/result/{key}", get(result))
        .route("/photo/{key}/{number}", get(photo))
        .route("/style.css", get(|| asset("text/css", STYLE)))
        .route("/icon.svg", get(|| asset("image/svg+xml", ICON)))
        .route("/grotesk.woff2", get(|| font(GROTESK)))
        .route("/script.js", get(|| asset("text/javascript", SCRIPT)));
    Router::new()
        .nest(&format!("/{secret}/"), pages)
        .fallback(|| async { not_found() })
        .layer(from_fn_with_state(Arc::clone(&app), guard))
        .with_state(app)
}

/// Another website can point its own name at this computer. Its requests then
/// have that name as the host.
async fn guard(State(app): State<Arc<App>>, request: Request, next: Next) -> Response {
    let host = request.headers().get(header::HOST);
    let mut response = if host.is_some_and(|h| h.as_bytes() == app.host.as_bytes()) {
        next.run(request).await
    } else {
        not_found()
    };
    let headers = response.headers_mut();
    for (name, value) in [
        (header::CONTENT_SECURITY_POLICY, POLICY),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::REFERRER_POLICY, "no-referrer"),
        (header::CACHE_CONTROL, "no-store"),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    for name in ["cross-origin-resource-policy", "cross-origin-opener-policy"] {
        headers.insert(name, HeaderValue::from_static("same-origin"));
    }
    response
}

async fn asset(kind: &'static str, text: &'static str) -> impl IntoResponse {
    ([(header::CONTENT_TYPE, kind)], text)
}

async fn font(bytes: &'static [u8]) -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "font/woff2")], bytes)
}

async fn home(State(app): State<Arc<App>>) -> Response {
    page(app.results().and_then(|r| view::page(&r, None)))
}

async fn result(State(app): State<Arc<App>>, UrlPath(key): UrlPath<String>) -> Response {
    match app.results() {
        Ok(r) if r.position(&key).is_none() => not_found(),
        r => page(r.and_then(|r| view::page(&r, Some(&key)))),
    }
}

async fn photo(
    State(app): State<Arc<App>>,
    UrlPath((key, number)): UrlPath<(String, usize)>,
) -> Response {
    let photo = app
        .results()
        .ok()
        .and_then(|r| document::photo(&r, r.outcomes.get(r.position(&key)?)?, number));
    photo.map_or_else(not_found, |(kind, bytes)| {
        ([(header::CONTENT_TYPE, kind)], bytes).into_response()
    })
}

fn page(html: Result<String>) -> Response {
    match html.or_else(|e| view::problem(&format!("{e:#}"))) {
        Ok(html) => Html(html).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

fn not_found() -> Response {
    (StatusCode::NOT_FOUND, "Not found").into_response()
}

impl App {
    /// Reads the documents again only if a file or the day has changed.
    fn results(&self) -> Result<Arc<Results>> {
        let today = (self.today)();
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((stamp, results)) = &*last
            && *stamp == self.stamp(today, results.facts.as_ref())
        {
            return Ok(Arc::clone(results));
        }
        let path = folder::facts_path(&self.folder);
        let facts = if path.exists() {
            Some(folder::load_facts(&path)?.0)
        } else {
            None
        };
        // Taken first, so a change while reading isn't missed.
        let stamp = self.stamp(today, facts.as_ref());
        let answers = answers::load(&self.folder)?;
        let outcomes = folder::results(&self.folder, facts.as_ref(), &answers, today)?;
        let results = Arc::new(Results {
            folder: self.folder.clone(),
            today,
            facts,
            outcomes,
        });
        *last = Some((stamp, Arc::clone(&results)));
        Ok(results)
    }

    fn stamp(&self, today: Date, facts: Option<&FactsFile>) -> Stamp {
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
                let m = std::fs::metadata(self.folder.join(name)).ok()?;
                Some((m.len(), m.modified().ok()?))
            });
        (today, files.collect())
    }
}

impl Results {
    /// Names a result in an address. It stays the same when others come or go.
    fn key(&self, index: usize) -> String {
        let name = |o: &Outcome| format!("{} {} {}", o.file, o.id, o.action.label());
        let own = name(&self.outcomes[index]);
        let before = &self.outcomes[..index];
        let twin = before.iter().filter(|o| name(o) == own).count();
        // FNV-1a. Only has to be stable, not secret.
        let hash = own.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        });
        format!("{hash:016x}-{twin}")
    }

    fn position(&self, key: &str) -> Option<usize> {
        (0..self.outcomes.len()).find(|i| self.key(*i) == key)
    }

    fn command(&self, o: &Outcome) -> Option<String> {
        output::answer_command(o, &self.outcomes, &self.folder)
    }
}

/// Opens the page in the user's browser.
pub fn browse(address: &str) -> Result<()> {
    open::that_detached(address).context("can't open the browser")
}
