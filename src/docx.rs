//! Text from Word files: paragraphs, tables and notes, without deleted text.

use quick_xml::Reader;
use quick_xml::events::Event;
use std::io::{Read, Seek};

/// Stops a small file from unpacking into something huge.
const MAX_XML: u64 = 50 * 1024 * 1024;

pub fn text(file: impl Read + Seek) -> Result<String, String> {
    let mut zip = zip::ZipArchive::new(file).map_err(|_| "it isn't a Word document".to_string())?;
    let mut out = String::new();
    for (name, required) in [
        ("word/document.xml", true),
        ("word/footnotes.xml", false),
        ("word/endnotes.xml", false),
    ] {
        let part = match zip.by_name(name) {
            Ok(part) => part,
            Err(_) if required => return Err("it isn't a Word document".into()),
            Err(_) => continue,
        };
        let mut xml = String::new();
        part.take(MAX_XML + 1)
            .read_to_string(&mut xml)
            .map_err(|e| e.to_string())?;
        if xml.len() as u64 > MAX_XML {
            return Err("it is too large".into());
        }
        paragraphs(&xml, &mut out)?;
    }
    Ok(out)
}

/// A blank line ends each paragraph and table row. Cells in a row share a line.
fn paragraphs(xml: &str, out: &mut String) -> Result<(), String> {
    let mut reader = Reader::from_str(xml);
    let (mut in_text, mut removed, mut cells) = (false, 0, 0);
    loop {
        match reader.read_event().map_err(|e| e.to_string())? {
            Event::Eof => return Ok(()),
            Event::Start(e) => match e.local_name().as_ref() {
                "t" => in_text = true,
                // Tracked changes: text deleted or moved away from here.
                "del" | "moveFrom" => removed += 1,
                "tc" => cells += 1,
                _ => {}
            },
            Event::Empty(e) if matches!(e.local_name().as_ref(), "tab" | "br" | "cr") => {
                out.push(' ')
            }
            Event::Empty(e) if e.local_name().as_ref() == "noBreakHyphen" => out.push('-'),
            Event::End(e) => match e.local_name().as_ref() {
                "t" => in_text = false,
                "del" | "moveFrom" => removed -= 1,
                "tc" => {
                    cells -= 1;
                    out.push(' ');
                }
                "p" => out.push_str(if cells > 0 { " " } else { "\n\n" }),
                "tr" if cells == 0 => out.push_str("\n\n"),
                _ => {}
            },
            Event::Text(t) if in_text && removed == 0 => {
                out.push_str(&t);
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
                out.extend(known);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(body: &str) -> String {
        let mut out = String::new();
        paragraphs(
            &format!(r#"<w:document xmlns:w="w"><w:body>{body}</w:body></w:document>"#),
            &mut out,
        )
        .unwrap();
        out.trim().to_string()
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
