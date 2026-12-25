#![expect(clippy::print_stdout, reason = "this is a command-line program")]

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use jiff::civil::Date;
use lastsafeday::answers::{self, Answer};
use lastsafeday::facts::{FactType, FactsFile};
use lastsafeday::{added, ai, check, dates::show, demo, output, read, redact, scan};
use std::path::{Path, PathBuf};

/// Finds the last safe day to act in your paperwork.
#[derive(Parser)]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Read the documents in a folder with an AI model on this computer.
    ///
    /// Needs Ollama (https://ollama.com). Documents aren't sent anywhere.
    Scan {
        #[arg(default_value = ".")]
        folder: PathBuf,
        /// A model that you installed with "ollama pull".
        #[arg(long, default_value = ai::DEFAULT_MODEL)]
        model: String,
        /// Replace the facts.json from an earlier scan.
        #[arg(long)]
        replace: bool,
        /// The port that Ollama uses on this computer.
        #[arg(long, default_value_t = 11434)]
        port: u16,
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

fn main() -> Result<()> {
    // The only place that reads the clock.
    let now = |today: Option<Date>| today.unwrap_or_else(|| jiff::ZonedDateTime::now().date());
    match Cli::parse().command {
        Command::Check { facts, today } => run_check(&facts, now(today)),
        Command::Add {
            title,
            date,
            folder,
            today,
        } => {
            let today = now(today);
            anyhow::ensure!(folder.is_dir(), "{} isn't a folder", folder.display());
            added::save(&folder, added::Added { title, date })?;
            let facts = folder.join("facts.json");
            if facts.exists() {
                return run_check(&facts, today);
            }
            if folder.join("lastsafeday").join(".checked").exists() {
                println!("Saved. The date will be in the report the next time you run a check.");
                return Ok(());
            }
            finish(&folder, vec![], today)
        }
        Command::Scan {
            folder,
            model,
            replace,
            port,
            today,
        } => {
            let path = folder.join("facts.json");
            anyhow::ensure!(
                replace || !path.exists(),
                "{} already exists. Use --replace to read the documents again and replace it",
                path.display()
            );
            let files = scan::find(&folder)?;
            anyhow::ensure!(
                !files.is_empty(),
                "there are no documents in {}",
                folder.display()
            );
            let ollama = ai::Ollama::connect(port, &model)?;
            let progress = |n: usize, file: &str| {
                println!("Reading {n} of {}: {}", files.len(), output::plain(file));
            };
            let facts = quietly(|| scan::scan(&folder, &files, &|t| ollama.read(t), &progress));
            save_facts(&path, &facts)?;
            println!();
            run_check(&path, now(today))
        }
        Command::Answer {
            id,
            fact,
            value,
            file,
            folder,
            today,
        } => {
            let path = folder.join("facts.json");
            let file = find_document(&load_facts(&path)?, &id, file.as_deref())?;
            answers::save(&folder, Answer::new(file, id, fact, &value.join(" "))?)?;
            run_check(&path, now(today))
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

/// Also removes ID numbers from the file.
fn load_facts(path: &Path) -> Result<FactsFile> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("can't read {}", path.display()))?;
    let mut facts = serde_json::from_str(&text)
        .with_context(|| format!("{} doesn't follow the facts format", path.display()))?;
    if redact::facts(&mut facts) {
        save_facts(path, &facts)?;
        println!("Removed ID numbers from {}.\n", path.display());
    }
    Ok(facts)
}

fn save_facts(path: &Path, facts: &FactsFile) -> Result<()> {
    std::fs::write(path, serde_json::to_string_pretty(facts)?)
        .with_context(|| format!("can't write {}", path.display()))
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
    let outcomes = quietly(|| check::run(&facts, &answers, &|f| read::read(folder, f), today));
    finish(folder, outcomes, today)?;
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
    std::fs::write(folder.join("lastsafeday").join(".checked"), "")?;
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

/// Damaged files are reported in the results, not as a crash message.
fn quietly<T>(f: impl FnOnce() -> T) -> T {
    std::panic::set_hook(Box::new(|_| {}));
    let result = f();
    let _ = std::panic::take_hook();
    result
}

fn finish(folder: &Path, mut outcomes: Vec<check::Outcome>, today: Date) -> Result<()> {
    outcomes.extend(
        added::load(folder)?
            .iter()
            .map(|a| added::outcome(a, today)),
    );
    outcomes.sort_by_key(|o| (o.date.is_none(), o.date));
    let out = output::write_all(folder, &outcomes, today)?;
    print!("{}", output::summary(&outcomes, folder));
    println!("\nReport: {}", out.join("report.html").display());
    Ok(())
}
