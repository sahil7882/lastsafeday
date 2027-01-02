//! German. When the words don't clearly settle a meaning, the answer is None,
//! which makes the result CHECK. Stricter than English in places, because the verb
//! that decides the meaning often comes last.

use super::*;
use crate::dates::Unit;

pub static GERMAN: Language = Language {
    code: "de",
    name: "German",
    tested: false,
    common: &[
        "der", "die", "das", "und", "ist", "nicht", "mit", "den", "von", "zu", "für", "ein",
        "eine", "wird", "sie", "auf", "zum", "zur", "des", "dem", "oder", "bis",
    ],
    goes_on: |before| GOES_ON.is_match(before),
    changes_another: |text| CHANGE.is_match(text),
    analyze,
    renewals,
    about_several,
    auto_renews,
    anchor,
    anchor_is_for_notice,
    after_the_term,
    length_from,
    mentions_receipt: |text| RECEIPT.is_match(text),
    mentions_method: |text| METHOD.is_match(text),
};

/// Umlauts are also found as "ue" and so on, so none may be inside [brackets].
macro_rules! re {
    ($name:ident, $($part:expr),+) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| {
            let mut pattern = [r"(?i)", $($part),+].concat();
            for (umlaut, both) in [("ä", "(?:ä|ae)"), ("ö", "(?:ö|oe)"), ("ü", "(?:ü|ue)"), ("ß", "(?:ß|ss)")] {
                pattern = pattern.replace(umlaut, both);
            }
            Regex::new(&pattern).expect("valid pattern")
        });
    };
}

const MONTH: &str = r"(januar|jänner|jan|februar|feb|märz|mrz|april|apr|mai|juni|jun|juli|jul|august|aug|september|sept|sep|oktober|okt|november|nov|dezember|dez)";
const NUMBER: &str = r"(\d{1,3}|(?:(?:ein|zwei|drei|vier|fünf|sechs|sieben|acht|neun)und)?(?:zwanzig|dreißig|vierzig|fünfzig|sechzig|siebzig|achtzig|neunzig)|dreizehn|vierzehn|fünfzehn|sechzehn|siebzehn|achtzehn|neunzehn|eine[nmr]?|ein|zwei|drei|vier|fünf|sechs|sieben|acht|neun|zehn|elf|zwölf)";

re!(
    GOES_ON,
    r"(?:^|[^\d.,])\d{1,2}$|\b(?:z\.\s?b|d\.\s?h|u\.\s?a|z|d|u|bzw|ca|nr|abs|inkl|einschl|ggf|evtl|max|mind|str|tel|vgl|bspw|jan|feb|mrz|apr|jun|jul|aug|sept?|okt|nov|dez)$"
);
re!(DAY_FIRST, r"\b(\d{1,2})\.?\s*", MONTH, r"\.?\s+(\d{4})\b");
re!(ISO, r"\b(\d{4})-(\d{2})-(\d{2})\b");
re!(
    PERIOD,
    r"\b",
    NUMBER,
    r"\s*(?:\(\s*",
    NUMBER,
    r"\s*\)\s*)?[\s-]*(?:(volle|ganze|weitere|aufeinanderfolgende)[nrs]?\s+)?(?:(kalendertag|arbeitstag|werktag|tag|woche|monat|jahr)(?:e?s|en?|n)?|(tägig|wöchig|monatig|jährig)(?:e[nrsm]?)?)\b"
);

// What a date is.
re!(
    DATE_CUE,
    r"\b(?:(?P<start>(?:vertrags|miet|versicherungs|laufzeit|leistungs|mitgliedschafts|garantie|abo)?beginn(?:t|en)?|start(?:et|datum)?|gültig (?:ab|seit)|gilt (?:ab|seit)|läuft (?:ab|seit))|(?P<end>(?:vertrags|miet|versicherungs|laufzeit|garantie)?ende|ende(?:t|n)|ablaufdatum|ablauf|erlischt|verfällt|(?:gültig|gilt|läuft|befristet)(?: noch| ist)? bis)|(?P<purchase>kauf(?:datum|tag)|kauf|gekauft|erworben)|(?P<other>unterzeichn\w*|unterschr\w*|geschlossen|abgeschlossen|abschluss\w*|vertragsschluss\w*|datum|stand|ausgestellt|ausstellung\w*|geboren|geburts\w*|rechnung\w*|zahl\w*|bezahl\w*|einzug\w*|fällig\w*|liefer\w*|geliefert|kündig\w*|gekündigt|frist\w*|widerr\w*|rückgabe\w*|rücktritt\w*|erstatt\w*|angebot\w*|aktion\w*|rabatt\w*|preis\w*|kaufpreis|kaufvertrag\w*|miete|beitrag\w*|beiträge|erhöh\w*|änder\w*|geändert\w*|gebühr\w*|kosten|kostet|kostenpflichtig\w*|betr(?:ä|a)g\w*|nachtrag\w*|bisher\w*|zuletzt|frühere\w*|vorherig\w*|ersetzt\w*|erhalten|eingang\w*|eingegangen|zugang|übergabe\w*|probezeit\w*|prüf\w*|termin\w*|verlänger\w*))\b"
);
re!(
    NEGATION,
    r"\b(?:nicht|nie|niemals|kein(?:e[nmrs]?)?|ohne|weder)\b"
);
re!(
    CONDITION,
    r"\b(?:wenn|sofern|falls|soweit|solange|es sei denn|außer)\b"
);
re!(
    EXAMPLE,
    r"\b(?:zum beispiel|beispielsweise|bspw)\b|\bbeispiel:|\bz\.\s?b\."
);
// Not the date or length itself, or not of this contract.
re!(
    NOT_EXACTLY,
    r"\b(?:frühestens|voraussichtlich|vermutlich|wohl|würde\w*|etwa|circa|ca|ungefähr|rund|maximal|höchstens|bis zu|wahlweise|optional|ursprünglich\w*|bisherig\w*|früher\w*|alte[nrs]?|geschäftsjahr\w*|kalenderjahr|vorvertrag\w*)\b"
);
re!(AT_LEAST, r"\b(?:mindestens|spätestens|wenigstens)\b");
re!(
    TRIAL,
    r"\b(?:probe(?:monat|abo|abonnement|zeitraum|phase|woche|mitgliedschaft)|test(?:phase|zeitraum|monat|abo|woche)|gratis(?:monat|phase|zeitraum)|kostenlos\w* (?:test|probe)\w*)"
);
re!(
    TERM_WORDS,
    r"vertrag|laufzeit|mietverh|mietzeit|versicherung|schutz|garantie|gewährleistung|mitglied|\babo|gültig|\bgilt\b|\bläuft\b|befristet|ausweis"
);
re!(WEAK_FROM, r"\bab(?: dem| sofort)?\s*$");
re!(RANGE_FROM, r"\bvom\s*$");
re!(RANGE_TO, r"^\W*(?:bis|-)");
re!(
    WEAK_TO,
    r"\bbis(?: zum| einschließlich| einschl\.| inklusive| inkl\.)*\s*$"
);
re!(RUNS, r"\b(?:läuft|laufen)\b");
re!(OUT, r"^\s*ab\b");
re!(COUNTS_TO, r"\b(?:vor|nach|zum|zur|seit)\s+(?:\w+\s+)?$");

// What a period is.
const EVENT: &str = r"(?:(?:der|die|das|dem|des|den|ihrer|ihre|erster|ersten|erfolgter|erfolgreicher|tag|datum)\s+)*(?:\w*lieferung|übergabe|\w*installation|\w*aktivierung|freischaltung|inbetriebnahme|erhalt|empfang|zugang|unterzeichnung|unterschrift|vertrags(?:ab)?schluss\w*|abschluss|zustellung|rechnungs\w*|registrierung|anmeldung|abnahme|bereitstellung|versand|einzug|nutzung|anschluss\w*|fertigstellung)\b";
re!(
    SINCE,
    r"^\W*(?:\w+\W+){0,8}?(?:ab|nach|seit|beginnend|gerechnet|vom)\b(?: ab| vom| mit)?(?: dem| der| einschließlich)?\s*"
);
re!(
    SINCE_EARLIER,
    r"^(?:ablauf|ende|dieser|diesem|deren|dessen|welchem|welcher)\b"
);
re!(
    SINCE_PURCHASE,
    r"^(?:(?:datum|tag) des )?(?:kaufdatum|kaufs|kauftag|kauf)\b(?: des (?:geräts|produkts|artikels)\b)?"
);
re!(
    SINCE_START,
    r"^(?:vertrags|miet|versicherungs|laufzeit)?beginn\b(?: (?:des vertrags|der laufzeit|der mitgliedschaft|der versicherung|des mietverhältnisses)\b)?"
);
re!(SINCE_MORE, r"^\W*(?:oder|der|des|von|bzw|je nachdem)\b");
re!(
    EVENT_BEFORE,
    r"\b(?:ab|nach|mit|seit|bei)\s+(?:dem\s+)?",
    EVENT
);
re!(
    STARTS_WITH_EVENT,
    r"\b(?:garantie|gewährleistung|\w*laufzeit|vertrag|frist|mitgliedschaft|versicherungsschutz|abo|sie|er|es)\s+(?:beginnt|startet|läuft|gilt|zählt)\s+(?:jeweils |erst |jedoch )*(?:ab|mit|nach|bei)\s+",
    EVENT
);
re!(
    BAD_BEFORE,
    r"(?:",
    NUMBER,
    r"\s*(?:oder|bis|und|-)|hundert(?:und)?|halb\w*|[\d][./,])\s*$"
);
re!(
    NOTICE_AFTER,
    r"^\W*(?:\w+\W+){0,2}kündigungsfrist\b|^\W*im voraus\b"
);
re!(AFTER_IT, r"\b(?:nach|binnen|innerhalb(?: von)?)\s+$");
re!(BEFORE_AFTER, r"^\W*(?:vor|vorher|zuvor)\b");
re!(TO_THE_END, r"^\W*(?:jeweils )?(?:zum|auf das|auf den)\b");
re!(CANCEL_WORDS, r"\b(?:\w*kündig\w*|gekündigt\w*|kündbar)\b");
re!(
    SPECIAL_NOTICE,
    r"\b(?:sonderkündigung\w*|außerordentlich\w*|fristlos\w*|ankündig\w*|angekündigt\w*)"
);
re!(
    SPECIAL_CASE,
    r"\bprobezeit\b|\btestphase\b|\bumzug\w*|\berstmals\b|\bnach (?:\w+ ){1,2}(?:jahre?n?|monate?n?)\b|^\W*bei\b"
);
re!(
    AFTER_THE_TERM,
    r"\b(?:danach|anschließend|sodann|nach (?:dem )?(?:ablauf|ende)|nach der (?:\w+ )?\w*laufzeit|während der verlängerung|(?:ist|sind|kann|können) (?:er |sie |es )?dann)\b"
);
re!(RENEWAL_WORDS, r"\b(?:verlänger\w*|prolong\w*|erneuer\w*)\b");
re!(
    BY,
    r"\b(?:um|für|auf)(?: jeweils| weitere| je| nochmals| ein)*\s*$|\bjeweils\s*$|\bweitere\s*$"
);
re!(RENEWAL_AFTER, r"^\W*(?:\w+\W+){0,2}verlängerung");
re!(
    DURATION_AFTER,
    r"^\W*(?:\w+\W+){0,1}(?:\w*garantie|gewährleistung|\w*laufzeit|\w*vertragsdauer|\w*vertrag|mitgliedschaft|\w*versicherung|abo|abonnement)\b"
);
re!(
    PERIOD_CUE,
    r"\b(?:(?P<notice>kündigungsfrist\w*)|(?P<frist>frist)|(?P<renewal>verlänger\w*|weitere[nr]?)|(?P<duration>(?:mindest|erst|grund|anfangs|vertrags|mindestvertrags|miet)?laufzeit|(?:mindest)?(?:vertrags)?dauer|mindestmietzeit|(?:hersteller|geräte)?garantie|gewährleistung|garantiezeit|läuft|gilt|gültig|befristet)|(?P<other>innerhalb|binnen|nach|alle|pro|je|jede[nrs]?|zahl\w*|preis\w*|beitrag\w*|erstatt\w*|widerr\w*|rückgabe\w*|zins\w*|alter|alt|gebühr\w*|kosten|kostet|kaution\w*|verzug\w*|probezeit\w*|verjähr\w*))\b"
);
re!(
    OTHER_PARTY,
    r"\b(?:kann|können|darf|dürfen|behält|behalten|ist berechtigt|sind berechtigt)\W+(?:\w+\W+){0,2}?(?:wir|(?:der|die|das) (?:vermieter|anbieter|versicherer|verkäufer|betreiber|arbeitgeber|studio|gesellschaft|bank|unternehmen))\b|\b(?:wir|(?:der|die|das) (?:vermieter|anbieter|versicherer|verkäufer|betreiber|arbeitgeber|studio|gesellschaft|bank|unternehmen))\W+(?:\w+\W+){0,2}?(?:kann|können|darf|dürfen|behält|behalten|ist berechtigt|sind berechtigt)\b|\b(?:vom|durch den|durch die|von der) (?:vermieter|anbieter|versicherer|verkäufer|betreiber|arbeitgeber|gesellschaft|bank)\b|\b(?:für|des|der) (?:den |die |das |unser\w* )?(?:vermieters?|anbieters?|versicherers?|verkäufers?|betreibers?|arbeitgebers?|gesellschaft|bank)\b"
);
re!(
    YOUR_SIDE,
    r"\b(?:beide[nrs]?|beiderseits|jede[rn]? (?:vertrags)?partei|sie|mieter|mitglied|kunde|kunden|käufer|versicherungsnehmer|arbeitnehmer|abonnent|verbraucher)\b"
);

// Renewal.
re!(
    RENEWS_NOT,
    r"\bverläng\w+ (?:er |sie |es )?sich (?:(?:der|die|das|vertrag|abo|mitgliedschaft|versicherung|automatisch|stillschweigend|dann|danach|jedoch|aber) )*nicht\b|\bnicht (?:automatisch |stillschweigend )?(?:verläng\w+|erneuert)|\bkeine (?:\w+ ){0,2}verlängerung\b|\bohne (?:automatische |stillschweigende )?verlängerung\b|\bverlängerung (?:\w+ ){0,3}(?:nicht|ausgeschlossen)\b|\bendet (?:\w+ ){0,3}automatisch\b"
);
re!(
    RENEWS_ITSELF,
    r"\bverläng(?:ert|ern) (?:[^\s,;.]+ ){0,4}sich\b|\bsich (?:[^\s,;.]+ ){0,10}verläng(?:ert|ern)\b|\b(?:automatisch\w*|stillschweigend\w*)\b"
);
re!(
    RENEWS_MAYBE,
    r"\b(?:kann|können|könnte|darf|möglich|option\w*|auf wunsch|auf antrag|vereinbar\w*|einvernehm\w*|zustimm\w*|nur)\b"
);
re!(INSTEAD, r"\bsondern\b");
re!(
    RENEWAL_SAID,
    r"\bverläng(?:ert|ern) (?:[^\s,;.]+ ){0,4}sich\b|\bsich (?:[^\s,;.]+ ){0,10}verläng(?:ert|ern)\b|\berneuert sich\b|\bunbefristet\w*|\bunbestimmte zeit\b|\bbis auf weiteres\b|\bläuft (?:[^\s,;.]+ ){0,4}weiter\b"
);

// What notice counts back to.
const TO: &str =
    r"\b(?:zum|vor|vor dem|bis zum|auf das|auf den|mit)\s+(?:jeweiligen\s+|nächsten\s+)?";
// What else has a day in a contract.
re!(
    MONEY,
    r"\b(?:mieten?|mietzins|fällig\w*|zahl(?:en|bar|t|ung|ungen)|bezahl\w*|gebühr(?:en)?|kaution|preise?|rate|raten|rechnung\w*)\b"
);
re!(ANCHOR_ANY, r"\bjederzeit\b");
re!(
    ANCHOR_QUARTER,
    r"\bquartalsende\b|\b(?:ende|schluss|ablauf) (?:des|eines|eines jeden|jedes) (?:kalender)?(?:quartals|vierteljahres)\b"
);
re!(
    ANCHOR_MONTH,
    r"\bmonatsende\b|\b(?:ende|schluss|ablauf) (?:des|eines|eines jeden|jedes) (?:kalender)?monats\b"
);
re!(
    ANCHOR_YEAR,
    r"\bjahresende\b|\b(?:ende|schluss|ablauf) (?:des|eines|eines jeden|jedes) kalenderjahre?s\b"
);
re!(
    ANCHOR_TERM,
    TO,
    r"(?:(?:vertrags|laufzeit)ende|(?:ende|ablauf|schluss) (?:der|des|ihrer|ihres|einer|eines) (?:[^\s,;.]+ ){0,3}?(?:\w*laufzeit|vertrag(?:e?s)?|vertragsdauer|mietzeit|mietverhältnisses|mitgliedschaft|abos|abonnements|versicherungsjahre?s|vertragsjahre?s|verlängerungszeitraums|vertragsverhältnisses)|ablauf (?:schriftlich |in textform |von einer partei |von ihnen )?(?:ge)?kündig\w*|ablauf\W*$)\b?"
);
re!(
    ENDING_IT,
    r"\b(?:\w*kündig\w*|gekündigt|kündbar|beenden|beendet)\b"
);
re!(
    COUNTED_FROM,
    r"^,? (?:ab|nach|seit) (?:dem )?(?:(?P<purchase>kaufdatum|kauf|datum des kaufs|tag des kaufs)|(?P<start>vertragsbeginn|beginn des vertrags|beginn der laufzeit))[.,;]?$"
);
re!(
    NOT_FIXED,
    r"\b(?:wenn|falls|sofern|soweit|nur|kann|können|außer|bis zu|mindestens|höchstens|maximal|als|etwa|ca|circa|ungefähr|rund|nicht|nie|kein\w*|ohne)\b"
);

re!(
    RECEIPT,
    r"\b(?:eingeh\w*|eingang\w*|eingegangen|zugeh\w*|zugang|zugegangen|vorlieg\w*|erhalten|erhalt)\b"
);
re!(
    METHOD,
    r"\b(?:schriftlich\w*|schriftform|textform|e-?mail|post|brief\w*|einschreiben|online|app|portal|formular|fax|telefon\w*)\b"
);
re!(
    CHANGE,
    r"\bnachtrag\b|\b(?:vertragsänderung|änderungsvereinbarung|zusatzvereinbarung)\b|\bänder(?:n|t) (?:wir|sich|ihr\w*)\b|\bwir ändern\b|\b(?:wird|werden) (?:wie folgt )?geändert\b|\bfolgende (?:änderung|anpassung)\w*|\bersetz(?:t|en) (?:den|die|das|alle)\b|\bänderung (?:ihres|unseres) vertrag|\btritt an die stelle\b"
);

fn number(s: &str) -> Option<i32> {
    if let Ok(n) = s.parse() {
        return Some(n);
    }
    const SMALL: [&str; 19] = [
        "ein",
        "zwei",
        "drei",
        "vier",
        "fünf",
        "sechs",
        "sieben",
        "acht",
        "neun",
        "zehn",
        "elf",
        "zwölf",
        "dreizehn",
        "vierzehn",
        "fünfzehn",
        "sechzehn",
        "siebzehn",
        "achtzehn",
        "neunzehn",
    ];
    const TENS: [&str; 8] = [
        "zwanzig", "dreißig", "vierzig", "fünfzig", "sechzig", "siebzig", "achtzig", "neunzig",
    ];
    let find = |list: &[&str], w: &str| {
        let i = list.iter().position(|x| *x == w)?;
        i32::try_from(i + 1).ok()
    };
    let s = s
        .to_lowercase()
        .replace("fuenf", "fünf")
        .replace("zwoelf", "zwölf")
        .replace("dreissig", "dreißig");
    if s.starts_with("eine") {
        return Some(1);
    }
    if let Some(n) = find(&SMALL, &s) {
        return Some(n);
    }
    let (ones, tens) = match s.split_once("und") {
        Some((ones, tens)) => (find(&SMALL, ones)?, tens),
        None => (0, s.as_str()),
    };
    Some((find(&TENS, tens)? + 1) * 10 + ones)
}

fn month(s: &str) -> i8 {
    const NAMES: [&str; 12] = [
        "jan", "feb", "mär", "apr", "mai", "jun", "jul", "aug", "sep", "okt", "nov", "dez",
    ];
    let s = s.to_lowercase();
    let s = s.replace("mae", "mär").replace("mrz", "mär");
    let s = s.replace("jän", "jan").replace("jaen", "jan");
    NAMES
        .iter()
        .position(|m| s.starts_with(m))
        .and_then(|i| i8::try_from(i + 1).ok())
        .unwrap_or(0)
}

fn find_dates(text: &str) -> Dates {
    let make = |y: &str, m: i8, d: &str| {
        let date = Date::new(y.parse().unwrap_or(0), m, d.parse().unwrap_or(0));
        date.into_iter().collect()
    };
    let mut found: Dates = Vec::new();
    for c in DAY_FIRST.captures_iter(text) {
        found.push((c.get_match().range(), make(&c[3], month(&c[2]), &c[1])));
    }
    for c in ISO.captures_iter(text) {
        let m = c[2].parse().unwrap_or(0);
        found.push((c.get_match().range(), make(&c[1], m, &c[3])));
    }
    found.extend(numeric_dates(text, true));
    first_ones(found)
}

fn sentence(text: &str, span: &Range<usize>) -> Range<usize> {
    super::sentence(text, span, |before| GOES_ON.is_match(before))
}

/// The part of a sentence between commas. "Nicht" belongs to its own part: "er
/// verlängert sich, wenn er nicht gekündigt wird" isn't a negation of the renewal.
fn clause(text: &str, span: &Range<usize>) -> Range<usize> {
    let s = sentence(text, span);
    let start = text[s.start..span.start].rfind(", ");
    let end = text[span.end..s.end].find(", ");
    start.map_or(s.start, |i| s.start + i + 1)..end.map_or(s.end, |i| span.end + i)
}

fn negated(text: &str, span: &Range<usize>, cue: &Range<usize>) -> bool {
    [span, cue]
        .iter()
        .any(|r| NEGATION.is_match(&text[clause(text, r)]))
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

/// A cue in front of the date, or None if two of them disagree.
fn cue_before(text: &str, before: &Cues, date: usize) -> Option<(DateClass, Range<usize>)> {
    let (cue, class) = before.last()?;
    if date - cue.end > NEAR {
        return None;
    }
    // "Three months before the end: 30 September" isn't about the end.
    let start = text[..cue.start]
        .rfind(['\n', '.', ';'])
        .map_or(0, |i| i + 1);
    if *class != DateClass::Other && COUNTS_TO.is_match(&text[start..cue.start]) {
        return None;
    }
    if let Some((other, _)) = before.iter().rev().find(|(_, c)| c != class) {
        let between = &text[other.end..cue.start];
        // In a list of labels and values, each label has its own value.
        let listed = between.contains(|c: char| c.is_ascii_digit())
            && text[cue.end..date].trim_start().starts_with(':');
        if words(between) <= 6 && !listed {
            return None;
        }
    }
    Some((*class, cue.clone()))
}

fn classify_date(
    text: &str,
    span: &Range<usize>,
    prev: Option<&Range<usize>>,
    next: Option<&Range<usize>>,
) -> Option<(DateClass, Range<usize>)> {
    let s = sentence(text, span);
    let whole = &text[s.clone()];
    if EXAMPLE.is_match(whole) {
        return None;
    }
    let from = prev.map_or(s.start, |p| p.end.max(s.start));
    let to = next.map_or(s.end, |n| n.start.min(s.end));
    let front = &text[from..span.start];
    let back = &text[span.end..to];
    let before = date_cues(text, from..span.start);
    // Words such as "ab" and "bis" only count if nothing else could be meant.
    let plain = || {
        TERM_WORDS.is_match(whole)
            && date_cues(text, s.clone())
                .iter()
                .all(|(_, c)| *c != DateClass::Other)
    };
    let (class, cue) = if let Some(m) = RUNS.find_iter(front).last()
        && OUT.is_match(back)
        && before.is_empty()
    {
        (DateClass::End, from + m.start()..from + m.end())
    } else if !before.is_empty() {
        cue_before(text, &before, span.start)?
    } else if WEAK_FROM.is_match(front) || RANGE_FROM.is_match(front) && RANGE_TO.is_match(back) {
        if !plain() {
            return None;
        }
        (DateClass::Start, span.clone())
    } else if WEAK_TO.is_match(front) {
        if !plain() {
            return None;
        }
        (DateClass::End, span.clone())
    } else {
        let part = clause(text, span);
        let after = date_cues(text, span.end..to.min(part.end).max(span.end));
        let (cue, class) = after.first()?;
        let all_agree = after.iter().all(|(_, c)| c == class);
        if words(&text[span.end..cue.start]) > 6 || !all_agree {
            return None;
        }
        (*class, cue.clone())
    };
    let own = &text[clause(text, span)];
    if negated(text, span, &cue) || NOT_EXACTLY.is_match(own) || AT_LEAST.is_match(own) {
        return None;
    }
    // "Er endet am 31. Mai, wenn er gekündigt wird."
    if class == DateClass::End && CONDITION.is_match(whole) {
        return None;
    }
    // A trial's dates aren't the contract's dates.
    let class = match class {
        DateClass::End if TRIAL.is_match(whole) => DateClass::TrialEnd,
        DateClass::Start if TRIAL.is_match(whole) => DateClass::Other,
        class => class,
    };
    Some((class, cue))
}

fn classify_period(text: &str, span: &Range<usize>) -> Option<(PeriodClass, Range<usize>)> {
    let s = sentence(text, span);
    let whole = &text[s.clone()];
    if EXAMPLE.is_match(whole) {
        return None;
    }
    let part = clause(text, span);
    let clause = &text[part.clone()];
    let after = &text[span.end..s.end];
    let front = &text[s.start..span.start];
    let following = |re: &Regex| re.find(after).map(|m| span.start..span.end + m.end());
    let cancel = CANCEL_WORDS.is_match(whole);
    let (class, cue) = if let Some(m) = AFTER_IT.find(front) {
        (PeriodClass::Other, s.start + m.start()..span.end)
    } else if let Some(cue) = following(&NOTICE_AFTER).filter(|_| cancel) {
        (PeriodClass::Notice, cue)
    } else if let Some(cue) = following(&BEFORE_AFTER) {
        let notice = cancel && !RENEWAL_WORDS.is_match(clause);
        (
            if notice {
                PeriodClass::Notice
            } else {
                PeriodClass::Other
            },
            cue,
        )
    } else if let (Some(by), Some(renews)) = (BY.find(front), RENEWAL_WORDS.find(clause)) {
        let (a, b) = (part.start + renews.start(), part.start + renews.end());
        let start = (s.start + by.start()).min(a);
        (PeriodClass::Renewal, start..span.end.max(b))
    } else if let Some(cue) = following(&RENEWAL_AFTER) {
        (PeriodClass::Renewal, cue)
    } else if let Some(cue) = following(&DURATION_AFTER) {
        (PeriodClass::Duration, cue)
    } else {
        let c = PERIOD_CUE.captures_iter(front).last();
        let near = c
            .as_ref()
            .filter(|c| front.len() - c.get_match().end() <= NEAR);
        if let Some(c) = near {
            let m = c.get_match();
            let class = if c.name("notice").is_some() || c.name("frist").is_some() && cancel {
                PeriodClass::Notice
            } else if c.name("renewal").is_some() {
                PeriodClass::Renewal
            } else if c.name("duration").is_some() {
                PeriodClass::Duration
            } else {
                PeriodClass::Other
            };
            (class, s.start + m.start()..s.start + m.end())
        } else {
            let cue = following(&TO_THE_END).filter(|_| CANCEL_WORDS.is_match(clause))?;
            (PeriodClass::Notice, cue)
        }
    };
    // "Wenn er nicht drei Monate vorher gekündigt wird" does state a period.
    if NEGATION.is_match(clause) && !(class == PeriodClass::Notice && CONDITION.is_match(clause)) {
        return None;
    }
    let other_side = |part: &str| OTHER_PARTY.is_match(part) && !YOUR_SIDE.is_match(part);
    let theirs = other_side(whole) || other_side(clause);
    Some((
        match class {
            PeriodClass::Notice if theirs || SPECIAL_NOTICE.is_match(whole) => PeriodClass::Other,
            PeriodClass::Notice if SPECIAL_CASE.is_match(clause) => return None,
            PeriodClass::Duration | PeriodClass::Renewal
                if NOT_EXACTLY.is_match(clause) || AT_LEAST.is_match(clause) =>
            {
                return None;
            }
            // It says nothing about how the first term ends.
            PeriodClass::Notice if after_the_term(text, span) => return None,
            PeriodClass::Duration if TRIAL.is_match(whole) => PeriodClass::Other,
            class => class,
        },
        cue,
    ))
}

/// Whether the words are about the time after the first term. "Nach Ablauf verlängert
/// er sich, wenn er nicht drei Monate vorher gekündigt wird" is about each term.
fn after_the_term(text: &str, span: &Range<usize>) -> bool {
    let clause = &text[clause(text, span)];
    AFTER_THE_TERM.is_match(clause)
        || AFTER_THE_TERM.is_match(&text[sentence(text, span)]) && !CONDITION.is_match(clause)
}

fn find_periods(text: &str) -> Vec<(Range<usize>, Period)> {
    PERIOD
        .captures_iter(text)
        .filter_map(|c| {
            let span = c.get_match().range();
            let n = number(&c[1])?;
            // "zwölf (10) Monate" contradicts itself.
            if c.get(2).is_some_and(|m| number(m.as_str()) != Some(n))
                || BAD_BEFORE.is_match(&text[..span.start])
            {
                return None;
            }
            let unit = c.get(4).or(c.get(5))?.as_str().to_lowercase();
            let unit = match unit.replace("ae", "ä").replace("oe", "ö").as_str() {
                "tag" | "kalendertag" | "tägig" => Unit::Days,
                "arbeitstag" => Unit::BusinessDays,
                // Saturdays count for some of them and not for others.
                "werktag" => return None,
                "woche" | "wöchig" => Unit::Weeks,
                "monat" | "monatig" => Unit::Months,
                _ => Unit::Years,
            };
            Some((span, Period::new(n, unit)))
        })
        .collect()
}

fn since(text: &str, span: &Range<usize>, dates: &Dates) -> Since {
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
            let (class, cue) = got.map_or((None, span.clone()), |(c, r)| (Some(c), r));
            FoundDate {
                span: span.clone(),
                options: options.clone(),
                class,
                clear: true,
                cue,
            }
        })
        .collect();
    let periods = periods
        .into_iter()
        .map(|(span, period)| {
            let got = classify_period(text, &span);
            let (class, cue) = got.map_or((None, span.clone()), |(c, r)| (Some(c), r));
            FoundPeriod {
                since: if starts_with_event {
                    Since::SomethingElse
                } else {
                    since(text, &span, &found)
                },
                span,
                period,
                class,
                clear: true,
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
    if CONDITION.is_match(text) || !RENEWS_NOT.is_match(text) {
        let itself = RENEWAL_WORDS.is_match(text) && RENEWS_ITSELF.is_match(text);
        let unsure = RENEWS_MAYBE.is_match(text) || RENEWS_NOT.is_match(text);
        return (itself && !unsure).then_some(true);
    }
    // It could renew in another way than the one it rules out.
    let rest = RENEWS_NOT.replace_all(text, "");
    (!RENEWAL_WORDS.is_match(&rest) && !INSTEAD.is_match(text)).then_some(false)
}

fn renewals(text: &str) -> Vec<Range<usize>> {
    let said = RENEWAL_SAID.find_iter(text).map(|m| (m, true));
    let named = RENEWAL_WORDS.find_iter(text).map(|m| (m, false));
    let may_renew = |(m, clear): &(regex::Match<'_>, bool)| {
        let whole = &text[sentence(text, &m.range())];
        let not = auto_renews(whole) == Some(false);
        !not && (*clear || RENEWS_ITSELF.is_match(whole) || CONDITION.is_match(whole))
    };
    said.chain(named)
        .filter(may_renew)
        .map(|(m, _)| m.range())
        .collect()
}

static SEVERAL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(beide[nrs]?\b|jede[mnrs]? (dieser |der )?\w*(vertrag|verträge|tarif|dienst|leistung|abo|paket|versicherung|garantie)|\w*(verträge|verträgen|tarife|tarifen|dienste|diensten|abos|abonnements|pakete|paketen|versicherungen|garantien|mitgliedschaften)\b)",
    )
    .expect("valid pattern")
});

fn about_several(sentence: &str) -> bool {
    SEVERAL.is_match(sentence)
}

fn anchors() -> [(&'static Regex, Anchor); 5] {
    [
        (&*ANCHOR_ANY, Anchor::AnyTime),
        (&*ANCHOR_QUARTER, Anchor::EndOfQuarter),
        (&*ANCHOR_MONTH, Anchor::EndOfMonth),
        (&*ANCHOR_YEAR, Anchor::EndOfYear),
        (&*ANCHOR_TERM, Anchor::EndOfTerm),
    ]
}

fn anchor(text: &str) -> Option<Anchor> {
    let mut found = anchors().into_iter().filter(|(re, _)| re.is_match(text));
    match (found.next(), found.next()) {
        (Some((_, a)), None) => Some(a),
        _ => None,
    }
}

fn anchor_is_for_notice(text: &str, part: &Range<usize>) -> bool {
    let mut found = anchors()
        .into_iter()
        .flat_map(|(re, _)| re.find_iter(&text[part.clone()]))
        .map(|m| part.start + m.start()..part.start + m.end())
        .peekable();
    found.peek().is_some()
        && found.all(|m| {
            let whole = &text[sentence(text, &m)];
            let own = &text[clause(text, &m)];
            ENDING_IT.is_match(whole) && !SPECIAL_NOTICE.is_match(whole) && !MONEY.is_match(own)
        })
}

fn length_from(text: &str) -> Option<(Period, DateClass)> {
    let text = text.trim();
    let [(span, period)] = find_periods(text).try_into().ok()?;
    let (class, _) = classify_period(text, &span)?;
    if class != PeriodClass::Duration || NOT_FIXED.is_match(text) {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn dates(t: &str) -> Vec<Option<DateClass>> {
        analyze(t).dates.into_iter().map(|d| d.class).collect()
    }
    fn periods(t: &str) -> Vec<(i32, Unit, Option<PeriodClass>)> {
        let found = analyze(t).periods.into_iter();
        found
            .map(|p| (p.period.n, p.period.unit, p.class))
            .collect()
    }

    #[test]
    fn date_forms() {
        for t in [
            "1. März 2026",
            "01. März 2026",
            "1. Maerz 2026",
            "1.März 2026",
            "1. Mrz. 2026",
            "1.3.2026",
            "01.03.2026",
            "01.03.26",
            "2026-03-01",
        ] {
            let found = find_dates(t);
            assert_eq!(found.len(), 1, "{t}");
            assert_eq!(found[0].1, [Date::constant(2026, 3, 1)], "{t}");
        }
        assert!(find_dates("30. Februar 2026, 45.45.2026, Version 1.2.3").is_empty());
        // Not the German way to write it.
        assert_eq!(find_dates("03/04/2026")[0].1.len(), 2);
        for (i, m) in [
            "Januar",
            "Februar",
            "März",
            "April",
            "Mai",
            "Juni",
            "Juli",
            "August",
            "September",
            "Oktober",
            "November",
            "Dezember",
        ]
        .iter()
        .enumerate()
        {
            let found = find_dates(&format!("2. {m} 2026"));
            assert_eq!(usize::try_from(found[0].1[0].month()).unwrap(), i + 1);
        }
    }

    #[test]
    fn number_words() {
        for (t, n) in [
            ("ein", 1),
            ("einem", 1),
            ("zwölf", 12),
            ("zwoelf", 12),
            ("achtzehn", 18),
            ("zwanzig", 20),
            ("vierundzwanzig", 24),
            ("dreißig", 30),
            ("sechsunddreissig", 36),
            ("neunzig", 90),
        ] {
            assert_eq!(number(t), Some(n), "{t}");
        }
    }

    #[test]
    fn what_a_date_is() {
        use DateClass::*;
        for (t, class) in [
            ("Der Vertrag beginnt am 1. März 2026.", Start),
            ("Vertragsbeginn: 01.03.2026", Start),
            ("Der Vertrag läuft ab dem 1. März 2026.", Start),
            ("Die Versicherung gilt ab 01.03.2026.", Start),
            ("Der Vertrag endet am 31. Dezember 2026.", End),
            ("Der Vertrag endet mit Ablauf des 31.12.2026.", End),
            ("Am 31. Dezember 2026 endet der Vertrag.", End),
            ("Gültig bis: 02.05.2031", End),
            ("Der Vertrag läuft am 31. Dezember 2026 ab.", End),
            ("Der Vertrag ist bis zum 31. Dezember 2026 befristet.", End),
            (
                "Der Vertrag mit der Beispiel GmbH endet am 31.12.2026.",
                End,
            ),
            ("Kaufdatum: 14.02.2026", Purchase),
            ("Sie haben das Gerät am 14.02.2026 gekauft.", Purchase),
            ("Der Vertrag wurde am 1. März 2026 geschlossen.", Other),
            ("Kaufvertrag vom 14.02.2026", Other),
            ("Der Probemonat endet am 31. März 2026.", TrialEnd),
            ("Das kostenlose Probeabo endet am 31. März 2026.", TrialEnd),
        ] {
            assert_eq!(dates(t), [Some(class)], "{t}");
        }
        let range = "Der Vertrag gilt vom 1. März 2026 bis zum 28. Februar 2027.";
        assert_eq!(dates(range), [Some(Start), Some(End)]);
        let list = "Vertragsbeginn: 01.03.2026 Kündigungsfrist: 3 Monate Vertragsende: 28.02.2027";
        assert_eq!(dates(list), [Some(Start), Some(End)]);
    }

    #[test]
    fn a_date_with_similar_words_is_not_the_start_or_end() {
        for t in [
            "Der Vertrag endet nicht am 31. Dezember 2026.",
            "Der Vertrag endet nicht vor dem 31. Dezember 2026.",
            "Die Kündigungsfrist endet am 30. September 2026.",
            "Die Widerrufsfrist endet am 15. März 2026.",
            "Die Probezeit endet am 31. August 2026.",
            "Die Kündigung muss dem Vermieter bis zum 30. September 2026 zugehen.",
            "Kündigung drei Monate vor Ende: 30.09.2026",
            "Eine Kündigung ist zum Ende der Laufzeit am 31.12.2026 möglich.",
            "Zahlen Sie bis zum 15. März 2026.",
            "Ab dem 1. Januar 2027 beträgt der Beitrag 35 Euro.",
            "Der Vertrag kostet ab dem 1. Januar 2027 monatlich 35 Euro, der Preis steigt.",
            "Beginn / Ende: 01.03.2026",
            "Der Vertrag endet frühestens am 31. Dezember 2026.",
            "Vertragsende frühestens: 31.12.2026",
            "Der Vertrag würde am 31. Dezember 2026 enden.",
            "Der Vertrag beginnt voraussichtlich am 1. März 2026.",
            "Der Vertrag endet am 31. Dezember 2026, wenn er gekündigt wird.",
            "Falls Sie kündigen, endet der Vertrag am 31. Dezember 2026.",
            "Der Vorvertrag endet am 31. Dezember 2026.",
            "Das Geschäftsjahr endet am 31. Dezember 2026.",
            "Zum Beispiel endet der Vertrag am 31. Dezember 2026.",
            "Ende der Aktion: 31.03.2026",
        ] {
            let class = dates(t)[0];
            assert!(
                matches!(class, None | Some(DateClass::Other)),
                "{t}: {class:?}"
            );
        }
    }

    #[test]
    fn what_a_period_is() {
        use PeriodClass::*;
        use Unit::*;
        for (t, n, unit, class) in [
            ("Die Laufzeit beträgt 24 Monate.", 24, Months, Duration),
            ("Mindestlaufzeit: zwölf (12) Monate", 12, Months, Duration),
            ("eine 24-monatige Laufzeit", 24, Months, Duration),
            ("Wir geben drei Jahre Garantie.", 3, Years, Duration),
            ("eine dreijährige Garantie", 3, Years, Duration),
            (
                "Der Vertrag wird für die Dauer von zwei Jahren geschlossen.",
                2,
                Years,
                Duration,
            ),
            (
                "Die Kündigungsfrist beträgt drei Monate.",
                3,
                Months,
                Notice,
            ),
            (
                "Der Vertrag kann mit einer Frist von vier Wochen gekündigt werden.",
                4,
                Weeks,
                Notice,
            ),
            (
                "Sie können 3 Monate vor Ablauf der Laufzeit kündigen.",
                3,
                Months,
                Notice,
            ),
            ("Kündbar: 1 Monat zum Quartalsende", 1, Months, Notice),
            (
                "Er verlängert sich automatisch um weitere 12 Monate.",
                12,
                Months,
                Renewal,
            ),
            (
                "Der Vertrag wird stillschweigend um jeweils ein Jahr verlängert.",
                1,
                Years,
                Renewal,
            ),
        ] {
            assert_eq!(periods(t), [(n, unit, Some(class))], "{t}");
        }
        // Each side has its own, and other cases are none of the two.
        assert_eq!(
            periods(
                "Die Kündigungsfrist beträgt für den Mieter drei Monate, für den Vermieter sechs \
                 Monate, nach fünf Jahren neun Monate."
            )[..2],
            [(3, Months, Some(Notice)), (6, Months, Some(Other))]
        );
        assert_eq!(
            periods("Nach fünf Jahren beträgt die Kündigungsfrist sechs Monate."),
            [(5, Years, Some(Other)), (6, Months, None)]
        );
        // Both in one sentence, which is how most contracts say it.
        assert_eq!(
            periods(
                "Der Vertrag verlängert sich um jeweils zwölf Monate, wenn er nicht spätestens drei \
                 Monate vor Ablauf der Laufzeit gekündigt wird."
            ),
            [(12, Months, Some(Renewal)), (3, Months, Some(Notice))]
        );
        assert_eq!(
            periods(
                "Nach Ablauf der Mindestlaufzeit verlängert er sich um ein Jahr, sofern er nicht \
                 drei Monate vorher gekündigt wird."
            ),
            [(1, Years, Some(Renewal)), (3, Months, Some(Notice))]
        );
    }

    #[test]
    fn a_period_with_similar_words_is_not_confirmed() {
        for t in [
            "Der Vermieter kann mit einer Frist von drei Monaten kündigen.",
            "Wir können den Vertrag mit einer Frist von drei Monaten kündigen.",
            "Bei einer Preiserhöhung gilt ein Sonderkündigungsrecht mit einer Frist von vier Wochen.",
            "Die Widerrufsfrist beträgt 14 Tage.",
            "Nach Ablauf der Mindestlaufzeit beträgt die Kündigungsfrist einen Monat.",
            "Er läuft auf unbestimmte Zeit und ist dann jederzeit mit einer Frist von einem Monat kündbar.",
            "Wir zahlen innerhalb von 14 Tagen zurück.",
            "Das Probeabo läuft drei Monate.",
            "Die Laufzeit beträgt nicht 24 Monate.",
            "Die Laufzeit beträgt mindestens 24 Monate.",
            "Laufzeit wahlweise 24 Monate",
            "Die bisherige Laufzeit betrug 24 Monate.",
            "Er verlängert sich um höchstens 12 Monate.",
            "Die Kündigungsfrist des Vermieters beträgt drei Monate.",
            "Die Kündigungsfrist für den Anbieter beträgt drei Monate.",
            "Während der Probezeit beträgt die Kündigungsfrist zwei Wochen.",
            "Bei Umzug beträgt die Kündigungsfrist einen Monat.",
            "Änderungen kündigen wir sechs Wochen vorher an, angekündigt wird per Post.",
        ] {
            let found = periods(t);
            let class = found[0].2;
            assert!(
                matches!(class, None | Some(PeriodClass::Other)),
                "{t}: {class:?}"
            );
        }
        for t in [
            "eine Laufzeit von zwölf (10) Monaten",
            "eine Laufzeit von 1,5 Jahren",
            "eine Laufzeit von eineinhalb Jahren",
            "eine Laufzeit von sechs bis zwölf Monaten",
            "eine Laufzeit von einem halben Jahr",
            "Frist: 3 Werktage",
            "bis zum Ende eines Monats",
            "30 Euro im Monat",
        ] {
            assert_eq!(periods(t), [], "{t}");
        }
    }

    #[test]
    fn sentences_about_more_than_one_contract() {
        for t in [
            "Beide Verträge verlängern sich automatisch",
            "Jeder Vertrag verlängert sich um ein Jahr",
            "Die Kündigungsfrist der Mobilfunkverträge beträgt 30 Tage",
            "Für beide gilt eine Frist von 30 Tagen",
        ] {
            assert!(about_several(t), "{t}");
        }
        for t in [
            "Der Vertrag verlängert sich jedes Jahr",
            "Jede Partei kann den Vertrag kündigen",
            "Das Angebot gilt für alle Kunden",
        ] {
            assert!(!about_several(t), "{t}");
        }
    }

    #[test]
    fn renewal_wording() {
        for t in [
            "Der Vertrag verlängert sich automatisch",
            "verlängert er sich um ein Jahr, wenn er nicht gekündigt wird",
            "Er verlängert sich stillschweigend auf unbestimmte Zeit",
            "sofern nicht gekündigt wird, wird der Vertrag automatisch verlängert",
        ] {
            assert_eq!(auto_renews(t), Some(true), "{t}");
            assert!(!renewals(t).is_empty(), "{t}");
        }
        for t in [
            "Der Vertrag verlängert sich nicht",
            "Der Vertrag verlängert sich nicht automatisch",
            "Danach verlängert er sich nicht",
            "Eine automatische Verlängerung findet nicht statt",
            "Es gibt keine automatische Verlängerung",
            "Der Vertrag wird nicht verlängert",
        ] {
            assert_eq!(auto_renews(t), Some(false), "{t}");
            assert!(renewals(t).is_empty(), "{t}");
        }
        for t in [
            "Der Vertrag kann verlängert werden",
            "Eine Verlängerung ist nach Vereinbarung möglich",
            "Der Vertrag endet nach einem Jahr",
            "Der Vertrag verlängert sich nicht um ein Jahr, sondern um zwei",
            "Wenn er nicht verlängert wird, endet er",
        ] {
            assert_eq!(auto_renews(t), None, "{t}");
        }
        // Looser, because it only lowers a result.
        assert!(!renewals("Danach läuft er auf unbestimmte Zeit").is_empty());
    }

    #[test]
    fn anchor_wording() {
        for (t, a) in [
            ("drei Monate zum Ende der Laufzeit", Anchor::EndOfTerm),
            ("drei Monate zum Vertragsende", Anchor::EndOfTerm),
            (
                "vor Ablauf der jeweiligen Vertragslaufzeit",
                Anchor::EndOfTerm,
            ),
            ("drei Monate vor Ablauf gekündigt wird", Anchor::EndOfTerm),
            ("zum Ende des Versicherungsjahres", Anchor::EndOfTerm),
            ("vier Wochen zum Monatsende", Anchor::EndOfMonth),
            ("zum Ende eines Kalendermonats", Anchor::EndOfMonth),
            ("sechs Wochen zum Quartalsende", Anchor::EndOfQuarter),
            ("zum Ende eines Kalendervierteljahres", Anchor::EndOfQuarter),
            ("zum Jahresende", Anchor::EndOfYear),
            ("jederzeit mit einer Frist von einem Monat", Anchor::AnyTime),
        ] {
            assert_eq!(anchor(t), Some(a), "{t}");
        }
        for t in [
            "jederzeit zum Monatsende",
            "nach Ablauf der Laufzeit",
            "zum Ablauf des übernächsten Monats",
            "drei Monate",
        ] {
            assert_eq!(anchor(t), None, "{t}");
        }
        let for_notice = |t: &str| anchor_is_for_notice(t, &(0..t.len()));
        assert!(for_notice("Sie können jederzeit kündigen."));
        assert!(!for_notice("Die Miete ist zum Monatsende fällig."));
        assert!(!for_notice(
            "Die Miete ist zum Ende des Monats fällig, und Sie können mit einer Frist von 30 Tagen kündigen."
        ));
        assert!(for_notice(
            "Die Miete ist montags fällig, und Sie können den Mietvertrag zum Ende des Monats kündigen."
        ));
        assert!(!for_notice("Sie können jederzeit fristlos kündigen."));
    }

    #[test]
    fn what_a_length_is_counted_from() {
        let years = |n, from| Some((Period::new(n, Unit::Years), from));
        for (t, expected) in [
            (
                "Die Garantie gilt drei Jahre ab Kaufdatum.",
                years(3, DateClass::Purchase),
            ),
            (
                "Die Laufzeit beträgt 2 Jahre ab Vertragsbeginn.",
                years(2, DateClass::Start),
            ),
            ("Garantie: 2 Jahre ab Lieferung", None),
            ("Garantie: 2 Jahre ab Kauf oder Lieferung", None),
            ("Garantie: mindestens 2 Jahre ab Kaufdatum", None),
        ] {
            assert_eq!(length_from(t), expected, "{t}");
        }
        let since = |t: &str| analyze(t).periods[0].since.clone();
        assert_eq!(since("Laufzeit 24 Monate ab Vertragsbeginn"), Since::Start);
        for t in [
            "Laufzeit 24 Monate ab Freischaltung",
            "Ab Lieferung gilt eine Garantie von 2 Jahren",
            "Garantie: 2 Jahre. Die Garantie beginnt mit der Übergabe.",
        ] {
            assert_eq!(since(t), Since::SomethingElse, "{t}");
        }
    }

    #[test]
    fn a_full_stop_after_a_day_does_not_end_the_sentence() {
        let t = "Er endet zum 31. Dezember 2026 z. B. nicht. Neuer Satz.";
        let at = t.find("Dezember").unwrap();
        assert_eq!(
            &t[sentence(t, &(at..at + 3))],
            "Er endet zum 31. Dezember 2026 z. B. nicht"
        );
        // A year does.
        let t = "Beginn ist der 1.3.2026. Neuer Satz.";
        assert_eq!(&t[sentence(t, &(0..6))], "Beginn ist der 1.3.2026");
    }
}
