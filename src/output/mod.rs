//! Writes the report, calendar and letters, and prints the summary.

pub mod calendar;
pub mod letters;
pub mod report;

use crate::check::{About, Action, Outcome, Status};
use crate::dates::show;
use crate::facts::FactType;
use crate::store;
use anyhow::{Context, Result};
use jiff::civil::Date;
use std::path::{Path, PathBuf};

/// Writes everything to `folder`/lastsafeday and returns that path.
pub fn write_all(folder: &Path, outcomes: &[Outcome], today: Date) -> Result<PathBuf> {
    let out = folder.join("lastsafeday");
    std::fs::create_dir_all(&out).with_context(|| format!("can't create {}", out.display()))?;
    let save = |name: &str, text: String| store::replace(&out.join(name), &text);
    save("report.html", report::html(outcomes, today)?)?;
    save("deadlines.ics", calendar::ics(outcomes, today))?;
    for (name, text) in letters::letters(outcomes, today) {
        let path = out.join("letters").join(name);
        std::fs::create_dir_all(out.join("letters"))?;
        // Never overwrite a letter the user may have edited.
        if !path.exists() {
            store::replace(&path, &text)?;
        }
    }
    Ok(out)
}

pub fn status_word(s: Status) -> &'static str {
    match s {
        Status::Ready => "READY",
        Status::Check => "CHECK",
        Status::Answer => "ANSWER",
    }
}

/// "cancel by 30 Dec 2026", or the question if there is no usable date.
pub fn headline(o: &Outcome) -> String {
    match (o.status, o.date, &o.question) {
        (Status::Answer, _, Some(q)) if q.options.is_empty() => q.text.clone(),
        (Status::Answer, _, Some(q)) => format!("{} ({})", q.text, q.options.join(" or ")),
        (_, Some(d), _) if o.action == Action::Due => show(d),
        (_, Some(d), _) => format!("{} {}", o.action.label(), show(d)),
        _ => "no date found".into(),
    }
}

pub fn place(file: &str, page: Option<u32>) -> String {
    page.map_or_else(|| file.to_string(), |p| format!("{file}, page {p}"))
}

/// The command that answers a result's question. Ids and file names come from the
/// AI's input, so there is none if they could mean something to a shell.
fn answer_command(o: &Outcome, all: &[Outcome], folder: &Path) -> Option<String> {
    let safe = |s: &str, extra: &str| {
        s.starts_with(|c: char| c.is_ascii_alphanumeric())
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || extra.contains(c))
    };
    let form = match o.question.as_ref()?.about {
        About::Fact(t) => match t {
            FactType::Duration => "duration NUMBER UNIT",
            FactType::NoticePeriod => "notice_period NUMBER UNIT",
            FactType::RenewalLength => "renewal_length NUMBER UNIT",
            FactType::NoticeAnchor => "notice_anchor COUNTS_BACK_TO",
            FactType::AutoRenews => "auto_renews YES_OR_NO",
            FactType::StartDate => "start_date YYYY-MM-DD",
            FactType::EndDate => "end_date YYYY-MM-DD",
            FactType::ExpiryDate => "expiry_date YYYY-MM-DD",
            FactType::PurchaseDate => "purchase_date YYYY-MM-DD",
            FactType::TrialEnd => "trial_end YYYY-MM-DD",
            FactType::NoticeMethod | FactType::ReceivedByRule => return None,
        },
        About::AnyFact => "FACT VALUE",
        About::Nothing => return None,
    };
    if o.status != Status::Answer || !safe(&o.id, "-_") {
        return None;
    }
    let mut command = format!("lastsafeday answer {} {form}", o.id);
    if all.iter().any(|x| x.id == o.id && x.file != o.file) {
        if !safe(&o.file, "-_./ ") {
            return None;
        }
        command += &format!(" --file \"{}\"", o.file);
    }
    if folder != Path::new(".") {
        let folder = folder.display().to_string();
        let plain = !folder.contains(['"', '$', '`', '%', '!']);
        command += &format!(" --folder \"{}\"", if plain { &folder } else { "FOLDER" });
    }
    // Spaces stay, because a folder can have two in a row.
    command.retain(|c| !c.is_control());
    Some(command)
}

/// Text from documents on one line. It must not be able to control the terminal, or to
/// look like a line of ours.
pub fn plain(s: &str) -> String {
    /// They change the order in which text is shown.
    const TURNS: [char; 12] = [
        '\u{200e}', '\u{200f}', '\u{061c}', '\u{202a}', '\u{202b}', '\u{202c}', '\u{202d}',
        '\u{202e}', '\u{2066}', '\u{2067}', '\u{2068}', '\u{2069}',
    ];
    let shown = |c: &char| c.is_whitespace() || !c.is_control() && !TURNS.contains(c);
    let s: String = s.chars().filter(shown).collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn summary(outcomes: &[Outcome], folder: &Path) -> String {
    let width = outcomes
        .iter()
        .map(|o| plain(&o.full_title()).chars().count())
        .max()
        .unwrap_or(0)
        .min(40);
    let mut s = String::new();
    for o in outcomes {
        s += &format!(
            "{:<7} {:<width$}  {}\n",
            status_word(o.status),
            plain(&o.full_title()),
            plain(&headline(o))
        );
        if let Some(e) = o
            .evidence
            .first()
            .filter(|e| e.confirmed && o.status != Status::Answer)
        {
            s += &format!(
                "        {}: \"{}\"\n",
                plain(&place(&e.file, e.page)),
                plain(&e.quote)
            );
        }
        for n in &o.notes {
            s += &format!("        {}\n", plain(n));
        }
        if let Some(c) = answer_command(o, outcomes, folder) {
            s += &format!("        Answer with: {c}\n");
        }
    }
    s
}

/// Names a result in the calendar file and in the page's addresses. It stays the same
/// when others come or go, so importing a calendar again updates its events. ID numbers
/// are left out before, because a short number can be found from its hash.
pub fn key(outcomes: &[Outcome], index: usize) -> String {
    let name = |o: &Outcome| format!("{}\n{}\n{}", o.public_name(&o.file), o.id, o.action.label());
    let own = name(&outcomes[index]);
    let twin = outcomes[..index].iter().filter(|o| name(o) == own).count();
    // FNV-1a. Only has to be stable, not secret.
    let hash = own.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:016x}-{twin}")
}

/// A safe file name.
pub fn slug(s: &str) -> String {
    let s: String = s
        .chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                ' '
            }
        })
        .collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join("-");
    let s: String = s.chars().take(60).collect();
    if s.is_empty() { "deadline".into() } else { s }
}
