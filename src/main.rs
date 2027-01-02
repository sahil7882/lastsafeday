#![expect(clippy::print_stdout, reason = "this is a command-line program")]

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use jiff::civil::Date;
use lastsafeday::answers::{self, Answer};
use lastsafeday::facts::{FactType, FactsFile};
use lastsafeday::folder::{self, quietly};
use lastsafeday::{added, ai, check, dates::show, demo, output, read, scan, web};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

/// Finds the last safe day to act in your paperwork.
///
/// Without a command, it opens the page in the browser, where you choose the folder.
#[derive(Parser)]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Clone, Copy, PartialEq, clap::ValueEnum)]
enum Reader {
    /// A model on this computer, with Ollama.
    Local,
    /// Claude, on Anthropic's servers.
    Claude,
    /// GPT, on OpenAI's servers.
    #[value(name = "openai")]
    OpenAi,
    /// Gemini, on Google's servers.
    Gemini,
}

impl Reader {
    fn service(self) -> Option<ai::Service> {
        match self {
            Self::Local => None,
            Self::Claude => Some(ai::Service::Claude),
            Self::OpenAi => Some(ai::Service::OpenAi),
            Self::Gemini => Some(ai::Service::Gemini),
        }
    }
}

#[derive(Subcommand)]
enum Command {
    /// Read the documents in a folder with an AI model, on this computer or online.
    ///
    /// On this computer, it needs Ollama (https://ollama.com), and documents aren't sent
    /// anywhere, unless you give another address with --ollama. The next time, only new and changed documents are read.
    Scan {
        #[arg(default_value = ".")]
        folder: PathBuf,
        /// Who reads the documents. An online service reads better, but the documents are
        /// sent there, and your API key pays for it.
        #[arg(long, value_enum, default_value_t = Reader::Local)]
        with: Reader,
        /// Send the documents to the online service without asking first.
        #[arg(long)]
        yes: bool,
        /// A model that you installed with "ollama pull", or a model of the online service.
        #[arg(long)]
        model: Option<String>,
        /// Read all documents again, and replace facts.json.
        #[arg(long)]
        replace: bool,
        /// The port that Ollama uses on this computer.
        #[arg(long, default_value_t = ai::PORT)]
        port: u16,
        /// Where Ollama runs, if it isn't this computer, such as ollama:11434 in a container.
        ///
        /// Documents are then sent there, without encryption.
        #[arg(long, value_name = "NAME:PORT", value_parser = ai::Address::parse, conflicts_with = "port")]
        ollama: Option<ai::Address>,
        /// Use this date as today (YYYY-MM-DD).
        #[arg(long)]
        today: Option<Date>,
    },
    /// Check the facts an AI reported and calculate the deadlines.
    Check {
        /// The facts file. The documents must be in the same folder or below it.
        facts: PathBuf,
        /// Use this date as today (YYYY-MM-DD).
        #[arg(long)]
        today: Option<Date>,
    },
    /// Show the results in the browser, next to the documents they come from.
    ///
    /// Only this computer can open the page, until you stop the program with Ctrl+C.
    Open {
        #[arg(default_value = ".")]
        folder: PathBuf,
        /// Choose the folder in the page. It starts with the one from last time.
        #[arg(long, conflicts_with = "folder")]
        choose: bool,
        /// Only print the address.
        #[arg(long)]
        no_browser: bool,
        /// The model that reads documents when you start it in the page.
        #[arg(long, default_value = ai::DEFAULT_MODEL)]
        model: String,
        /// The port that Ollama uses on this computer.
        #[arg(long, default_value_t = ai::PORT)]
        port: u16,
        /// Where Ollama runs, if it isn't this computer, such as ollama:11434 in a container.
        ///
        /// Documents are then sent there, without encryption.
        #[arg(long, value_name = "NAME:PORT", value_parser = ai::Address::parse, conflicts_with = "port")]
        ollama: Option<ai::Address>,
        /// Where the page listens, such as 0.0.0.0:8080 in a container.
        ///
        /// Other computers may then reach it. It has no login and no encryption.
        #[arg(long, value_name = "ADDRESS:PORT")]
        listen: Option<SocketAddr>,
        /// The name and port that the browser uses, if they are other ones than in --listen.
        #[arg(long, value_name = "NAME:PORT", value_parser = web::parse_host)]
        host: Option<String>,
        /// Use this date as today (YYYY-MM-DD).
        #[arg(long)]
        today: Option<Date>,
    },
    /// Print a document's text, as the checks see it. Copy quotes from here.
    Text {
        #[arg(required = true)]
        files: Vec<PathBuf>,
    },
    /// Answer a question from the results, then check again.
    ///
    /// The result is never READY, because the document doesn't confirm your answer.
    /// A new answer replaces the old one.
    #[command(
        after_help = "Examples:\n  lastsafeday answer phone start_date 2026-04-03\n  lastsafeday answer car notice_period 30 days"
    )]
    Answer {
        /// The id shown with the question.
        id: String,
        /// The fact you know, such as start_date or notice_period.
        #[arg(value_parser = answers::parse_fact)]
        fact: FactType,
        /// A date (YYYY-MM-DD), a period such as 30 days, yes or no, or end_of_term.
        #[arg(required = true)]
        value: Vec<String>,
        /// The document, if several have the same id.
        #[arg(long)]
        file: Option<String>,
        /// The folder with facts.json.
        #[arg(long, default_value = ".")]
        folder: PathBuf,
        /// Use this date as today (YYYY-MM-DD).
        #[arg(long)]
        today: Option<Date>,
    },
    /// Add a date by hand, with no AI.
    Add {
        title: String,
        /// YYYY-MM-DD
        date: Date,
        /// The folder whose report the date belongs to.
        #[arg(long, default_value = ".")]
        folder: PathBuf,
        /// Use this date as today (YYYY-MM-DD).
        #[arg(long)]
        today: Option<Date>,
    },
    /// Try it on made-up documents. Writes to ./lastsafeday-demo and uses a fixed date.
    Demo,
}

/// The day where the user is. This and `clock` are the only places that read the clock.
fn day() -> Date {
    jiff::ZonedDateTime::now().date()
}

/// The same, but never a guess: in a container, the day could be that of another place,
/// and a deadline a day off.
fn clock() -> Result<Date> {
    let zone = jiff::tz::TimeZone::try_system().ok();
    anyhow::ensure!(
        zone.is_some_and(|z| !z.is_unknown()),
        "the time zone isn't known here, so today could be the wrong day. Set it, such as TZ=Europe/Berlin, or use --today"
    );
    Ok(day())
}

fn main() -> Result<()> {
    let now = |today: Option<Date>| today.map_or_else(clock, Ok);
    let Some(command) = Cli::parse().command else {
        return without_terminal();
    };
    match command {
        Command::Check { facts, today } => run_check(&facts, now(today)?),
        Command::Add {
            title,
            date,
            folder,
            today,
        } => {
            let today = now(today)?;
            anyhow::ensure!(folder.is_dir(), "{} isn't a folder", folder.display());
            added::save(&folder, added::Added::new(&title, date)?)?;
            let facts = folder.join("facts.json");
            if facts.exists() {
                return run_check(&facts, today);
            }
            if folder::checked_path(&folder).exists() {
                println!("Saved. The date will be in the report the next time you run a check.");
                return Ok(());
            }
            finish(&folder, &folder::results(&folder, None, &[], today)?, today)
        }
        Command::Scan {
            folder,
            with,
            yes,
            model,
            replace,
            port,
            ollama,
            today,
        } => {
            // A problem has to show up before the reading, which can take long or cost
            // money. The day itself is asked for after it, because it can be another one.
            now(today)?;
            let path = folder::facts_path(&folder);
            let plan = scan::plan(&folder, replace)?;
            anyhow::ensure!(
                replace || plan.known || !path.exists(),
                "{} is from something else than the last scan. Use --replace to read all documents and replace it",
                path.display()
            );
            anyhow::ensure!(
                !plan.is_empty(),
                "there are no documents in {}",
                folder.display()
            );
            let new = plan.to_read().count();
            match plan.files.len() - new {
                0 => {}
                1 => println!("1 document hasn't changed."),
                n => println!("{n} documents haven't changed."),
            }
            let reader: Option<Box<dyn ai::Reader>> = if new == 0 {
                println!("Nothing new to read.");
                None
            } else if let Some(service) = with.service() {
                let model = model.unwrap_or_else(|| service.default_model().into());
                // A wrong key shows up before the question.
                let online = ai::Online::connect(service, &model)?;
                anyhow::ensure!(
                    yes || agrees(&plan, service, &model)?,
                    "Nothing was sent. Use --yes if nobody can answer the question"
                );
                Some(Box::new(online))
            } else {
                let model = model.as_deref().unwrap_or(ai::DEFAULT_MODEL);
                let at = ollama.unwrap_or_else(|| ai::Address::here(port));
                if !at.is_here() {
                    println!("The documents are sent to Ollama at {at}.");
                }
                Some(Box::new(ai::Ollama::connect(&at, model)?))
            };
            let progress = |n: usize, file: &str| {
                println!("Reading {n} of {new}: {}", output::plain(file));
                true
            };
            quietly(|| scan::scan(&folder, &plan, reader.as_deref(), &progress))
                .context("nothing was changed")?
                .context("reading was stopped")?
                .save(&folder)?;
            println!();
            run_check(&path, now(today)?)
        }
        Command::Answer {
            id,
            fact,
            value,
            file,
            folder,
            today,
        } => {
            let today = now(today)?;
            let path = folder.join("facts.json");
            let file = find_document(&load_facts(&path)?, &id, file.as_deref())?;
            answers::save(&folder, Answer::new(file, id, fact, &value.join(" "))?)?;
            run_check(&path, today)
        }
        Command::Open {
            folder,
            choose,
            no_browser,
            model,
            port,
            ollama,
            listen,
            host,
            today,
        } => {
            anyhow::ensure!(folder.is_dir(), "{} isn't a folder", folder.display());
            let folder = (!choose).then_some(folder);
            // Asked for each page, because the program can run past midnight.
            now(today)?;
            let today = Box::new(move || today.unwrap_or_else(day));
            let mut place = web::Place::default();
            place.listen = listen.unwrap_or(place.listen);
            place.host = host;
            let ollama = ollama.unwrap_or_else(|| ai::Address::here(port));
            web::serve(folder, today, model, ollama, place, |address| {
                println!("Your deadlines: {address}\nPress Ctrl+C to stop.");
                if !no_browser && web::browse(address).is_err() {
                    println!("The browser didn't open. Copy the address into it.");
                }
            })
        }
        Command::Text { files } => {
            print_text(&files);
            Ok(())
        }
        Command::Demo => {
            let facts = demo::write(Path::new("."))?;
            println!(
                "Made-up documents, as if today were {}.\n",
                show(demo::TODAY)
            );
            run_check(&facts, demo::TODAY)
        }
    }
}

/// Someone may have started the program with a double click. Then a new window
/// shows what it prints, and closes when it ends.
fn without_terminal() -> Result<()> {
    let shown = |address: &str| {
        println!("Your deadlines are in the browser: {address}\n");
        println!("Keep this window open. Close it when you are done.");
        println!("For other commands, run: lastsafeday --help");
        if web::browse(address).is_err() {
            println!("\nThe browser didn't open. Copy the address into it.");
        }
    };
    let ended = clock().and_then(|_| {
        web::serve(
            None,
            Box::new(day),
            ai::DEFAULT_MODEL.into(),
            ai::Address::here(ai::PORT),
            web::Place::default(),
            shown,
        )
    });
    if let Err(e) = &ended {
        println!("It can't start: {e:#}\nPress Enter to close this window.");
        let _ = std::io::stdin().read_line(&mut String::new());
    }
    ended
}

/// Asks before documents leave this computer.
fn agrees(plan: &scan::Plan, service: ai::Service, model: &str) -> Result<bool> {
    println!(
        "These documents are sent to {}, with everything in them, also ID numbers:",
        service.company()
    );
    for f in plan.to_read() {
        println!("  {}", output::plain(&f.name));
    }
    if let Some(warning) = service.warning() {
        println!("{warning}");
    }
    println!("{model} reads them, and your API key pays for it. Send them? Type yes:");
    let mut answer = String::new();
    std::io::stdin().read_line(&mut answer)?;
    Ok(answer.trim().eq_ignore_ascii_case("yes"))
}

fn load_facts(path: &Path) -> Result<FactsFile> {
    let (facts, changed) = folder::load_facts(path)?;
    if changed {
        println!("Removed ID numbers from {}.\n", path.display());
    }
    Ok(facts)
}

/// The document that an answer belongs to.
fn find_document(facts: &FactsFile, id: &str, file: Option<&str>) -> Result<String> {
    let mut found = check::obligations(facts);
    found.retain(|(d, i)| i == id && file.is_none_or(|f| f == d.file));
    let names: Vec<&str> = found.iter().map(|(d, _)| d.file.as_str()).collect();
    match found.as_slice() {
        [] => anyhow::bail!(
            "No result has this id{}. Use the id shown after \"Answer with\".",
            if file.is_some() { " and file" } else { "" }
        ),
        [(d, _)] => Ok(d.file.clone()),
        _ => anyhow::bail!(
            "Several documents have this id. Add --file with one of: {}",
            output::plain(&names.join(", "))
        ),
    }
}

fn run_check(path: &Path, today: Date) -> Result<()> {
    let facts = load_facts(path)?;
    let folder = folder_of(path);
    let answers = answers::load(folder)?;
    finish(
        folder,
        &folder::results(folder, Some(&facts), &answers, today)?,
        today,
    )?;
    let known = check::obligations(&facts);
    for a in &answers {
        if !known
            .iter()
            .any(|(d, id)| d.file == a.file && *id == a.obligation_id)
        {
            let what = format!(
                "{} of {} in {}",
                a.fact_type.label(),
                a.obligation_id,
                a.file
            );
            println!("Not used: your answer for the {}.", output::plain(&what));
        }
    }
    std::fs::write(folder::checked_path(folder), "")?;
    Ok(())
}

fn print_text(files: &[PathBuf]) {
    for path in files {
        let source = path.file_name().and_then(|n| n.to_str()).map_or_else(
            || read::Source::unreadable("it has no usable file name"),
            |name| quietly(|| read::read(folder_of(path), name)),
        );
        print!("{}", read::printable(&path.display().to_string(), &source));
    }
}

fn folder_of(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

fn finish(folder: &Path, outcomes: &[check::Outcome], today: Date) -> Result<()> {
    let out = output::write_all(folder, outcomes, today)?;
    print!("{}", output::summary(outcomes, folder));
    println!("\nReport: {}", out.join("report.html").display());
    Ok(())
}
