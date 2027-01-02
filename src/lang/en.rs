//! English. When the words don't clearly settle a meaning, the answer is None,
//! which makes the result CHECK.

use super::*;
use crate::dates::Unit;
use regex::Regex;
use std::sync::LazyLock;

pub static ENGLISH: Language = Language {
    code: "en",
    name: "English",
    tested: true,
    common: &[
        "the", "and", "of", "to", "is", "you", "for", "with", "by", "this", "your", "not", "be",
        "on", "or", "from", "it", "will",
    ],
    goes_on: |before| GOES_ON.is_match(before),
    changes_another: |text| CHANGE.is_match(text),
    analyze,
    renewals,
    about_several,
    auto_renews,
    anchor,
    anchor_is_for_notice,
    after_the_term: |_, _| false,
    length_from,
    mentions_receipt,
    mentions_method,
};

macro_rules! re {
    ($name:ident, $($part:expr),+) => {
        static $name: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(&[r"(?i)", $($part),+].concat()).expect("valid pattern"));
    };
}

const MONTH: &str = r"(jan(?:uary)?|feb(?:ruary)?|mar(?:ch)?|apr(?:il)?|may|june?|july?|aug(?:ust)?|sept?(?:ember)?|oct(?:ober)?|nov(?:ember)?|dec(?:ember)?)";
const NUMBER: &str = r"(\d{1,3}|(?:twenty|thirty|forty|fifty|sixty|seventy|eighty|ninety)(?:[ -](?:one|two|three|four|five|six|seven|eight|nine))?|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen)";

re!(GOES_ON, r"\b(?:e\.\s?g|i\.\s?e|approx|incl|mr|mrs|ms|dr)$");
re!(
    DAY_FIRST,
    r"\b(\d{1,2})(?:st|nd|rd|th)?[\s-]+(?:day of |of )?",
    MONTH,
    r"\.?,?[\s-]+(\d{4})\b"
);
re!(
    MONTH_FIRST,
    r"\b",
    MONTH,
    r"\.?\s+(\d{1,2})(?:st|nd|rd|th)?,?\s+(\d{4})\b"
);
re!(ISO, r"\b(\d{4})-(\d{2})-(\d{2})\b");
re!(
    PERIOD,
    r"\b(?:",
    NUMBER,
    r"\s*(?:\(\s*",
    NUMBER,
    r"\s*\)\s*)?|(an?)\s)[\s-]*(calendar |full |whole |consecutive |working |business )?[\s-]*(day|week|fortnight|month|year)s?\b"
);

re!(
    DATE_CUE,
    r"\b(?:(?P<start>begin(?:s|ning)?|commenc\w*|start(?:s|ing|ed)?|effective|valid from|in force from)|(?P<end>end(?:s|ing)?|expir\w*|until|valid (?:to|thru)|through)|(?P<purchase>purchas\w*|bought|sold|date of sale)|(?P<other>sign(?:s|ed|ing|ature)?|dated|issu\w*|born|birth|invoice\w*|paid|pay\w*|due|deliver\w*|renew\w*|review\w*|cancel\w*|terminat\w*|withdraw\w*|notice|refund\w*|claim\w*|offer\w*|price\w*|rent|increas\w*|amend\w*|last|previous\w*|former\w*|replac\w*|print\w*|receiv\w*|discount\w*|promotion\w*|introductory|cooling|probation\w*))\b"
);
re!(NEGATION, r"\b(?:not|never|no|without|cannot)\b|n't\b");
re!(EXAMPLE, r"\b(?:for example|for instance|e\.g\.|such as)");
// Not the date itself, or not of this contract.
re!(
    NOT_EXACTLY,
    r"\b(?:at the (?:earliest|latest)|(?:no|not) (?:earlier|sooner|later) than|not (?:before|until)|at least|expected|probably|likely|presumably|provisional\w*|estimated|originally|(?:would|could|might|may|should)(?: \w+)? (?:begin|commence|start|end|expire|run|last)|(?:financial|fiscal|tax|accounting|school|academic) year)\b|\b(?:about|around|approximately|approx\.|roughly|circa|on or (?:before|after))\s*$"
);
re!(
    CONDITION,
    r"\b(?:if|unless|provided|should you|as long as|in case|in the event)\b"
);
re!(
    IF_AFTER,
    r"^\W*(?:only )?(?:if|unless|provided|subject to)\b"
);
re!(AND, r"\b(?:and|but)\b");
re!(WEAK_END, r"(?i)^(?:until|through)$");
re!(CLOSED, r"\b(?:closed|open|shut)\b");
re!(TRIAL, r"\btrial\b");
re!(WEAK_FROM, r"\bfrom(?: the)?\s*$");
re!(
    UNIT_FROM,
    r"\b(?:days?|weeks?|months?|years?) from(?: the)?\s*$"
);
re!(
    TERM_WORDS,
    r"\b(?:term|warranty|guarantee|lasts?|runs?|valid|membership|cover\w*|contract|policy|agreement|subscription|insur\w*|tenancy|lease|licen[cs]e|passport|visa)\b"
);
re!(WEAK_TO, r"^\W*(?:up )?(?:to|-)(?: and including)?\s*$");

const EVENT: &str = r"(?:(?:the |your |its |our |first |actual )*(?:date|day|time|moment) (?:of|on which|when|that|it|you|we)\s+)?(?:the |your |its |you |we |it |is |was |are |have |has |first )*(?:deliver\w*|install\w*|activat\w*|hand-?over|receipt|receiv\w*|sign(?:ing|ature|ed)?|issued?|registration|registered|dispatch\w*|shipp\w*|shipment|collect\w*|use|completion|acceptance|invoiced?|arriv\w*|connect\w*)\b";
re!(
    SINCE,
    r"^\W*(?:\w+\W+){0,8}?(?:from|after|since|following|starting|beginning|commencing|counted)\b(?: and including| on| from| with)?\s*(?:(?:the|your)\s+)?"
);
// "12 months after which it renews" and "from that date" name nothing new.
re!(SINCE_EARLIER, r"^(?:which|that|then|it)\b");
re!(
    SINCE_PURCHASE,
    r"^(?:(?:original )?(?:(?:date|day|time) )?(?:of )?(?:the |your )?(?:original )?(?:purchase|sale)(?: date)?|(?:date |day )?(?:on which |when |that )?you (?:bought|purchased)(?: it)?)\b"
);
re!(
    SINCE_START,
    r"^(?:(?:date|day|time) of )?(?:the )?(?:start|beginning|commencement|inception|effective)\b(?: date| day)?(?: of (?:the |your |this )?(?:contract|agreement|term|policy|membership|cover|tenancy|lease|subscription|insurance|service|minimum term|initial term|guarantee|warranty)\b)?"
);
re!(SINCE_MORE, r"^\W*(?:or|of|whichever)\b");
re!(
    EVENT_BEFORE,
    r"\b(?:from|after|on|upon|since|following|with|once|when)\s+",
    EVENT
);
re!(
    STARTS_WITH_EVENT,
    r"\b(?:warranty|guarantee|cover|coverage|insurance|contract|agreement|term|period|it|membership|policy|subscription)\s+(?:only |will |shall )*(?:starts?|begins?|commences?|runs?|counts?|is counted|applies)\s+(?:only )?(?:from|after|on|upon|with|once|when)\s+",
    EVENT
);

re!(
    BAD_BEFORE,
    r"(?:",
    NUMBER,
    r"\s*(?:or|to|and|-)\s*|hundred(?: and)?\s*|half\s*|\d[./]|\d,\s*)$"
);
re!(A_BEFORE, r"\b(?:of|for|lasts)\s*$");
// "A month's notice", but not "after five years the notice period is".
re!(
    DIRECT_NOTICE,
    r"^'?s?'?\s*(?:(?:prior|advance|written|clear|full|formal|previous|calendar) (?:and )?)*(?:notice\b|before\b|prior to\b)"
);
re!(
    AFTER_IT,
    r"\b(?:after|within|during|for the first|in the first)(?: the first)?\s*$"
);
re!(
    ABOUT_BEFORE,
    r"\b(?:up to|at most|about|around|approximately|approx\.|roughly|circa|(?:no|not) more than|more than|less than|over|under|nearly|almost)\s+(?:a |an |the |another |further )*$"
);
re!(
    AT_LEAST_BEFORE,
    r"\b(?:at least|(?:no|not) less than)\s+(?:a |an |the |another |further )*$"
);
re!(
    ABOUT_AFTER,
    r"^\s*(?:or (?:more|longer|less|so)|at (?:least|(?:the )?most))\b"
);
re!(
    SPECIAL_CASE,
    r"\bprobation\w*|\btrial\b|\bif you (?:move|relocate)\b|\bfor the first\b|\bafter (?:\w+[ -]){1,3}(?:months?|years?)(?: of \w+)?,? (?:the|your|this|its|it|notice|you)\b"
);
re!(
    THEIR_NOTICE,
    r"\b(?:our|(?:the )?(?:club|company|provider|landlord|insurer|supplier|seller|lender|employer|operator)(?:'s|s'?)?'?) (?:\w+ )?notice\b|\bnotice (?:period )?(?:for|by|from) (?:us|(?:the )?(?:club|company|provider|landlord|insurer|supplier|seller|lender|employer|operator))\b"
);
// "Notice must be given" doesn't say by whom.
re!(GIVEN, r"\bgiven\b");
re!(
    YOURS_TOO,
    r"\b(?:either|both|each|you|your|member|tenant|customer|policyholder|subscriber|employee|buyer)s?\b"
);
re!(NOTICE_AFTER, r"^'?s?'?\W*(?:\w+\W+){0,3}notice\b");
re!(BEFORE_AFTER, r"^'?s?'?\W*(?:before|prior to|in advance)\b");
re!(CANCEL_WORDS, r"\b(?:notice|cancel\w*|terminat\w*|notify)\b");
re!(
    RENEWAL_AFTER,
    r"^'?s?'?\W*(?:\w+\W+){0,2}(?:renewal|extension)"
);
re!(
    DURATION_AFTER,
    r"^'?s?'?\W*(?:\w+\W+){0,2}(?:warranty|guarantee|term|contract|membership|cover|subscription|policy|agreement|plan)\b"
);
re!(
    PERIOD_CUE,
    r"\b(?:(?P<notice>notice(?: period)?)|(?P<renewal>renew\w*|further|successive|additional|extend\w*|extension)|(?P<duration>term|duration|lasts?|minimum period|valid|warranty|guarantee\w*|cover\w*|contract|membership|runs?|continues?|for a period)|(?P<other>within|after|every|each|trial|pay\w*|paid|claim\w*|refund\w*|price|deposit|cooling|withdraw\w*|respon\w*|interest|age|aged|old|charge\w*|fee\w*|cost\w*|late|arrears|days? of))\b"
);
re!(
    OTHER_PARTY,
    r"\b(?:we|(?:the )?(?:club|company|provider|landlord|insurer|supplier|seller|lender|employer|operator))\s+(?:may|can|will|shall|must|reserves?)\b"
);
re!(
    YOUR_SIDE,
    r"\b(?:either|both|(?:you|member|tenant|customer|policyholder|subscriber|employee|buyer)s?\s+(?:may|can|must|shall|should|have to|need to))\b"
);
re!(
    NOTICE_TO_YOU,
    r"\b(?:entitled to|receive|(?:you|(?:member|tenant|customer|policyholder|subscriber|employee|buyer)s?) (?:\w+ ){1,2}given|gives? (?:you|the \w+))\b|\bnotice of (?:\w+ ){0,3}(?:changes?|increases?|prices?|fees?|works?|visits?)\b"
);

re!(
    RENEWS,
    r"\b(?:renew(?:s|ed|al)?|roll(?:s|ed)? over|extend(?:s|ed)?|prolong(?:s|ed)?)\b"
);
re!(
    RENEWS_ITSELF,
    r"\bautomatic(?:ally)?\b|\bunless\b|\brenews\b|\brolls over\b"
);
re!(
    RENEWS_MAYBE,
    r"\b(?:may|can|could|option\w*|request|agree(?:s|d)?|by (?:mutual )?agreement)\b"
);

// "It will not renew if you give notice" means that it does renew.
re!(
    RENEWS_UNLESS,
    r"\b(?:if|unless|provided|should you|(?:when|once|after|until) you|want|wish\w*)\b"
);
re!(
    RENEWAL_UNWANTED,
    r"(?:\bnot|n't) (?:\w+ )?(?:want|wish|intend|like)\b|\b(?:stop|prevent|avoid|decline|turn off|switch off|opt out of)\b"
);
// For finding a renewal that nobody reported.
re!(
    RENEWAL_WORD,
    r"\b(?:renew\w*|roll(?:s|ed|ing)? over|extend(?:s|ed)?|extensions?|prolong\w*)\b"
);
re!(
    RENEWAL_BY_ITSELF,
    r"\bautomatic(?:ally)?\b|\bunless\b|\buntil (?:\w+ ){0,4}(?:cancel\w*|terminat\w*|notice)\b"
);
re!(
    RENEWAL_SAID,
    r"\bauto-?renew\w*|\brenews\b|\brolls over\b|\brolling (?:\w+ )?(?:contract|agreement|basis|term|membership|subscription|tenancy)\b|\bcontinu\w* (?:\w+ ){0,4}?(?:automatically|month[- ]to[- ]month|monthly basis|after (?:the|that|this) (?:\w+ )?(?:term|period|end)|until (?:\w+ ){0,4}(?:cancel\w*|terminat\w*|notice))\b"
);

re!(ANCHOR_ANY, r"\bat any time\b|\bany time\b");
re!(
    ANCHOR_QUARTER,
    r"\bend of (?:the |a |any |each )?(?:calendar )?quarter\b"
);
re!(
    ANCHOR_MONTH,
    r"\bend of (?:the |a |any |each )?(?:calendar )?month\b"
);
re!(
    ANCHOR_YEAR,
    r"\bend of (?:the |a |any |each )?calendar year\b"
);
re!(
    ANCHOR_TERM,
    r"\b(?:end|expir\w*|conclusion)(?: date)? of (?:\w+ ){0,4}(?:term|period|contract|agreement|membership|subscription|policy|tenancy|lease|(?:insurance|contract|policy|membership) year)\b|\bbefore (?:the |its |your |any |each )?(?:renewal|expiry|end date)\b|\bbefore (?:it|the \w+|your \w+) (?:renews|ends|expires)\b"
);
re!(
    ENDING_IT,
    r"\b(?:notice|notify|cancel\w*|terminat\w*|(?:end|leave|stop) (?:it|(?:the|this|your) (?:rental|contract|agreement|membership|subscription|policy|tenancy|lease|service)))\b"
);
// "Leave at the end of the month", if the sentence is about notice.
re!(
    LEAVING,
    r"\b(?:leave|move out|vacate|(?:it|contract|agreement|membership|subscription|policy|tenancy|lease|rental|service) (?:(?:will|then|only|always) )*(?:ends?|stops?|expires?))\b"
);
// "Tell us 30 days before", but not "call us at any time".
re!(
    TELLING,
    r"\b(?:tell|inform|write|contact|advise|let (?:us|the \w+) know)\b"
);
// What else has a day in a contract. "The rent contract" is the contract.
re!(
    MONEY,
    r"\b(?:rents?|pays?|paying|paid|payable|payments?|due|fees?|deposits?|price\w*|instal\w*|invoice\w*|charge[sd]?)\b"
);
re!(
    NEXT_PART,
    r"[,;:]\s|\s[-\x{2013}\x{2014}]\s|\b(?:and|but|while|whereas|so|if|unless|because|since|when|where|which)\b"
);
// Nothing of its own before the place, as in "in writing, to the end of a month".
re!(
    GOES_WITH_OTHER,
    r"^\W*(?:(?:and|but|only|always|just|in writing|by (?:e-?mail|post|letter)|with effect|effective|ending|expiring|counted|again|namely|that is|at least)\s+)*(?:(?:to|at|by|before|from|until|for|on|as of|with|of|by giving)\s+)?(?:(?:the|a|an|at least)\s+)*$"
);
re!(
    COUNTED_FROM,
    r"^,? (?:from|after|starting (?:on|from)|beginning (?:on|from)) (?:the |your )?(?:(?P<purchase>date of purchase|purchase date|day of purchase|purchase)|(?P<start>start date|start of the (?:contract|term|policy|agreement|membership)))[.,;]?$"
);
re!(
    NOT_FIXED,
    r"\b(?:if|unless|when|where|once|provided|only|may|might|can|could|except|excluding|up to|at least|at most|maximum|minimum|than|about|approximately|around|nearly|almost|not|never|no|without)\b|n't\b"
);
re!(
    CHANGE,
    r"\b(?:amend(?:s|ed|ing|ment|ments)?|addendum|chang(?:e|es|ed|ing) (?:to|in|of) (?:your|the|our|this)|(?:following|agreed|these) changes?|replaces|variation (?:to|of)|supersedes?|varied)\b"
);
re!(
    RECEIPT,
    r"\b(?:receiv\w*|reach(?:es|ed)?|arriv\w*|receipt)\b"
);
re!(
    METHOD,
    r"\b(?:writ\w*|e-?mail|post|letter|mail|online|phone|telephone|app|portal|form)\b"
);

fn number(s: &str) -> Option<i32> {
    if let Ok(n) = s.parse() {
        return Some(n);
    }
    const UNITS: [&str; 20] = [
        "zero",
        "one",
        "two",
        "three",
        "four",
        "five",
        "six",
        "seven",
        "eight",
        "nine",
        "ten",
        "eleven",
        "twelve",
        "thirteen",
        "fourteen",
        "fifteen",
        "sixteen",
        "seventeen",
        "eighteen",
        "nineteen",
    ];
    const TENS: [&str; 8] = [
        "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
    ];
    s.to_lowercase().split([' ', '-']).try_fold(0, |sum, w| {
        let small = UNITS.iter().position(|u| *u == w);
        let n = small.or_else(|| TENS.iter().position(|t| *t == w).map(|i| (i + 2) * 10))?;
        Some(sum + i32::try_from(n).ok()?)
    })
}

fn month(s: &str) -> i8 {
    const NAMES: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    let s = s.to_lowercase();
    NAMES
        .iter()
        .position(|m| s.starts_with(m))
        .and_then(|i| i8::try_from(i + 1).ok())
        .unwrap_or(0)
}

fn find_dates(text: &str) -> Vec<(Range<usize>, Vec<Date>)> {
    let int = |s: &str| s.parse::<i16>().unwrap_or(0);
    let small = |s: &str| s.parse::<i8>().unwrap_or(0);
    let make = |y: i16, m: i8, d: i8| Date::new(y, m, d).ok();
    let mut found: Vec<(Range<usize>, Vec<Date>)> = Vec::new();
    for c in DAY_FIRST.captures_iter(text) {
        found.push((
            c.get_match().range(),
            make(int(&c[3]), month(&c[2]), small(&c[1]))
                .into_iter()
                .collect(),
        ));
    }
    for c in MONTH_FIRST.captures_iter(text) {
        found.push((
            c.get_match().range(),
            make(int(&c[3]), month(&c[1]), small(&c[2]))
                .into_iter()
                .collect(),
        ));
    }
    for c in ISO.captures_iter(text) {
        found.push((
            c.get_match().range(),
            make(int(&c[1]), small(&c[2]), small(&c[3]))
                .into_iter()
                .collect(),
        ));
    }
    found.extend(numeric_dates(text, false));
    first_ones(found)
}

fn sentence(text: &str, span: &Range<usize>) -> Range<usize> {
    super::sentence(text, span, |before| GOES_ON.is_match(before))
}

fn negated(text: &str, from: usize, cue: usize) -> bool {
    let before = &text[from..cue];
    let tail = before
        .rsplit(' ')
        .filter(|w| !w.is_empty())
        .take(4)
        .collect::<Vec<_>>();
    tail.iter().any(|w| NEGATION.is_match(w))
}

/// The part of the sentence that says what the words at a place are about: "the rent is
/// due at the end of the month" in "you must give notice, and the rent is due at the …".
/// None if that could be the part before it or the one after it.
fn own_part(text: &str, at: &Range<usize>) -> Option<Range<usize>> {
    let s = sentence(text, at);
    let mut start = s.start;
    let mut earlier = Vec::new();
    for m in NEXT_PART.find_iter(&text[s.start..at.start]) {
        earlier.push(start);
        start = s.start + m.end();
    }
    let mut ends = NEXT_PART
        .find_iter(&text[at.end..s.end])
        .map(|m| at.end + m.start());
    let end = ends.next().unwrap_or(s.end);
    let alone = |from: usize| GOES_WITH_OTHER.is_match(&text[from..at.start]);
    if !alone(start) || ENDING_IT.is_match(&text[at.end..end]) {
        return Some(start..end);
    }
    while alone(start)
        && let Some(before) = earlier.pop()
    {
        start = before;
    }
    let next = end..ends.next().unwrap_or(s.end);
    if alone(start) {
        // "At any time, you can cancel".
        return Some(start..next.end);
    }
    // "…, at the end of the month, the rent is due". After "and" comes something new.
    let after = text[next].strip_prefix(',').unwrap_or_default();
    let after = after.trim_matches(|c: char| !c.is_alphanumeric());
    let more = !after.is_empty()
        && !GOES_WITH_OTHER.is_match(&format!("{after} "))
        && ![&*ENDING_IT, &*LEAVING, &*TELLING]
            .iter()
            .any(|re| re.is_match(after));
    (!more).then_some(start..end)
}

const NEAR: usize = 60;

type Cues = Vec<(Range<usize>, DateClass)>;

fn date_cues(text: &str, range: Range<usize>) -> Cues {
    DATE_CUE
        .captures_iter(&text[range.clone()])
        .map(|c| {
            let m = c.get_match();
            let class = if c.name("start").is_some() {
                DateClass::Start
            } else if c.name("end").is_some() {
                DateClass::End
            } else if c.name("purchase").is_some() {
                DateClass::Purchase
            } else {
                DateClass::Other
            };
            (range.start + m.start()..range.start + m.end(), class)
        })
        .collect()
}

fn classify_date(
    text: &str,
    span: &Range<usize>,
    prev: Option<&Range<usize>>,
    next: Option<&Range<usize>>,
) -> Option<(DateClass, Range<usize>, bool)> {
    let s = sentence(text, span);
    let whole = &text[s.clone()];
    if EXAMPLE.is_match(whole) {
        return None;
    }
    let from = prev.map_or(s.start, |p| p.end.max(s.start));
    let to = next.map_or(s.end, |n| n.start.min(s.end));
    let before = date_cues(text, from..span.start);
    let (class, cue) = if let Some((cue, class)) = before.last() {
        if span.start - cue.end > NEAR {
            return None;
        }
        // Two meanings side by side, as in table headings, settle nothing.
        if let Some((other, _)) = before.iter().rev().find(|(_, c)| c != class)
            && words(&text[other.end..cue.start]) <= 3
        {
            return None;
        }
        (*class, cue.clone())
    } else if WEAK_FROM.is_match(&text[from..span.start]) {
        if UNIT_FROM.is_match(&text[from..span.start]) && !TERM_WORDS.is_match(whole) {
            return None;
        }
        (DateClass::Start, span.clone())
    } else if prev.is_some_and(|p| p.start >= s.start) && WEAK_TO.is_match(&text[from..span.start])
    {
        (DateClass::End, span.clone())
    } else {
        let (cue, class) = date_cues(text, span.end..to).into_iter().next()?;
        if cue.start - span.end > NEAR {
            return None;
        }
        (class, cue)
    };
    if negated(text, s.start, cue.start) {
        return None;
    }
    // A trial's dates aren't the contract's dates.
    let class = match class {
        DateClass::End if TRIAL.is_match(whole) => DateClass::TrialEnd,
        DateClass::Start if TRIAL.is_match(whole) => DateClass::Other,
        class => class,
    };
    let (front, back) = (&text[from..span.start], &text[span.end..to]);
    // "It ends on 1 May and renews if" isn't a condition for the end.
    let back = AND.find(back).map_or(back, |m| &back[..m.start()]);
    let unsure = match class {
        DateClass::Start => IF_AFTER.is_match(back),
        DateClass::End => {
            CONDITION.is_match(&text[s.start..span.start])
                || CONDITION.is_match(back)
                || (WEAK_END.is_match(&text[cue.clone()]) || cue == *span)
                    && (!TERM_WORDS.is_match(whole)
                        || CLOSED.is_match(front)
                        || before.iter().any(|(_, c)| *c == DateClass::Other))
        }
        _ => false,
    };
    let exact = !NOT_EXACTLY.is_match(front) && !NOT_EXACTLY.is_match(back);
    Some((class, cue, exact && !unsure))
}

fn classify_period(text: &str, span: &Range<usize>) -> Option<(PeriodClass, Range<usize>, bool)> {
    let s = sentence(text, span);
    let whole = &text[s.clone()];
    let front = &text[s.start..span.start];
    let after = &text[span.end..s.end];
    let following = |re: &Regex| re.find(after).map(|m| span.start..span.end + m.end());
    let (class, cue) = if let Some(m) = AFTER_IT.find(front)
        && !DIRECT_NOTICE.is_match(after)
    {
        (PeriodClass::Other, s.start + m.start()..span.end)
    } else if let Some(cue) = following(&NOTICE_AFTER) {
        (PeriodClass::Notice, cue)
    } else if let Some(cue) = following(&BEFORE_AFTER) {
        let notice = CANCEL_WORDS.is_match(whole);
        (
            if notice {
                PeriodClass::Notice
            } else {
                PeriodClass::Other
            },
            cue,
        )
    } else if let Some(cue) = following(&RENEWAL_AFTER) {
        (PeriodClass::Renewal, cue)
    } else if let Some(cue) = following(&DURATION_AFTER) {
        (PeriodClass::Duration, cue)
    } else {
        let c = PERIOD_CUE
            .captures_iter(&text[s.start..span.start])
            .last()?;
        let m = c.get_match();
        let cue = s.start + m.start()..s.start + m.end();
        if span.start - cue.end > NEAR {
            return None;
        }
        let class = if c.name("notice").is_some() {
            PeriodClass::Notice
        } else if c.name("renewal").is_some() {
            PeriodClass::Renewal
        } else if c.name("duration").is_some() {
            PeriodClass::Duration
        } else {
            PeriodClass::Other
        };
        if negated(text, s.start, cue.start) {
            return None;
        }
        (class, cue)
    };
    let theirs = THEIR_NOTICE.is_match(whole) && !YOURS_TOO.is_match(whole)
        || (OTHER_PARTY.is_match(whole) && !YOUR_SIDE.is_match(whole))
        || NOTICE_TO_YOU.is_match(whole);
    let class = match class {
        PeriodClass::Notice if theirs => PeriodClass::Other,
        PeriodClass::Duration if TRIAL.is_match(whole) => PeriodClass::Other,
        class => class,
    };
    let at_least = AT_LEAST_BEFORE.is_match(front);
    let about = ABOUT_BEFORE.is_match(front) && !at_least || ABOUT_AFTER.is_match(after);
    // "Cancel at any time, and the rent is payable 7 days in advance".
    let something_else = || {
        let own = own_part(text, span).map_or("", |p| &text[p]);
        let said = CANCEL_WORDS.is_match(own) || TELLING.is_match(own);
        MONEY.is_match(own) || BEFORE_AFTER.is_match(after) && !said
    };
    let unsure = match class {
        PeriodClass::Notice if !NOTICE_AFTER.is_match(after) && something_else() => true,
        // "At least 60 days' notice" does mean 60 days.
        PeriodClass::Notice => [&*SPECIAL_CASE, &*THEIR_NOTICE, &*GIVEN]
            .iter()
            .any(|re| re.is_match(whole)),
        PeriodClass::Duration | PeriodClass::Renewal => at_least,
        PeriodClass::Other => false,
    };
    Some((class, cue, !about && !unsure && !EXAMPLE.is_match(whole)))
}

fn find_periods(text: &str) -> Vec<(Range<usize>, Period)> {
    PERIOD
        .captures_iter(text)
        .filter_map(|c| {
            let span = c.get_match().range();
            let before = &text[..span.start];
            let n = if c.get(3).is_some() {
                let one = A_BEFORE.is_match(before) || DIRECT_NOTICE.is_match(&text[span.end..]);
                one.then_some(1)?
            } else {
                let n = number(&c[1])?;
                // "twelve (10) months" contradicts itself.
                if c.get(2).is_some_and(|m| number(m.as_str()) != Some(n)) {
                    return None;
                }
                n
            };
            if BAD_BEFORE.is_match(before) {
                return None;
            }
            let kind = c
                .get(4)
                .map_or(String::new(), |m| m.as_str().trim().to_lowercase());
            let unit = match (c[5].to_lowercase().as_str(), kind.as_str()) {
                ("day", "working" | "business") => Unit::BusinessDays,
                (_, "working" | "business") => return None,
                ("day", _) => Unit::Days,
                ("week", _) => Unit::Weeks,
                ("fortnight", _) => return Some((span, Period::new(n * 2, Unit::Weeks))),
                ("month", _) => Unit::Months,
                _ => Unit::Years,
            };
            Some((span, Period::new(n, unit)))
        })
        .collect()
}

fn since(text: &str, span: &Range<usize>, dates: &[(Range<usize>, Vec<Date>)]) -> Since {
    let s = sentence(text, span);
    if EVENT_BEFORE.is_match(&text[s.start..span.start]) {
        return Since::SomethingElse;
    }
    let Some(m) = SINCE.find(&text[span.end..s.end]) else {
        return Since::NotSaid;
    };
    let at = span.end + m.end();
    let what = &text[at..s.end];
    if SINCE_EARLIER.is_match(what) {
        return Since::NotSaid;
    }
    if let Some((_, options)) = dates.iter().find(|(d, _)| d.start == at) {
        return Since::Date(options.clone());
    }
    for (pattern, since) in [
        (&*SINCE_PURCHASE, Since::Purchase),
        (&*SINCE_START, Since::Start),
    ] {
        if let Some(m) = pattern.find(what)
            && !SINCE_MORE.is_match(&what[m.end()..])
        {
            return since;
        }
    }
    Since::SomethingElse
}

pub fn analyze(text: &str) -> Analysis {
    let (found, starts_with_event, periods) = together(
        || find_dates(text),
        || STARTS_WITH_EVENT.is_match(text),
        || find_periods(text),
    );
    let dates = found
        .iter()
        .enumerate()
        .map(|(i, (span, options))| {
            let prev = i.checked_sub(1).map(|p| &found[p].0);
            let got = classify_date(text, span, prev, found.get(i + 1).map(|n| &n.0));
            let (class, cue, clear) = got.map_or((None, span.clone(), false), |(c, r, clear)| {
                (Some(c), r, clear)
            });
            FoundDate {
                span: span.clone(),
                options: options.clone(),
                class,
                clear,
                cue,
            }
        })
        .collect();
    let periods = periods
        .into_iter()
        .map(|(span, period)| {
            let got = classify_period(text, &span);
            let (class, cue, clear) = got.map_or((None, span.clone(), false), |(c, r, clear)| {
                (Some(c), r, clear)
            });
            FoundPeriod {
                since: if starts_with_event {
                    Since::SomethingElse
                } else {
                    since(text, &span, &found)
                },
                span,
                period,
                class,
                clear,
                cue,
            }
        })
        .collect();
    Analysis {
        dates,
        periods,
        renewals: renewals(text),
    }
}

fn auto_renews(text: &str) -> Option<bool> {
    let m = RENEWS.find(text)?;
    if negated(text, 0, m.start()) {
        let whole = &text[sentence(text, &m.range())];
        return (!RENEWS_UNLESS.is_match(whole)).then_some(false);
    }
    (RENEWS_ITSELF.is_match(text) && !RENEWS_MAYBE.is_match(text)).then_some(true)
}

fn renewals(text: &str) -> Vec<Range<usize>> {
    let said = RENEWAL_SAID.find_iter(text).map(|m| (m, true));
    let words = RENEWAL_WORD.find_iter(text).map(|m| (m, false));
    let may_renew = |(m, clear): &(regex::Match<'_>, bool)| {
        let s = sentence(text, &m.range());
        let whole = &text[s.clone()];
        if RENEWAL_UNWANTED.is_match(whole) {
            return true;
        }
        if negated(text, s.start, m.start()) {
            return RENEWS_UNLESS.is_match(whole);
        }
        *clear || RENEWAL_BY_ITSELF.is_match(whole)
    };
    said.chain(words)
        .filter(may_renew)
        .map(|(m, _)| m.range())
        .collect()
}

static SEVERAL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(both|either|(each|every|all|any) (one )?(of )?(the |these |your |our )?(contract|agreement|service|subscription|plan|polic|membership|cover|product|package|warrant|guarantee|term\b)|(contracts|agreements|services|subscriptions|plans|policies|memberships|packages|warranties|guarantees)\b)",
    )
    .expect("valid pattern")
});

fn about_several(sentence: &str) -> bool {
    SEVERAL.is_match(sentence)
}

fn anchor(text: &str) -> Option<Anchor> {
    let found: Vec<Anchor> = [
        (&*ANCHOR_ANY, Anchor::AnyTime),
        (&*ANCHOR_QUARTER, Anchor::EndOfQuarter),
        (&*ANCHOR_MONTH, Anchor::EndOfMonth),
        (&*ANCHOR_YEAR, Anchor::EndOfYear),
        (&*ANCHOR_TERM, Anchor::EndOfTerm),
    ]
    .into_iter()
    .filter(|(re, _)| re.is_match(text))
    .map(|(_, a)| a)
    .collect();
    if found.len() == 1 {
        found.first().copied()
    } else {
        None
    }
}

fn anchor_is_for_notice(text: &str, part: &Range<usize>) -> bool {
    let anchors = [
        &*ANCHOR_ANY,
        &*ANCHOR_QUARTER,
        &*ANCHOR_MONTH,
        &*ANCHOR_YEAR,
        &*ANCHOR_TERM,
    ];
    let mut found = anchors
        .iter()
        .flat_map(|re| re.find_iter(&text[part.clone()]))
        .map(|m| part.start + m.start()..part.start + m.end())
        .peekable();
    found.peek().is_some()
        && found.all(|m| {
            let own = own_part(text, &m).map_or("", |p| &text[p]);
            let telling = TELLING.is_match(own) && !ANCHOR_ANY.is_match(&text[m.clone()]);
            ENDING_IT.is_match(&text[sentence(text, &m)])
                && (ENDING_IT.is_match(own) || LEAVING.is_match(own) || telling)
                && !MONEY.is_match(own)
        })
}

fn length_from(text: &str) -> Option<(Period, DateClass)> {
    let text = text.trim();
    let [(span, period)] = find_periods(text).try_into().ok()?;
    let (class, _, clear) = classify_period(text, &span)?;
    if class != PeriodClass::Duration || !clear || NOT_FIXED.is_match(text) {
        return None;
    }
    let from = COUNTED_FROM.captures(&text[span.end..])?;
    let start = from.name("start").is_some();
    Some((
        period,
        if start {
            DateClass::Start
        } else {
            DateClass::Purchase
        },
    ))
}

fn mentions_receipt(text: &str) -> bool {
    RECEIPT.is_match(text)
}

fn mentions_method(text: &str) -> bool {
    METHOD.is_match(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn periods(t: &str) -> Vec<(Period, Option<PeriodClass>)> {
        analyze(t)
            .periods
            .into_iter()
            .map(|p| (p.period, p.class))
            .collect()
    }

    #[test]
    fn sentences_about_more_than_one_contract() {
        for t in [
            "Both renew automatically",
            "Either contract can be cancelled with 30 days' notice",
            "Each of the services renews by itself",
            "Every policy is extended by a year",
            "Our subscriptions renew until you cancel",
        ] {
            assert!(about_several(t), "{t}");
        }
        for t in [
            "The contract renews each year",
            "The service ends after any breach",
            "The contract renews for all members",
        ] {
            assert!(!about_several(t), "{t}");
        }
    }

    #[test]
    fn date_forms() {
        for t in [
            "1 March 2026",
            "1st March 2026",
            "1st of March 2026",
            "1st day of March 2026",
            "March 1st, 2026",
            "March 1, 2026",
            "Mar. 1 2026",
            "01 MAR 2026",
            "01-Mar-2026",
            "2026-03-01",
        ] {
            let found = find_dates(t);
            assert_eq!(found.len(), 1, "{t}");
            assert_eq!(found[0].1, [Date::constant(2026, 3, 1)], "{t}");
        }
        assert!(find_dates("30 February 2026, 45/45/2026, version 1.2.3").is_empty());
        assert_eq!(find_dates("03/04/2026")[0].1.len(), 2);
        assert_eq!(find_dates("04/04/2026")[0].1.len(), 1);
    }

    #[test]
    fn period_forms() {
        let m = |n| Period::new(n, Unit::Months);
        for (t, p) in [
            ("a term of twelve (12) months", m(12)),
            ("a term of twelve (12)months", m(12)),
            ("a 24-month warranty", m(24)),
            ("a term of twenty-four months", m(24)),
            ("lasts one year", m(12)),
            ("lasts for a year", m(12)),
        ] {
            assert_eq!(periods(t), [(p, Some(PeriodClass::Duration))], "{t}");
        }
        for (t, n, unit) in [
            ("sixty days' notice", 60, Unit::Days),
            ("notice of 3 weeks", 3, Unit::Weeks),
            ("a fortnight's notice", 2, Unit::Weeks),
            ("a month's notice", 1, Unit::Months),
            ("3. 60 days' notice", 60, Unit::Days),
            (
                "ten working days' prior written notice",
                10,
                Unit::BusinessDays,
            ),
            ("cancel 30 days before it renews", 30, Unit::Days),
        ] {
            let want = (Period::new(n, unit), Some(PeriodClass::Notice));
            assert_eq!(periods(t), [want], "{t}");
        }
    }

    #[test]
    fn unclear_periods_are_skipped() {
        for t in [
            "a term of twelve (10) months",
            "a term of 1.5 years",
            "a term of 1, 2 years",
            "a term of 6 to 12 months",
            "a term of 6-12 months",
            "a term of one hundred and eighty days",
            "a term of two and a half years",
            "costs 30 a month",
        ] {
            assert_eq!(periods(t), [], "{t}");
        }
    }

    #[test]
    fn renewal_wording() {
        assert_eq!(auto_renews("it renews automatically"), Some(true));
        assert_eq!(
            auto_renews("will be extended by a year unless cancelled"),
            Some(true)
        );
        assert_eq!(auto_renews("does not renew automatically"), Some(false));
        assert_eq!(auto_renews("may be renewed by agreement"), None);
        assert_eq!(auto_renews("ends after a year"), None);
    }

    #[test]
    fn what_a_length_is_counted_from() {
        let years = |n, from| Some((Period::new(n, Unit::Years), from));
        for (text, expected) in [
            (
                "The guarantee is valid for three years from the date of purchase.",
                years(3, DateClass::Purchase),
            ),
            (
                "Warranty: 2 years from purchase",
                years(2, DateClass::Purchase),
            ),
            (
                "The contract runs for 2 years from the start date.",
                years(2, DateClass::Start),
            ),
            ("Warranty: 2 years from delivery", None),
            ("Warranty: 2 years from purchase or delivery", None),
            ("Warranty: 2 years from the purchase of the house", None),
            ("Warranty: at least 2 years from purchase", None),
            (
                "Warranty: 2 years from purchase, 5 years for the motor",
                None,
            ),
            ("The warranty can last 2 years from purchase", None),
            ("Extended by 2 years from purchase", None),
            ("Refunds within 2 years from purchase", None),
        ] {
            assert_eq!(length_from(text), expected, "{text}");
        }
    }

    #[test]
    fn anchor_wording() {
        assert_eq!(
            anchor("before the end of the initial term"),
            Some(Anchor::EndOfTerm)
        );
        assert_eq!(
            anchor("to the end of a calendar quarter"),
            Some(Anchor::EndOfQuarter)
        );
        assert_eq!(anchor("to the end of any month"), Some(Anchor::EndOfMonth));
        assert_eq!(anchor("at any time to the end of the month"), None);
        assert_eq!(anchor("60 days"), None);
    }
}
