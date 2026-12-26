//! Draft letters, filled only from checked facts. Only READY contracts get one.

use super::slug;
use crate::check::{Action, Outcome, Status};
use crate::dates::show;
use jiff::civil::Date;

pub fn letters(outcomes: &[Outcome], today: Date) -> Vec<(String, String)> {
    outcomes.iter().filter_map(|o| letter(o, today)).collect()
}

/// The file name and the text.
pub fn letter(o: &Outcome, today: Date) -> Option<(String, String)> {
    let date = o.date.filter(|_| o.status == Status::Ready)?;
    let (end, name) = match o.action {
        Action::CancelBy if date >= today => {
            let end = show(o.term_end?);
            (format!("at the end of the current term, on {end}"), date)
        }
        Action::EndsIfNoticeToday => {
            let end = "on the earliest date the contract allows".to_string();
            (end, today)
        }
        _ => return None,
    };
    let party = o.other_party.as_deref().unwrap_or("[Name of the company]");
    let reminder = if o.action == Action::CancelBy {
        format!(
            "DRAFT. Check it, fill in the [brackets] and send it by {}.\n",
            show(date)
        )
    } else {
        "DRAFT. Check it and fill in the [brackets].\n".to_string()
    };
    let text = format!(
        "{reminder}Delete these lines before sending.\n\n\
                 [Your name]\n[Your address]\n\n\
                 {party}\n[Their address]\n\n\
                 [Date]\n\n\
                 Subject: Notice to end my contract: {title}, reference [your customer or contract number]\n\n\
                 Hello,\n\n\
                 I am giving notice to end this contract {end}. I don't want it to renew.\n\n\
                 Please confirm in writing that you have received this notice, and the date the contract ends.\n\n\
                 Kind regards,\n[Your name]\n",
        title = o.full_title()
    );
    let name = format!("{}-{name}.txt", slug(&format!("{} {}", o.title, o.id)));
    Some((name, text))
}
