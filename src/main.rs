#![expect(clippy::print_stdout, reason = "this is a command-line program")]

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use jiff::civil::Date;
use lastsafeday::{added, check, dates::show, demo, facts::FactsFile, output, read};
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

fn run_check(path: &Path, today: Date) -> Result<()> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("can't read {}", path.display()))?;
    let facts: FactsFile = serde_json::from_str(&text)
        .with_context(|| format!("{} doesn't follow the facts format", path.display()))?;
    let folder = folder_of(path);
    let outcomes = quietly(|| check::run(&facts, &|f| read::read(folder, f), today));
    finish(folder, outcomes, today)?;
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
    print!("{}", output::summary(&outcomes));
    println!("\nReport: {}", out.join("report.html").display());
    Ok(())
}
