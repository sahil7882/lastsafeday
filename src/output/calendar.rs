//! The calendar file. Reminders are separate all-day events, because many
//! calendars drop alarms when they import a file.

use super::{headline, slug};
use crate::check::{Action, Outcome, Status};
use crate::dates::show;
use chrono::{NaiveDate, TimeZone, Utc};
use icalendar::{Calendar, Component, Event, EventLike};
use jiff::civil::Date;

fn day(d: Date) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(
        d.year().into(),
        d.month().unsigned_abs().into(),
        d.day().unsigned_abs().into(),
    )
}

/// The deadline of a result, if it belongs in the calendar file. Questions have no
/// safe date, and some contracts have no last day.
pub fn deadline(o: &Outcome, today: Date) -> Option<Date> {
    o.last_day().filter(|d| *d >= today)
}

pub fn ics(outcomes: &[Outcome], today: Date) -> String {
    let mut calendar = Calendar::new();
    calendar.name("Last safe day");
    let stamp = day(today)
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .map(|d| Utc.from_utc_datetime(&d));
    let mut add = |uid: String, title: String, text: &str, on: Date| {
        let (Some(date), Some(stamp)) = (day(on), stamp) else {
            return;
        };
        let event = Event::new()
            .uid(&format!("{uid}@lastsafeday"))
            .timestamp(stamp)
            .summary(&title)
            .description(text)
            .all_day(date)
            .done();
        calendar.push(event);
    };
    for o in outcomes {
        let Some(date) = deadline(o, today) else {
            continue;
        };
        let check = if o.status == Status::Check {
            "Check: "
        } else {
            ""
        };
        let uid = slug(&format!("{} {} {}", o.file, o.id, o.action.label()));
        let what = if o.action == Action::EndsIfNoticeToday {
            format!("give notice by {}", show(date))
        } else {
            headline(o)
        };
        let mut text = what.clone();
        for n in &o.notes {
            text += &format!("\n{n}");
        }
        add(
            uid.clone(),
            format!("{check}{}: {what}", o.full_title()),
            &text,
            date,
        );
        for (i, r) in o.reminders.iter().filter(|r| r.on != date).enumerate() {
            let title = if r.act_now {
                format!("{check}Act now: {}, {what}", o.full_title())
            } else {
                format!("{check}Reminder: {}, {what}", o.full_title())
            };
            add(
                format!("{uid}-reminder-{}", i + 1),
                title,
                &format!("{text}\nDeadline: {}", show(date)),
                r.on,
            );
        }
    }
    calendar.to_string()
}
