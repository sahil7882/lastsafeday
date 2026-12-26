//! The calendar, with the last days to act and the reminders. It starts with
//! this week, because past days are of no use. Months can be chosen.

use super::Results;
use super::view::{answer, days, last_day};
use crate::check::{Outcome, Status};
use crate::dates::show;
use jiff::ToSpan;
use jiff::civil::{Date, Weekday};

pub struct Calendar {
    /// "Next 5 weeks" or "December 2026"
    pub title: String,
    /// It shows the next weeks, and not a month.
    pub soon: bool,
    pub earlier: String,
    pub later: String,
    pub weeks: Vec<Vec<Day>>,
    pub months: Vec<Month>,
}

/// A month to jump to.
pub struct Month {
    /// "2026-12", as in the address.
    pub address: String,
    pub name: String,
    /// Only for the first month of another year.
    pub year: String,
    pub count: usize,
    pub shown: bool,
}

pub struct Day {
    pub number: i8,
    pub month: String,
    /// "Wed 30 Dec 2026", for screen readers.
    pub name: String,
    /// Not in the chosen month, or already past.
    pub outside: bool,
    pub today: bool,
    /// From today until the next deadline: the time that is left.
    pub left: bool,
    /// From today, so that the script can show the time left for another one.
    pub from_today: i64,
    pub events: Vec<Event>,
    pub reminders: Vec<String>,
}

pub struct Event {
    pub key: String,
    pub title: String,
    pub what: String,
    pub confirmed: bool,
}

fn first(d: Date) -> Date {
    d.first_of_month()
}

fn address(month: Date) -> String {
    month.strftime("%Y-%m").to_string()
}

/// Reads "2026-12". Years far away are of no use, and could be out of range.
fn parse(month: &str) -> Option<Date> {
    let date: Date = format!("{month}-01").parse().ok()?;
    (1900..=2300).contains(&date.year()).then_some(date)
}

/// The weeks that the calendar starts with.
const WEEKS: usize = 5;

pub fn build(r: &Results, wanted: Option<&str>) -> Calendar {
    let events: Vec<(Date, usize)> = r
        .outcomes
        .iter()
        .enumerate()
        .filter_map(|(i, o)| Some((last_day(o)?, i)))
        .collect();
    let next = events.iter().map(|e| e.0).filter(|d| *d >= r.today).min();
    let month = wanted.and_then(parse);
    let mut day = month.unwrap_or(r.today);
    while day.weekday() != Weekday::Monday {
        day = day.saturating_sub(1.day());
    }
    let mut weeks = Vec::new();
    while match month {
        Some(m) => weeks.is_empty() || first(day) == m,
        None => weeks.len() < WEEKS,
    } {
        let mut week = Vec::new();
        for _ in 0..7 {
            week.push(one(r, day, month, next, &events));
            day = day.saturating_add(1.day());
        }
        weeks.push(week);
    }
    let from = month.unwrap_or(first(r.today));
    Calendar {
        title: month.map_or_else(
            || format!("Next {WEEKS} weeks"),
            |m| m.strftime("%B %Y").to_string(),
        ),
        soon: month.is_none(),
        earlier: address(from.saturating_sub(1.month())),
        later: address(from.saturating_add(1.month())),
        weeks,
        months: months(r.today, month, &events),
    }
}

fn one(
    r: &Results,
    day: Date,
    month: Option<Date>,
    next: Option<Date>,
    events: &[(Date, usize)],
) -> Day {
    let of_day = events.iter().filter(|e| e.0 == day);
    let reminds = |o: &&Outcome| {
        let on = |x: &crate::dates::Reminder| x.on == day && !x.act_now;
        o.status != Status::Answer && o.reminders.iter().any(on)
    };
    Day {
        number: day.day(),
        // Where a month begins, its name helps more than the number alone.
        month: if day.day() == 1 {
            day.strftime("%b").to_string()
        } else {
            String::new()
        },
        name: format!("{} {}", day.strftime("%a"), show(day)),
        outside: month.map_or(day < r.today, |m| first(day) != m),
        today: day == r.today,
        left: day >= r.today && next.is_some_and(|n| day <= n),
        from_today: days(day, r.today).unwrap_or(i64::MAX),
        events: of_day
            .map(|(_, i)| {
                let o = &r.outcomes[*i];
                Event {
                    key: r.key(*i),
                    title: o.full_title(),
                    what: answer(o).0,
                    confirmed: o.status == Status::Ready,
                }
            })
            .collect(),
        reminders: r
            .outcomes
            .iter()
            .filter(reminds)
            .map(Outcome::full_title)
            .collect(),
    }
}

/// The next twelve months, and any later ones with a deadline.
fn months(today: Date, shown: Option<Date>, events: &[(Date, usize)]) -> Vec<Month> {
    const LATER: usize = 6;
    let this = first(today);
    let mut all: Vec<Date> = (0..12).map(|n| this.saturating_add(n.months())).collect();
    let end = all[all.len() - 1];
    let mut later: Vec<Date> = events.iter().map(|e| first(e.0)).collect();
    later.retain(|m| *m > end);
    later.sort();
    later.dedup();
    all.extend(later.into_iter().take(LATER));
    let mut year = today.year();
    all.into_iter()
        .map(|m| Month {
            address: address(m),
            name: m.strftime("%b").to_string(),
            year: if std::mem::replace(&mut year, m.year()) == m.year() {
                String::new()
            } else {
                m.year().to_string()
            },
            count: events
                .iter()
                .filter(|e| first(e.0) == m && e.0 >= today)
                .count(),
            shown: shown == Some(m),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    #[test]
    fn months_name_the_year_only_when_it_changes() {
        let events = [
            (date(2027, 1, 5), 0),
            (date(2031, 5, 2), 1),
            (date(2020, 1, 1), 2),
        ];
        let all = months(date(2026, 11, 23), None, &events);
        let names: Vec<_> = all
            .iter()
            .map(|m| format!("{} {} {}", m.name, m.year, m.count))
            .collect();
        assert_eq!(names[..3], ["Nov  0", "Dec  0", "Jan 2027 1"]);
        assert_eq!((names.len(), names[12].as_str()), (13, "May 2031 1"));
    }

    #[test]
    fn only_real_months_are_accepted() {
        assert_eq!(parse("2026-12"), Some(jiff::civil::date(2026, 12, 1)));
        for bad in [
            "",
            "2026",
            "2026-13",
            "9999-12",
            "-001-01",
            "2026-12-01",
            "x",
        ] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }
}
