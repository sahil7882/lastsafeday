//! All date calculation. No AI, no network, no clock: today is always passed in.

use anyhow::{Context, Result, ensure};
use jiff::ToSpan;
use jiff::civil::{Date, Weekday};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Longer periods are treated as misreadings.
const MAX_YEARS: i32 = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    Days,
    BusinessDays,
    Weeks,
    Months,
    Years,
}

#[derive(Debug, Clone, Copy, Eq)]
pub struct Period {
    pub n: i32,
    pub unit: Unit,
}

impl Period {
    pub fn new(n: i32, unit: Unit) -> Self {
        Self { n, unit }
    }

    fn check(self) -> Result<()> {
        let per_year = match self.unit {
            Unit::Days | Unit::BusinessDays => 366,
            Unit::Weeks => 53,
            Unit::Months => 12,
            Unit::Years => 1,
        };
        ensure!(
            self.n > 0 && self.n <= MAX_YEARS * per_year,
            "{self} isn't a usable period"
        );
        Ok(())
    }

    /// Months, days, business days.
    fn parts(self) -> (i32, i32, i32) {
        match self.unit {
            Unit::Days => (0, self.n, 0),
            Unit::Weeks => (0, self.n.saturating_mul(7), 0),
            Unit::Months => (self.n, 0, 0),
            Unit::Years => (self.n.saturating_mul(12), 0, 0),
            Unit::BusinessDays => (0, 0, self.n),
        }
    }
}

/// 1 year equals 12 months, and 2 weeks equals 14 days.
impl PartialEq for Period {
    fn eq(&self, other: &Self) -> bool {
        self.parts() == other.parts()
    }
}

impl std::fmt::Display for Period {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let unit = match self.unit {
            Unit::Days => "day",
            Unit::BusinessDays => "business day",
            Unit::Weeks => "week",
            Unit::Months => "month",
            Unit::Years => "year",
        };
        write!(f, "{} {unit}{}", self.n, if self.n == 1 { "" } else { "s" })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Anchor {
    EndOfTerm,
    EndOfMonth,
    EndOfQuarter,
    EndOfYear,
    AnyTime,
}

impl Anchor {
    /// The name in the facts format.
    pub fn name(self) -> &'static str {
        match self {
            Self::EndOfTerm => "end_of_term",
            Self::EndOfMonth => "end_of_month",
            Self::EndOfQuarter => "end_of_quarter",
            Self::EndOfYear => "end_of_year",
            Self::AnyTime => "any_time",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "end_of_term" => Self::EndOfTerm,
            "end_of_month" => Self::EndOfMonth,
            "end_of_quarter" => Self::EndOfQuarter,
            "end_of_year" => Self::EndOfYear,
            "any_time" => Self::AnyTime,
            _ => return None,
        })
    }
}

fn weekend(d: Date) -> bool {
    matches!(d.weekday(), Weekday::Saturday | Weekday::Sunday)
}

fn step_business_days(mut d: Date, n: i32, step: i32) -> Result<Date> {
    let mut left = n;
    while left > 0 {
        if left > 5 && !weekend(d) {
            // From a weekday, five business days are always a whole week.
            let weeks = left / 5;
            d = d.checked_add((step * weeks * 7).days())?;
            left -= weeks * 5;
            continue;
        }
        d = d.checked_add(step.days())?;
        if !weekend(d) {
            left -= 1;
        }
    }
    Ok(d)
}

/// Last day of the term after `renewals` renewals, always counted from the
/// original start so month-end dates don't drift.
pub fn term_end(
    start: Date,
    first: Period,
    renewal: Option<Period>,
    renewals: i32,
) -> Result<Date> {
    first.check()?;
    let (mut months, mut days, business) = first.parts();
    let mut business = business;
    if renewals > 0 {
        let r = renewal.context("no renewal length")?;
        r.check()?;
        let (m, d, b) = r.parts();
        months += m.checked_mul(renewals).context("too many renewals")?;
        days += d.checked_mul(renewals).context("too many renewals")?;
        business += b.checked_mul(renewals).context("too many renewals")?;
    }
    let moved = start.checked_add(months.months())?;
    // jiff uses the last day of the month when the day doesn't exist. That day
    // is already the end of the term, so nothing is subtracted.
    let clamped = moved.day() != start.day();
    let end = step_business_days(moved.checked_add(days.days())?, business, 1)?;
    if clamped && days == 0 && business == 0 {
        Ok(end)
    } else {
        Ok(end.checked_sub(1.day())?)
    }
}

/// Last day to give notice before `end`.
pub fn notice_deadline(end: Date, notice: Period) -> Result<Date> {
    notice.check()?;
    let (months, days, business) = notice.parts();
    let d = end.checked_sub(months.months())?.checked_sub(days.days())?;
    step_business_days(d, business, -1)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NextNotice {
    pub deadline: Date,
    pub term_end: Date,
    /// The most recent deadline that has already passed.
    pub missed: Option<Date>,
}

/// The first notice deadline on or after today, or None if it has passed and
/// the contract doesn't renew. `end(k)` is the end of the term after k renewals.
pub fn next_notice_from(
    end: impl Fn(i32) -> Result<Date>,
    renews: bool,
    notice: Period,
    today: Date,
) -> Result<Option<NextNotice>> {
    let mut missed = None;
    let mut k = 0;
    loop {
        let term_end = end(k)?;
        let deadline = notice_deadline(term_end, notice)?;
        if deadline >= today {
            return Ok(Some(NextNotice {
                deadline,
                term_end,
                missed,
            }));
        }
        if !renews {
            return Ok(None);
        }
        missed = Some(deadline);
        k += 1;
    }
}

pub fn next_notice_deadline(
    start: Date,
    first: Period,
    renewal: Option<Period>,
    notice: Period,
    today: Date,
) -> Result<Option<NextNotice>> {
    next_notice_from(
        |k| term_end(start, first, renewal, k),
        renewal.is_some(),
        notice,
        today,
    )
}

/// When the contract ends if notice is given on `given`.
/// `EndOfTerm` has no answer without a term, so it is an error here.
pub fn end_if_given(given: Date, notice: Period, anchor: Anchor) -> Result<Date> {
    notice.check()?;
    let (months, days, business) = notice.parts();
    let d = given
        .checked_add(months.months())?
        .checked_add(days.days())?;
    let d = step_business_days(d, business, 1)?;
    period_end(d, anchor)
}

/// Last day to give notice so that the contract ends on `end`, a period end.
/// Counting back and counting forward can differ when months have different
/// lengths or on weekends. This is a day that is in time either way.
pub fn last_notice_for(end: Date, notice: Period, anchor: Anchor) -> Result<Date> {
    let mut d = notice_deadline(end, notice)?;
    while end_if_given(d, notice, anchor)? > end {
        d = d.yesterday()?;
    }
    Ok(d)
}

/// First month, quarter or year end on or after `d`.
pub fn period_end(d: Date, anchor: Anchor) -> Result<Date> {
    let month = match anchor {
        Anchor::AnyTime => return Ok(d),
        Anchor::EndOfTerm => anyhow::bail!("notice counts back to the end of a term"),
        Anchor::EndOfMonth => d.month(),
        Anchor::EndOfQuarter => (d.month() + 2) / 3 * 3,
        Anchor::EndOfYear => 12,
    };
    Ok(Date::new(d.year(), month, 1)?.last_of_month())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reminder {
    pub on: Date,
    pub act_now: bool,
}

/// 30 and 7 days before, or 9 months before for passports. Reminders that are
/// already due become one "act now" reminder for today.
pub fn reminders(deadline: Date, today: Date, passport: bool) -> Vec<Reminder> {
    if deadline < today {
        return vec![];
    }
    let dates = if passport {
        vec![deadline.saturating_sub(9.months())]
    } else {
        vec![
            deadline.saturating_sub(30.days()),
            deadline.saturating_sub(7.days()),
        ]
    };
    let (due, later): (Vec<_>, Vec<_>) = dates.into_iter().partition(|d| *d <= today);
    let now = (!due.is_empty()).then_some(Reminder {
        on: today,
        act_now: true,
    });
    now.into_iter()
        .chain(later.into_iter().map(|on| Reminder { on, act_now: false }))
        .collect()
}

/// "30 Dec 2026", the same in every locale.
pub fn show(d: Date) -> String {
    d.strftime("%-d %b %Y").to_string()
}
