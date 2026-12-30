//! Text from Word files: paragraphs, tables, notes, headers and footers, without deleted
//! text. Says if some of it is hidden.

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use std::collections::HashMap;
use std::io::{Read, Seek};

/// Stops a small file from unpacking into something huge.
const MAX_XML: u64 = 50 * 1024 * 1024;

#[derive(Debug)]
pub struct Word {
    pub text: String,
    /// Some of the text is hidden, so people don't see it in Word.
    pub hidden: bool,
}

pub fn read(file: impl Read + Seek) -> Result<Word, String> {
    let mut zip = zip::ZipArchive::new(file).map_err(|_| "it isn't a Word document".to_string())?;
    let mut open = |name: &str| part(&mut zip, name);
    let styles = Styles::new(&open("word/styles.xml")?.unwrap_or_default())?;
    let mut found = Found::default();
    let document = open("word/document.xml")?.ok_or("it isn't a Word document")?;
    paragraphs(&document, &styles, &mut found)?;
    for name in ["word/footnotes.xml", "word/endnotes.xml"] {
        if let Some(xml) = open(name)? {
            paragraphs(&xml, &styles, &mut found)?;
        }
    }
    let mut references = std::mem::take(&mut found.references);
    references.sort();
    references.dedup();
    if !references.is_empty() {
        let files = targets(&open("word/_rels/document.xml.rels")?.unwrap_or_default())?;
        let even = has_even_pages(&open("word/settings.xml")?.unwrap_or_default())?;
        for (id, kind) in references {
            // Word keeps the ones for the first and for even pages when they are turned off.
            let shown = match kind.as_str() {
                "first" => found.first_page,
                "even" => even,
                _ => true,
            };
            if shown {
                let xml = files.get(&id).map(|name| open(name)).transpose()?.flatten();
                let xml = xml.ok_or("a header or footer is missing in it")?;
                paragraphs(&xml, &styles, &mut found)?;
            }
        }
    }
    Ok(Word {
        text: found.text,
        hidden: found.hidden,
    })
}

/// A file inside the Word file, or None if there is none with this name.
fn part<R: Read + Seek>(
    zip: &mut zip::ZipArchive<R>,
    name: &str,
) -> Result<Option<String>, String> {
    let Ok(part) = zip.by_name(name) else {
        return Ok(None);
    };
    let mut xml = String::new();
    part.take(MAX_XML + 1)
        .read_to_string(&mut xml)
        .map_err(|e| e.to_string())?;
    if xml.len() as u64 > MAX_XML {
        return Err("it is too large".into());
    }
    Ok(Some(xml))
}

fn attribute(e: &BytesStart<'_>, name: &str) -> Option<String> {
    let mut all = e.attributes().flatten();
    let found = all.find(|a| a.key.local_name().as_ref() == name)?;
    Some(found.value.into_owned())
}

/// Whether a setting is on. Without a value it is.
fn is_on(e: &BytesStart<'_>) -> bool {
    !attribute(e, "val").is_some_and(|v| matches!(v.as_str(), "0" | "false" | "off"))
}

/// Whether the innermost open elements are these.
fn inside(path: &[String], names: &[&str]) -> bool {
    path.len() >= names.len() && path[path.len() - names.len()..].iter().eq(names)
}

/// Calls `see` for each element, with the names of those around it.
fn elements(xml: &str, mut see: impl FnMut(&BytesStart<'_>, &[String])) -> Result<(), String> {
    let mut reader = Reader::from_str(xml);
    let mut path = Vec::new();
    loop {
        match reader.read_event().map_err(|e| e.to_string())? {
            Event::Eof => return Ok(()),
            Event::Empty(e) => see(&e, &path),
            Event::Start(e) => {
                see(&e, &path);
                path.push(e.local_name().as_ref().to_string());
            }
            Event::End(_) => {
                path.pop();
            }
            _ => {}
        }
    }
}

/// The files with headers and footers, by the id that the document uses for them.
fn targets(xml: &str) -> Result<HashMap<String, String>, String> {
    let mut found = HashMap::new();
    elements(xml, |e, _| {
        let kind = attribute(e, "Type").unwrap_or_default();
        if (kind.ends_with("/header") || kind.ends_with("/footer"))
            && let (Some(id), Some(target)) = (attribute(e, "Id"), attribute(e, "Target"))
        {
            let name = match target.strip_prefix('/') {
                Some(whole) => whole.to_string(),
                None => format!("word/{target}"),
            };
            found.insert(id, name);
        }
    })?;
    Ok(found)
}

fn has_even_pages(xml: &str) -> Result<bool, String> {
    let mut even = false;
    elements(xml, |e, _| {
        if e.local_name().as_ref() == "evenAndOddHeaders" {
            even = is_on(e);
        }
    })?;
    Ok(even)
}

/// What the styles say about hidden text.
#[derive(Default)]
struct Styles {
    all: HashMap<String, Style>,
    /// For paragraphs that name no style.
    usual: Option<String>,
    hidden: bool,
}

#[derive(Default)]
struct Style {
    based_on: Option<String>,
    hidden: Option<bool>,
}

impl Styles {
    fn new(xml: &str) -> Result<Self, String> {
        let mut styles = Self::default();
        let mut id = String::new();
        elements(xml, |e, path| match e.local_name().as_ref() {
            "style" => {
                id = attribute(e, "styleId").unwrap_or_default();
                let usual = attribute(e, "default").is_some_and(|v| v == "1" || v == "true");
                if usual && attribute(e, "type").is_some_and(|t| t == "paragraph") {
                    styles.usual = Some(id.clone());
                }
                styles.all.insert(id.clone(), Style::default());
            }
            "basedOn" if inside(path, &["style"]) => {
                styles.all.entry(id.clone()).or_default().based_on = attribute(e, "val");
            }
            "vanish" if inside(path, &["style", "rPr"]) => {
                styles.all.entry(id.clone()).or_default().hidden = Some(is_on(e));
            }
            "vanish" if inside(path, &["rPrDefault", "rPr"]) => styles.hidden = is_on(e),
            _ => {}
        })?;
        Ok(styles)
    }

    fn hides(&self, id: Option<&String>) -> Option<bool> {
        /// Styles in a damaged file can be based on each other.
        const MAX_DEPTH: usize = 20;
        let first = self.all.get(id?);
        let mut line = std::iter::successors(first, |s| self.all.get(s.based_on.as_ref()?));
        line.by_ref().take(MAX_DEPTH).find_map(|s| s.hidden)
    }
}

#[derive(Default)]
struct Found {
    text: String,
    hidden: bool,
    /// The id of each header and footer, and the pages it is for.
    references: Vec<(String, String)>,
    /// The first page has its own header and footer.
    first_page: bool,
}

/// How a piece of text looks.
#[derive(Default)]
struct Run {
    hidden: Option<bool>,
    style: Option<String>,
}

/// Where the reader is. Text boxes have paragraphs inside a paragraph.
#[derive(Default)]
struct Place {
    path: Vec<String>,
    runs: Vec<Run>,
    paragraphs: Vec<Option<String>>,
    /// Whether each open table row is hidden.
    rows: Vec<bool>,
}

impl Place {
    fn hidden(&self, styles: &Styles) -> bool {
        let run = self.runs.last();
        let own = run.and_then(|r| r.hidden.or(styles.hides(r.style.as_ref())));
        let paragraph = self.paragraphs.last().and_then(Option::as_ref);
        self.rows.contains(&true)
            || own
                .or_else(|| styles.hides(paragraph.or(styles.usual.as_ref())))
                .unwrap_or(styles.hidden)
    }

    /// Notes what an element says about the text around it or about the pages.
    fn see(&mut self, e: &BytesStart<'_>, out: &mut Found) {
        let path = &self.path;
        // What was there before a tracked change has the same names, but another parent.
        match e.local_name().as_ref() {
            "vanish" if inside(path, &["r", "rPr"]) => {
                if let Some(run) = self.runs.last_mut() {
                    run.hidden = Some(is_on(e));
                }
            }
            "rStyle" if inside(path, &["r", "rPr"]) => {
                if let Some(run) = self.runs.last_mut() {
                    run.style = attribute(e, "val");
                }
            }
            "pStyle" if inside(path, &["p", "pPr"]) => {
                if let Some(paragraph) = self.paragraphs.last_mut() {
                    *paragraph = attribute(e, "val");
                }
            }
            "hidden" if inside(path, &["tr", "trPr"]) => {
                if let Some(row) = self.rows.last_mut() {
                    *row = is_on(e);
                }
            }
            "headerReference" | "footerReference" => {
                if let Some(id) = attribute(e, "id") {
                    let kind = attribute(e, "type").unwrap_or_default();
                    out.references.push((id, kind));
                }
            }
            "titlePg" if !inside(path, &["sectPrChange", "sectPr"]) => {
                out.first_page |= is_on(e);
            }
            _ => {}
        }
    }
}

/// A blank line ends each paragraph and table row. Cells in a row share a line.
fn paragraphs(xml: &str, styles: &Styles, out: &mut Found) -> Result<(), String> {
    let mut reader = Reader::from_str(xml);
    let (mut in_text, mut removed, mut cells) = (false, 0, 0);
    let mut place = Place::default();
    loop {
        match reader.read_event().map_err(|e| e.to_string())? {
            Event::Eof => return Ok(()),
            Event::Start(e) => {
                place.see(&e, out);
                match e.local_name().as_ref() {
                    "t" => in_text = true,
                    // Tracked changes: text deleted or moved away from here.
                    "del" | "moveFrom" => removed += 1,
                    "tc" => cells += 1,
                    "r" => place.runs.push(Run::default()),
                    "p" => place.paragraphs.push(None),
                    "tr" => place.rows.push(false),
                    _ => {}
                }
                place.path.push(e.local_name().as_ref().to_string());
            }
            Event::Empty(e) => match e.local_name().as_ref() {
                "tab" | "br" | "cr" => out.text.push(' '),
                "noBreakHyphen" => out.text.push('-'),
                _ => place.see(&e, out),
            },
            Event::End(e) => {
                place.path.pop();
                match e.local_name().as_ref() {
                    "t" => in_text = false,
                    "del" | "moveFrom" => removed -= 1,
                    "tc" => {
                        cells -= 1;
                        out.text.push(' ');
                    }
                    "r" => {
                        place.runs.pop();
                    }
                    "p" => {
                        place.paragraphs.pop();
                        out.text.push_str(if cells > 0 { " " } else { "\n\n" });
                    }
                    "tr" => {
                        place.rows.pop();
                        if cells == 0 {
                            out.text.push_str("\n\n");
                        }
                    }
                    _ => {}
                }
            }
            Event::Text(t) if in_text && removed == 0 => {
                out.hidden |= !t.trim().is_empty() && place.hidden(styles);
                out.text.push_str(&t);
            }
            Event::GeneralRef(r) if in_text && removed == 0 => {
                let known = match r.as_ref() {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    _ => r.resolve_char_ref().map_err(|e| e.to_string())?,
                };
                out.hidden |= place.hidden(styles);
                out.text.extend(known);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(body: &str) -> String {
        let mut out = Found::default();
        let xml = format!(r#"<w:document xmlns:w="w"><w:body>{body}</w:body></w:document>"#);
        paragraphs(&xml, &Styles::default(), &mut out).unwrap();
        out.text.trim().to_string()
    }

    #[test]
    fn keeps_spaces_between_runs() {
        let runs = r#"<w:p><w:r><w:t xml:space="preserve">14 May </w:t></w:r><w:r><w:t>2025 &amp; on</w:t></w:r></w:p>"#;
        assert_eq!(read(runs), "14 May 2025 & on");
    }

    #[test]
    fn skips_deleted_and_moved_text() {
        let body = "<w:p><w:r><w:t>ends on </w:t></w:r><w:del><w:r><w:delText>1 May 2025</w:delText></w:r></w:del>\
                    <w:moveFrom><w:r><w:t>gone</w:t></w:r></w:moveFrom><w:ins><w:r><w:t>2 May 2026</w:t></w:r></w:ins></w:p>";
        assert_eq!(read(body), "ends on 2 May 2026");
    }

    #[test]
    fn table_rows_stay_together() {
        let cell = |t: &str| format!("<w:tc><w:p><w:r><w:t>{t}</w:t></w:r></w:p></w:tc>");
        let body = format!(
            "<w:tbl><w:tr>{}{}</w:tr><w:tr>{}</w:tr></w:tbl>",
            cell("Expires"),
            cell("2 May 2026"),
            cell("x")
        );
        let text = read(&body);
        let rows: Vec<Vec<&str>> = text
            .split("\n\n")
            .map(|r| r.split_whitespace().collect())
            .collect();
        assert_eq!(rows, [vec!["Expires", "2", "May", "2026"], vec!["x"]]);
    }
}
