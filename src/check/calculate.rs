//! Works out the deadline for one obligation and applies the rules that need
//! more than one fact.

use super::group::{Group, Used};
use super::{About, Action, Evidence, Outcome, Question, Status, USES_ANSWER};
use crate::dates::*;
use crate::facts::{Document, FactType, Kind};
use crate::lang::{PeriodClass, Since, is_passport};
use crate::output::plain;
use crate::redact;
use crate::verify::{Checked, Value, Verdict, VerifiedFact, date_class, period_class};
use anyhow::Result;
use jiff::ToSpan;
use jiff::civil::Date;
use std::ops::Range;

/// Ends of successive terms: 0 is the first, 1 the first renewal, and so on.
struct Term<'a> {
    end: Box<dyn Fn(i32) -> Result<Date> + 'a>,
    /// The type that decides it, shown as the main quote when nothing else is.
    basis: Vec<FactType>,
}

struct Draft {
    action: Action,
    date: Option<Date>,
    term_end: Option<Date>,
    /// The last day to give notice for `date`, if the contract ends with a
    /// month, quarter or year.
    notice_by: Option<Date>,
    status: Status,
    notes: Vec<String>,
    question: Option<Question>,
    /// Facts used, most important first.
    used: Vec<FactType>,
}

impl Draft {
    fn new(action: Action) -> Self {
        Self {
            action,
            date: None,
            term_end: None,
            notice_by: None,
            status: Status::Ready,
            notes: vec![],
            question: None,
            used: vec![],
        }
    }
    fn ask(mut self, about: About, text: impl Into<String>, options: &[&str]) -> Self {
        self.status = Status::Answer;
        let options = options.iter().map(|o| o.to_string()).collect();
        self.question.get_or_insert(Question {
            text: text.into(),
            options,
            about,
        });
        self
    }
    fn check(&mut self, note: impl Into<String>) {
        self.status = self.status.max(Status::Check);
        self.notes.push(note.into());
    }
}

pub(super) struct Calculator<'a> {
    pub(super) g: &'a Group<'a>,
    pub(super) docs: &'a [Document],
    pub(super) checked: &'a [Checked],
    pub(super) groups: &'a [Group<'a>],
    pub(super) today: Date,
    pub(super) mixed: bool,
    /// About an ID document.
    pub(super) private: bool,
}

impl Calculator<'_> {
    fn fact(&self, t: FactType) -> Option<&Used> {
        self.g.facts.iter().find(|(_, f)| f.fact_type == t)
    }
    fn date(&self, t: FactType) -> Option<Date> {
        match self.fact(t)?.1.value {
            Some(Value::Date(d)) => Some(d),
            _ => None,
        }
    }
    fn period(&self, t: FactType) -> Option<Period> {
        match self.fact(t)?.1.value {
            Some(Value::Period(p)) => Some(p),
            _ => None,
        }
    }

    pub(super) fn outcomes(&self) -> Vec<Outcome> {
        let mut drafts = Vec::new();
        if let Some(d) = self.date(FactType::TrialEnd) {
            let mut t = Draft::new(Action::TrialEnds);
            t.date = Some(d);
            t.used.push(FactType::TrialEnd);
            drafts.push(t);
        }
        // Without a term or notice period there is no contract deadline to look for.
        let only_trial = !drafts.is_empty()
            && !self.g.facts.iter().any(|(_, f)| {
                matches!(
                    f.fact_type,
                    FactType::EndDate
                        | FactType::ExpiryDate
                        | FactType::Duration
                        | FactType::NoticePeriod
                )
            });
        if !only_trial {
            drafts.push(self.main().unwrap_or_else(|e| {
                Draft::new(Action::Unknown).ask(
                    About::Nothing,
                    format!("The date couldn't be calculated ({e}). What is it?"),
                    &[],
                )
            }));
        }
        drafts.into_iter().map(|d| self.finish(d)).collect()
    }

    fn terms(&self) -> Vec<Term<'_>> {
        let renewal = self.period(FactType::RenewalLength);
        let mut terms: Vec<Term<'_>> = Vec::new();
        for t in [FactType::EndDate, FactType::ExpiryDate] {
            if let Some(end) = self.date(t) {
                terms.push(Term {
                    end: Box::new(move |k| {
                        if k == 0 {
                            return Ok(end);
                        }
                        let r = renewal.ok_or_else(|| anyhow::anyhow!("no renewal length"))?;
                        term_end(end.checked_add(1.day())?, r, Some(r), k - 1)
                    }),
                    basis: vec![t],
                });
            }
        }
        if let Some(length) = self.period(FactType::Duration) {
            for t in [FactType::StartDate, FactType::PurchaseDate] {
                if let Some(start) = self.date(t) {
                    terms.push(Term {
                        end: Box::new(move |k| term_end(start, length, renewal, k)),
                        basis: vec![FactType::Duration, t],
                    });
                }
            }
        }
        terms
    }

    /// A length counted from delivery says nothing about a known purchase date.
    fn other_start(&self) -> Option<String> {
        let (doc, _) = self.fact(FactType::Duration)?;
        let length = self.period(FactType::Duration)?;
        let start = self.date(FactType::StartDate);
        let purchase = self.date(FactType::PurchaseDate);
        let known = |since: &Since| match since {
            Since::NotSaid => true,
            Since::Start => start.is_some(),
            Since::Purchase => purchase.is_some(),
            Since::Date(options) => [start, purchase]
                .into_iter()
                .flatten()
                .any(|d| options.contains(&d)),
            Since::SomethingElse => false,
        };
        let mut lengths = self.checked[*doc].analysis().periods.iter();
        lengths
            .any(|p| {
                p.class == Some(PeriodClass::Duration) && p.period == length && !known(&p.since)
            })
            .then(|| {
                let used = if start.is_some() {
                    FactType::StartDate
                } else {
                    FactType::PurchaseDate
                };
                format!(
                    "The length may be counted from something other than the {}.",
                    used.label()
                )
            })
    }

    /// An end date in the document that nobody reported, if the end was calculated from a
    /// length and no term ends on that date.
    fn unreported_end(&self, term: &Term<'_>) -> Option<Date> {
        /// Enough for a contract that renews every month for decades.
        const MAX_RENEWALS: i32 = 1000;
        let end = FactType::EndDate;
        if self.date(end).is_some() || self.date(FactType::ExpiryDate).is_some() {
            return None;
        }
        let (source, _) = self.fact(FactType::Duration)?;
        let renewals = match self.period(FactType::RenewalLength) {
            Some(_) => MAX_RENEWALS,
            None => 0,
        };
        let fits = |options: &[Date]| {
            let last = options.iter().max();
            (0..=renewals)
                .map_while(|k| (term.end)(k).ok())
                .take_while(|d| Some(d) <= last)
                .any(|d| options.contains(&d))
        };
        // A letter with a new length replaces the original's end date.
        self.g
            .docs
            .iter()
            .filter(|i| *source == self.g.root || *i == source)
            .flat_map(|i| &self.checked[*i].analysis().dates)
            .filter(|d| d.class == date_class(end) && !fits(&d.options))
            .map(|d| d.options[0])
            .find(|d| !self.claimed(end, Value::Date(*d)))
    }

    fn main(&self) -> Result<Draft> {
        let notice = self.period(FactType::NoticePeriod);
        let anchor = match self.fact(FactType::NoticeAnchor).map(|(_, f)| f.value) {
            Some(Some(Value::Anchor(a))) => Some(a),
            _ => None,
        };
        let renews = match self.fact(FactType::AutoRenews).map(|(_, f)| f.value) {
            Some(Some(Value::Bool(b))) => Some(b),
            _ => None,
        };
        let mut terms = self.terms();
        let mut firsts = terms
            .iter()
            .map(|t| (t.end)(0))
            .collect::<Result<Vec<_>>>()?;
        let expiry = self.fact(FactType::ExpiryDate).is_some();
        let mut draft = Draft::new(if expiry {
            Action::Expires
        } else {
            Action::Ends
        });

        // Rule 3: show the earlier of two possible dates and say why.
        if let (Some(min), Some(max)) = (firsts.iter().min().copied(), firsts.iter().max().copied())
            && min != max
        {
            draft.check(format!(
                "The document gives two possible end dates, {} and {}. The earlier one is used.",
                show(min),
                show(max)
            ));
            let i = firsts.iter().position(|d| *d == min).unwrap_or(0);
            terms.swap(0, i);
            firsts.swap(0, i);
        }
        let Some(term) = terms.first() else {
            return self.rolling(draft, notice, anchor, None);
        };
        let first_end = firsts[0];
        draft.used.extend(&term.basis);
        if terms.len() > 1 {
            draft.used.extend(terms[1..].iter().flat_map(|t| &t.basis));
        }

        if terms.iter().all(|t| t.basis[0] == FactType::Duration)
            && let Some(why) = self.other_start()
        {
            draft.check(why);
        }
        if let Some(other) = self.unreported_end(term) {
            draft.check(format!(
                "The document also gives {} as an end date, which doesn't fit the length. Check which one applies.",
                show(other)
            ));
        }

        let has_renewal = self.period(FactType::RenewalLength).is_some();
        if renews == Some(false) {
            draft.used.push(FactType::AutoRenews);
            draft.date = Some(first_end);
            draft
                .notes
                .push("It doesn't renew by itself, so it ends without notice.".into());
            return Ok(draft);
        }
        let Some(notice) = notice else {
            if renews != Some(true) {
                draft.date = Some(first_end);
                return Ok(draft);
            }
            let mut k = 0;
            while has_renewal && (term.end)(k)? < self.today {
                k += 1;
            }
            draft.notes.push(format!(
                "It renews by itself. The current term ends on {}.",
                show((term.end)(k)?)
            ));
            draft.used.push(FactType::AutoRenews);
            return Ok(draft.ask(
                About::Fact(FactType::NoticePeriod),
                "No notice period was found. How much notice do you have to give?",
                &[],
            ));
        };
        draft.used.insert(0, FactType::NoticePeriod);
        let Some(anchor) = anchor else {
            return Ok(draft.ask(
                About::Fact(FactType::NoticeAnchor),
                "What does the notice count back to?",
                &[
                    "the end of the term",
                    "the end of a month",
                    "the end of a quarter",
                    "the end of a year",
                    "any time",
                ],
            ));
        };
        draft.used.push(FactType::NoticeAnchor);
        if notice.unit == Unit::BusinessDays {
            draft.check("Business days skip weekends only. Public holidays aren't known.");
        }
        if anchor != Anchor::EndOfTerm {
            return self.rolling(draft, Some(notice), Some(anchor), Some(first_end));
        }

        draft.action = Action::CancelBy;
        let can_roll = renews == Some(true) && has_renewal;
        let next = next_notice_from(&term.end, can_roll, notice, self.today)?;
        match next {
            Some(n) => {
                draft.date = Some(n.deadline);
                draft.term_end = Some(n.term_end);
                if let Some(m) = n.missed {
                    draft
                        .used
                        .extend([FactType::AutoRenews, FactType::RenewalLength]);
                    draft.notes.push(format!(
                        "The deadline on {} has passed. This is the next one, for the term ending {}.",
                        show(m),
                        show(n.term_end)
                    ));
                }
                Ok(draft)
            }
            None => {
                draft.action = Action::Ends;
                draft.notes.push(format!(
                    "The notice deadline was {}, and it has passed.",
                    show(notice_deadline(first_end, notice)?)
                ));
                draft.date = Some(first_end);
                Ok(match renews {
                    Some(_) => draft.ask(
                        About::Fact(FactType::RenewalLength),
                        "It renews by itself. How long is each renewal?",
                        &[],
                    ),
                    None => draft.ask(
                        About::Fact(FactType::AutoRenews),
                        "Does it renew by itself, and for how long?",
                        &["It doesn't renew"],
                    ),
                })
            }
        }
    }

    /// Contracts that end some time after notice is given.
    fn rolling(
        &self,
        mut draft: Draft,
        notice: Option<Period>,
        anchor: Option<Anchor>,
        term: Option<Date>,
    ) -> Result<Draft> {
        let (Some(notice), anchor) = (notice, anchor) else {
            let start = self
                .fact(FactType::StartDate)
                .or(self.fact(FactType::PurchaseDate));
            let length = self.fact(FactType::Duration);
            draft
                .used
                .extend(start.into_iter().chain(length).map(|(_, f)| f.fact_type));
            draft.action = Action::Unknown;
            return Ok(match (start, length) {
                (None, Some(_)) => {
                    draft.ask(About::Fact(FactType::StartDate), "When did it start?", &[])
                }
                (Some(_), None) => draft.ask(
                    About::Fact(FactType::Duration),
                    "How long does it last?",
                    &[],
                ),
                _ => draft.ask(About::Fact(FactType::EndDate), "When does it end?", &[]),
            });
        };
        if term.is_none() {
            draft.used.push(FactType::NoticePeriod);
            draft.used.push(FactType::NoticeAnchor);
            if notice.unit == Unit::BusinessDays {
                draft.check("Business days skip weekends only. Public holidays aren't known.");
            }
        }
        draft.action = Action::Unknown;
        match anchor {
            None => {
                draft.used.retain(|t| *t != FactType::NoticeAnchor);
                Ok(draft.ask(About::Fact(FactType::NoticeAnchor), "Can you leave at any time, or only at the end of a month, quarter, year or term?", &[]))
            }
            Some(Anchor::EndOfTerm) => Ok(draft.ask(
                About::Fact(FactType::EndDate),
                "When does the current term end?",
                &[],
            )),
            Some(anchor) => {
                let mut end = end_if_given(self.today, notice, anchor)?;
                if let Some(t) = term {
                    if t > end {
                        end = period_end(t, anchor)?;
                    }
                    draft.check(format!(
                        "There is also a term ending {}. Check how the two fit together.",
                        show(t)
                    ));
                }
                draft.action = Action::EndsIfNoticeToday;
                draft.date = Some(end);
                if anchor != Anchor::AnyTime {
                    draft.notice_by = Some(last_notice_for(end, notice, anchor)?);
                }
                Ok(draft)
            }
        }
    }

    fn finish(&self, mut d: Draft) -> Outcome {
        let doc = &self.docs[self.g.root];
        let hide = |s: &str| {
            if self.private {
                redact::id_numbers(s)
            } else {
                s.to_string()
            }
        };

        // Rule 5: every fact used has to pass.
        // Two possible ends can both need the length.
        let mut seen = Vec::new();
        d.used.retain(|t| {
            let new = !seen.contains(t);
            seen.push(*t);
            new
        });
        let used: Vec<&Used> = d.used.iter().filter_map(|t| self.fact(*t)).collect();
        for (i, f) in &used {
            match &f.verdict {
                Verdict::Confirmed => {
                    if let Some(why) = self.competing(*i, f) {
                        d.check(why);
                    }
                }
                // Handled below, also for answers that aren't shown as the basis.
                Verdict::Answered => {}
                Verdict::Unconfirmed(why) => d.check(why.clone()),
                Verdict::Ambiguous(options) => {
                    d.date = None;
                    d.status = Status::Answer;
                    d.question.get_or_insert(Question {
                        text: format!("Which date is the {}?", f.fact_type.label()),
                        options: options.iter().map(|o| show(*o)).collect(),
                        about: About::Fact(f.fact_type),
                    });
                }
            }
        }
        // A notice period of "sixty" can't be used, but there is one.
        if d.action != Action::TrialEnds {
            for (_, f) in self.g.facts.iter().filter(|(_, f)| f.value.is_none()) {
                if let Verdict::Unconfirmed(why) = &f.verdict {
                    d.check(why.clone());
                }
            }
        }
        // The document doesn't confirm an answer, so it can't lead to READY.
        let mut answered = false;
        for (_, f) in &self.g.facts {
            let matters = d.action != Action::TrialEnds || d.used.contains(&f.fact_type);
            if let (Verdict::Answered, Some(v), true) = (&f.verdict, f.value, matters) {
                answered = true;
                let label = f.fact_type.label();
                // Some labels are questions, such as "what the notice counts back to".
                let the = if label.starts_with('w') { "" } else { "the " };
                d.check(format!(
                    "{USES_ANSWER} {the}{label}: {v}. Compare it with the original."
                ));
            }
        }
        d.notes.extend(self.g.notes.iter().cloned());
        for i in &self.g.docs {
            for why in self.checked[*i].page_notes(&self.docs[*i].file) {
                d.check(why);
            }
        }
        if self.mixed {
            d.check("This document has more than one term, and their facts overlap. Check that they weren't mixed up.");
        }
        if d.action != Action::TrialEnds
            && self.fact(FactType::NoticePeriod).is_none()
            && self.unreported_notice()
        {
            d.check("The document mentions a notice period that wasn't reported.");
        }
        if matches!(d.action, Action::Ends | Action::Expires) && self.unreported_renewal() {
            d.check("The text suggests that it may renew by itself, but that wasn't reported.");
        }
        for q in &self.g.questions {
            d.status = Status::Answer;
            d.question = Some(q.clone());
        }
        for u in &self.g.unclear {
            if answered {
                // The question may be about something else, so it stays visible.
                d.check(format!(
                    "Check that your answer settles this: {}",
                    u.question
                ));
                continue;
            }
            d.status = Status::Answer;
            d.question = Some(Question {
                text: u.question.clone(),
                options: u.options.clone(),
                about: About::AnyFact,
            });
        }
        if let (Some(end), Some(by), true) = (d.date, d.notice_by, d.status != Status::Answer) {
            let (end, day) = (show(end), show(by));
            if by < self.today {
                d.check(format!(
                    "Counted back from {end}, the last day to give notice was {day}. Check that notice given today is still in time."
                ));
            } else {
                d.notes
                    .push(format!("To end on {end}, give notice by {day}."));
            }
        }
        if let Some((_, f)) = self.fact(FactType::ReceivedByRule)
            && matches!(d.action, Action::CancelBy | Action::EndsIfNoticeToday)
        {
            d.notes.push(if f.confirmed() {
                "Your notice must be received by then, so allow time for delivery.".into()
            } else {
                "Your notice may have to be received by then, so allow time for delivery.".into()
            });
        }
        if d.date.is_some_and(|x| x < self.today) && d.action != Action::Unknown {
            d.notes.push("This date has passed.".into());
        }
        let mut notes: Vec<String> = Vec::new();
        for n in d.notes {
            let n = hide(&n);
            if !notes.contains(&n) {
                notes.push(n);
            }
        }
        let rest = self
            .g
            .facts
            .iter()
            .filter(|(_, f)| !d.used.contains(&f.fact_type));
        let evidence = used.iter().copied().chain(rest).map(|(i, f)| Evidence {
            label: f.fact_type.label(),
            value: f.value.map_or(String::new(), |v| v.to_string()),
            quote: hide(&f.quote),
            file: if f.verdict == Verdict::Answered && f.span.is_none() {
                "answered by you".into()
            } else {
                self.docs[*i].file.clone()
            },
            page: f.page,
            confirmed: f.confirmed(),
        });
        let evidence = evidence.collect();
        let title = plain(&hide(&doc.title));
        let passport = doc.kind == Kind::Id && is_passport(&title);
        let party = doc.other_party.as_deref().map(str::trim);
        let mut o = Outcome {
            id: hide(&self.g.id),
            file: doc.file.clone(),
            private: self.private,
            title,
            part: None,
            other_party: party
                .filter(|p| !self.checked[self.g.root].text.find(p).is_empty())
                .map(|p| plain(&hide(p))),
            status: d.status,
            action: d.action,
            date: d.date,
            term_end: d.term_end,
            notice_by: d
                .notice_by
                .filter(|by| *by >= self.today && d.status != Status::Answer && d.date.is_some()),
            notes,
            question: d.question.map(|q| Question {
                text: hide(&q.text),
                options: q.options.iter().map(|o| hide(o)).collect(),
                about: q.about,
            }),
            evidence,
            reminders: vec![],
        };
        if let Some(day) = o.last_day() {
            o.reminders = reminders(day, self.today, passport);
        }
        o
    }

    /// Values that other obligations in the same documents account for.
    fn claimed(&self, t: FactType, v: Value) -> bool {
        let same =
            |a: FactType| a == t || (date_class(a).is_some() && date_class(a) == date_class(t));
        self.groups.iter().any(|g| {
            g.root == self.g.root
                && g.id != self.g.id
                && g.facts
                    .iter()
                    .any(|(_, f)| same(f.fact_type) && f.confirmed() && f.value == Some(v))
        })
    }

    /// Whether these words of a document are about another obligation only, because its
    /// fact quotes them. The same words in another place can be about this one.
    fn quoted(&self, t: FactType, v: Value, doc: usize, at: &Range<usize>) -> bool {
        let quotes = |(i, f): &Used| {
            let span = f.span.as_ref().filter(|_| *i == doc);
            f.fact_type == t
                && f.confirmed()
                && f.value == Some(v)
                && span.is_some_and(|s| s.start < at.end && at.start < s.end)
        };
        self.groups
            .iter()
            .filter(|g| g.root == self.g.root && g.id != self.g.id)
            .any(|g| g.facts.iter().any(quotes))
            && !self.checked[doc].is_about_several(at)
    }

    /// Rule 4: nothing else in the documents fits the same fact type. A letter
    /// replaces the original, so the original isn't searched for its facts.
    fn competing(&self, source: usize, f: &VerifiedFact) -> Option<String> {
        let label = f.fact_type.label();
        let docs = self
            .g
            .docs
            .iter()
            .filter(|i| source == self.g.root || **i == source);
        for &i in docs {
            let a = self.checked[i].analysis();
            let other = match f.value? {
                Value::Date(v) => a
                    .dates
                    .iter()
                    .filter(|x| x.class == date_class(f.fact_type) && !x.options.contains(&v))
                    .map(|x| Value::Date(x.options[0]))
                    .find(|x| !self.claimed(f.fact_type, *x)),
                Value::Period(v) => a
                    .periods
                    .iter()
                    .filter(|x| x.class == period_class(f.fact_type) && x.period != v)
                    .map(|x| Value::Period(x.period))
                    .find(|x| !self.claimed(f.fact_type, *x)),
                _ => None,
            };
            if let Some(o) = other {
                return Some(format!(
                    "\"{o}\" could also be the {label}. Check which one applies."
                ));
            }
        }
        None
    }

    /// Someone who reads "ends on" would think that they don't have to act.
    fn unreported_renewal(&self) -> bool {
        let renews = Value::Bool(true);
        let reported = self.fact(FactType::AutoRenews);
        if reported.is_some_and(|(_, f)| f.value == Some(renews)) {
            return false;
        }
        // A letter that ends the renewal replaces what the contract says.
        let source = reported.map_or(self.g.root, |(i, _)| *i);
        let mut docs = self.g.docs.iter();
        docs.any(|i| {
            (source == self.g.root || *i == source)
                && self.checked[*i]
                    .analysis()
                    .renewals
                    .iter()
                    .any(|at| !self.quoted(FactType::AutoRenews, renews, *i, at))
        })
    }

    fn unreported_notice(&self) -> bool {
        self.g.docs.iter().any(|i| {
            self.checked[*i].analysis().periods.iter().any(|p| {
                p.class == Some(crate::lang::PeriodClass::Notice)
                    && !self.quoted(FactType::NoticePeriod, Value::Period(p.period), *i, &p.span)
            })
        })
    }
}
