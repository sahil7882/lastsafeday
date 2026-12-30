//! Date rules and edge cases. The expected dates were worked out separately.

use jiff::ToSpan;
use jiff::civil::{Date, date};
use lastsafeday::dates::*;

fn months(n: i32) -> Period {
    Period::new(n, Unit::Months)
}
fn days(n: i32) -> Period {
    Period::new(n, Unit::Days)
}
fn gym_end() -> Date {
    term_end(date(2026, 3, 1), months(12), None, 0).unwrap()
}

#[test]
fn twelve_months_from_1_march() {
    assert_eq!(gym_end(), date(2027, 2, 28));
}

#[test]
fn sixty_days_notice() {
    assert_eq!(
        notice_deadline(gym_end(), days(60)).unwrap(),
        date(2026, 12, 30)
    );
}

#[test]
fn two_months_notice() {
    assert_eq!(
        notice_deadline(gym_end(), months(2)).unwrap(),
        date(2026, 12, 28)
    );
}

#[test]
fn three_weeks_notice() {
    let p = Period::new(3, Unit::Weeks);
    assert_eq!(notice_deadline(gym_end(), p).unwrap(), date(2027, 2, 7));
}

#[test]
fn missed_deadline_moves_to_next_term() {
    let next = next_notice_deadline(
        date(2026, 3, 1),
        months(12),
        Some(months(12)),
        days(60),
        date(2027, 1, 15),
    )
    .unwrap()
    .unwrap();
    assert_eq!(next.deadline, date(2027, 12, 31));
    assert_eq!(next.term_end, date(2028, 2, 29));
    assert_eq!(next.missed, Some(date(2026, 12, 30)));
}

#[test]
fn deadline_day_itself_is_not_missed() {
    let next = next_notice_deadline(
        date(2026, 3, 1),
        months(12),
        Some(months(12)),
        days(60),
        date(2026, 12, 30),
    )
    .unwrap()
    .unwrap();
    assert_eq!(next.deadline, date(2026, 12, 30));
    assert_eq!(next.missed, None);
}

#[test]
fn missed_without_renewal_has_no_next() {
    let next = next_notice_deadline(
        date(2026, 3, 1),
        months(12),
        None,
        days(60),
        date(2027, 1, 15),
    );
    assert_eq!(next.unwrap(), None);
}

#[test]
fn warranty_24_months() {
    assert_eq!(
        term_end(date(2025, 5, 14), months(24), None, 0).unwrap(),
        date(2027, 5, 13)
    );
}

#[test]
fn leap_day_start() {
    assert_eq!(
        term_end(date(2024, 2, 29), months(12), None, 0).unwrap(),
        date(2025, 2, 28)
    );
    let year = Period::new(1, Unit::Years);
    assert_eq!(
        term_end(date(2024, 2, 29), year, None, 0).unwrap(),
        date(2025, 2, 28)
    );
}

#[test]
fn month_end_starts() {
    assert_eq!(
        term_end(date(2026, 1, 31), months(1), None, 0).unwrap(),
        date(2026, 2, 28)
    );
    assert_eq!(
        term_end(date(2026, 8, 31), months(6), None, 0).unwrap(),
        date(2027, 2, 28)
    );
}

#[test]
fn renewals_count_from_original_start() {
    let end = term_end(date(2026, 1, 31), months(1), Some(months(1)), 1).unwrap();
    assert_eq!(end, date(2026, 3, 30));
}

#[test]
fn rolling_thirty_days() {
    let end = end_if_given(date(2026, 12, 23), days(30), Anchor::AnyTime).unwrap();
    assert_eq!(end, date(2027, 1, 22));
}

#[test]
fn quarter_end_notice() {
    let end = end_if_given(date(2026, 12, 23), months(3), Anchor::EndOfQuarter).unwrap();
    assert_eq!(end, date(2027, 3, 31));
}

#[test]
fn month_and_year_end_notice() {
    let given = date(2026, 12, 23);
    assert_eq!(
        end_if_given(given, months(1), Anchor::EndOfMonth).unwrap(),
        date(2027, 1, 31)
    );
    assert_eq!(
        end_if_given(given, months(1), Anchor::EndOfYear).unwrap(),
        date(2027, 12, 31)
    );
}

#[test]
fn period_end_on_the_exact_day_counts() {
    let end = end_if_given(date(2026, 12, 1), days(30), Anchor::EndOfMonth).unwrap();
    assert_eq!(end, date(2026, 12, 31));
}

#[test]
fn last_day_to_give_notice() {
    let last = |end, notice, anchor| last_notice_for(end, notice, anchor).unwrap();
    for (end, notice, anchor, expected) in [
        (
            date(2027, 3, 31),
            months(3),
            Anchor::EndOfQuarter,
            date(2026, 12, 31),
        ),
        (
            date(2027, 3, 31),
            days(42),
            Anchor::EndOfQuarter,
            date(2027, 2, 17),
        ),
        // 31 March could be too late for 30 June, so the earlier day is used.
        (
            date(2027, 6, 30),
            months(3),
            Anchor::EndOfQuarter,
            date(2027, 3, 30),
        ),
        (
            date(2027, 2, 28),
            months(1),
            Anchor::EndOfMonth,
            date(2027, 1, 28),
        ),
        (
            date(2027, 12, 31),
            months(1),
            Anchor::EndOfYear,
            date(2027, 11, 30),
        ),
        // 31 January 2027 is a Sunday, so a Friday leaves no business day.
        (
            date(2027, 1, 31),
            Period::new(1, Unit::BusinessDays),
            Anchor::EndOfMonth,
            date(2027, 1, 28),
        ),
    ] {
        assert_eq!(last(end, notice, anchor), expected, "{notice} to {end}");
    }
}

#[test]
fn notice_on_the_last_day_is_never_too_late() {
    let notices = [
        days(1),
        days(14),
        days(30),
        days(42),
        months(1),
        months(3),
        months(6),
        Period::new(10, Unit::BusinessDays),
    ];
    for anchor in [Anchor::EndOfMonth, Anchor::EndOfQuarter, Anchor::EndOfYear] {
        for notice in notices {
            let mut today = date(2026, 12, 1);
            while today < date(2028, 4, 1) {
                let end = end_if_given(today, notice, anchor).unwrap();
                let last = last_notice_for(end, notice, anchor).unwrap();
                assert!(
                    end_if_given(last, notice, anchor).unwrap() <= end,
                    "{notice} on {today}"
                );
                if notice.unit == Unit::Days {
                    let after = last.tomorrow().unwrap();
                    assert!(last >= today, "{notice} on {today}");
                    assert!(
                        end_if_given(after, notice, anchor).unwrap() > end,
                        "{notice} on {today}"
                    );
                }
                today = today.tomorrow().unwrap();
            }
        }
    }
}

#[test]
fn ten_business_days() {
    let p = Period::new(10, Unit::BusinessDays);
    assert_eq!(
        notice_deadline(date(2026, 12, 18), p).unwrap(),
        date(2026, 12, 4)
    );
}

#[test]
fn passport_reminder_nine_months() {
    let r = reminders(date(2031, 5, 2), date(2026, 12, 23), true);
    assert_eq!(
        r,
        vec![Reminder {
            on: date(2030, 8, 2),
            act_now: false
        }]
    );
}

#[test]
fn both_reminders_missed_become_one_act_now() {
    let r = reminders(date(2026, 12, 30), date(2026, 12, 23), false);
    assert_eq!(
        r,
        vec![Reminder {
            on: date(2026, 12, 23),
            act_now: true
        }]
    );
}

#[test]
fn one_reminder_missed() {
    let r = reminders(date(2026, 12, 30), date(2026, 12, 10), false);
    assert_eq!(
        r,
        vec![
            Reminder {
                on: date(2026, 12, 10),
                act_now: true
            },
            Reminder {
                on: date(2026, 12, 23),
                act_now: false
            },
        ]
    );
}

#[test]
fn reminders_in_the_future_and_after_the_deadline() {
    let r = reminders(date(2026, 12, 30), date(2026, 6, 1), false);
    assert_eq!(
        r.iter().map(|r| r.on).collect::<Vec<_>>(),
        [date(2026, 11, 30), date(2026, 12, 23)]
    );
    assert!(r.iter().all(|r| !r.act_now));
    assert!(reminders(date(2026, 12, 30), date(2026, 12, 31), false).is_empty());
}

#[test]
fn absurd_periods_are_errors_not_panics() {
    assert!(
        term_end(
            date(2026, 3, 1),
            Period::new(i32::MAX, Unit::Years),
            None,
            0
        )
        .is_err()
    );
    assert!(notice_deadline(date(2026, 3, 1), Period::new(i32::MAX, Unit::BusinessDays)).is_err());
    assert!(term_end(date(2026, 3, 1), months(0), None, 0).is_err());
    assert!(end_if_given(date(2026, 3, 1), days(-5), Anchor::AnyTime).is_err());
}

/// Day by day, as someone would count on a calendar.
fn counted(mut d: Date, n: i32, step: i32) -> Date {
    use jiff::civil::Weekday::{Saturday, Sunday};
    let mut left = n;
    while left > 0 {
        d = d.checked_add(step.days()).unwrap();
        if !matches!(d.weekday(), Saturday | Sunday) {
            left -= 1;
        }
    }
    d
}

#[test]
fn business_days_are_the_same_as_counted_one_by_one() {
    // Every day of two weeks, so that weekends come at every place.
    for day in 1..=14 {
        let from = date(2026, 6, day);
        for n in (1..=40).chain([99, 100, 101, 261, 1000]) {
            let p = Period::new(n, Unit::BusinessDays);
            assert_eq!(
                notice_deadline(from, p).unwrap(),
                counted(from, n, -1),
                "{from} {n}"
            );
            let end = end_if_given(from, p, Anchor::AnyTime).unwrap();
            assert_eq!(end, counted(from, n, 1), "{from} {n}");
        }
    }
}

#[test]
fn old_contracts_that_renew_often_are_quick() {
    let started = std::time::Instant::now();
    let p = |n| Period::new(n, Unit::BusinessDays);
    let today = date(2026, 12, 23);
    let next = next_notice_deadline(date(1700, 1, 1), p(1), Some(p(1)), p(5), today);
    assert_eq!(next.unwrap().unwrap().deadline, today);
    // It took more than a minute. This is far from the limit on a slow computer.
    assert!(started.elapsed().as_secs() < 10, "{:?}", started.elapsed());
}
