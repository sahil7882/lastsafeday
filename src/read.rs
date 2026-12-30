//! Gets text out of PDF, Word and text files, and pictures out of scanned PDFs.

use pdf_oxide::content::{Operator, parse_content_stream};
use std::path::{Component, Path};

const MAX_BYTES: u64 = 50 * 1024 * 1024;
/// A model needs some seconds for each scanned page.
const MAX_SCANNED_PAGES: usize = 30;
/// More pieces than this aren't pages from a scanner.
const MAX_PIECES: usize = 4;
/// Smaller pictures are lines, stamps or logos.
const MIN_WIDTH: u32 = 300;
const MIN_HEIGHT: u32 = 50;
const MAX_PIXELS: u64 = 100_000_000;
/// A scanned page can have a little real text, such as a scanning app's name.
const LITTLE_TEXT: usize = 200;

#[derive(Debug, Clone)]
pub enum Content {
    /// One entry per PDF page, or a single entry for other files.
    Text(Vec<String>),
    Photo,
    /// A PDF with no text in it.
    Scan,
    Unreadable(String),
}

#[derive(Debug, Clone)]
pub struct Source {
    pub content: Content,
    /// True only for PDFs, the only format with reliable page numbers.
    pub paged: bool,
    /// The pages of a PDF, from 0, that are pictures. Their text is missing in `content`.
    pub scanned: Vec<usize>,
    /// The pages, from 0, whose text may differ from what a person sees there, such as
    /// the text that a scanner adds behind its picture. A Word file with hidden text has 0.
    pub unsure: Vec<usize>,
}

impl Source {
    pub fn unreadable(why: &str) -> Self {
        Self {
            content: Content::Unreadable(why.into()),
            paged: false,
            scanned: vec![],
            unsure: vec![],
        }
    }
}

/// The text with a heading for each file and PDF page. Control characters are
/// left out, because document text must not be able to control the terminal.
pub fn printable(name: &str, source: &Source) -> String {
    let heading = |page: Option<usize>| match page {
        Some(p) => format!("=== {name}, page {p} ==="),
        None => format!("=== {name} ==="),
    };
    let note = |text: &str| format!("{}\n({text})\n\n", heading(None));
    let text = match &source.content {
        Content::Text(pages) => pages
            .iter()
            .enumerate()
            .map(|(i, text)| {
                let page = source.paged.then_some(i + 1);
                let picture = if source.scanned.contains(&i) {
                    "\n(This page is a picture, so its text is missing here.)"
                } else {
                    ""
                };
                format!("{}\n{}{picture}\n\n", heading(page), text.trim())
            })
            .collect(),
        Content::Photo => note("This is a photo, so it has no text to print."),
        Content::Scan => note("This is a scan, so it has no text to print."),
        Content::Unreadable(why) => note(&format!("The program couldn't read this file: {why}")),
    };
    text.chars()
        .filter(|c| matches!(c, '\n' | '\t') || !c.is_control())
        .collect()
}

/// Reads `file` inside `folder`. Names that point outside the folder are
/// refused, because the names come from an AI that read untrusted documents.
pub fn read(folder: &Path, file: &str) -> Source {
    let bad = Source::unreadable;
    let relative = Path::new(file);
    if file.is_empty()
        || !relative
            .components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
    {
        return bad("it isn't inside the folder");
    }
    let path = folder.join(relative);
    let (Ok(real), Ok(root)) = (path.canonicalize(), folder.canonicalize()) else {
        return bad("file not found");
    };
    if !real.starts_with(&root) {
        return bad("it isn't inside the folder");
    }
    match std::fs::metadata(&real) {
        Ok(m) if m.len() > MAX_BYTES => return bad("it is larger than 50 MB"),
        Ok(_) => {}
        Err(e) => return bad(&e.to_string()),
    }
    let extension = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let single = |content| Source {
        content,
        paged: false,
        scanned: vec![],
        unsure: vec![],
    };
    match extension.as_str() {
        "pdf" => {
            let (mut scanned, mut unsure) = (vec![], vec![]);
            Source {
                content: guarded(|| pdf(&real, &mut scanned, &mut unsure)),
                paged: true,
                scanned,
                unsure,
            }
        }
        "docx" => {
            let mut hidden = false;
            let content = guarded(|| {
                let file = std::fs::File::open(&real).map_err(|e| e.to_string())?;
                let word = crate::docx::read(std::io::BufReader::new(file))?;
                hidden = word.hidden;
                Ok(Content::Text(vec![word.text]))
            });
            Source {
                unsure: if hidden { vec![0] } else { vec![] },
                ..single(content)
            }
        }
        "txt" | "md" => single(match std::fs::read(&real) {
            Ok(b) => String::from_utf8(b).map_or_else(
                |_| Content::Unreadable("it isn't UTF-8 text".into()),
                |s| Content::Text(vec![s]),
            ),
            Err(e) => Content::Unreadable(e.to_string()),
        }),
        "jpg" | "jpeg" | "png" | "webp" | "gif" | "heic" => single(Content::Photo),
        _ => bad("this file type isn't supported"),
    }
}

/// A damaged file can make a parser panic. That must not stop the other files.
fn guarded(f: impl FnOnce() -> Result<Content, String>) -> Content {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f))
        .unwrap_or_else(|_| Err("the file seems to be damaged".into()))
        .unwrap_or_else(Content::Unreadable)
}

fn pdf(path: &Path, scanned: &mut Vec<usize>, unsure: &mut Vec<usize>) -> Result<Content, String> {
    let doc = pdf_oxide::PdfDocument::open(path).map_err(|e| e.to_string())?;
    let count = doc.page_count().map_err(|e| e.to_string())?;
    let pages = (0..count)
        .map(|i| {
            doc.extract_text(i)
                .map_err(|e| format!("page {}: {e}", i + 1))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let letters = |p: &String| p.chars().filter(|c| c.is_alphanumeric()).count();
    for (i, page) in pages.iter().enumerate() {
        let picture = is_picture(&doc, i);
        if picture && letters(page) < LITTLE_TEXT {
            scanned.push(i);
        } else if picture || has_invisible_text(&doc, i) {
            unsure.push(i);
        }
    }
    let mut others = (0..count).filter(|i| !scanned.contains(i));
    Ok(if others.any(|i| letters(&pages[i]) > 0) {
        Content::Text(pages)
    } else {
        *scanned = (0..count).collect();
        Content::Scan
    })
}

/// Whether pictures cover at least half of the page. If that isn't clear, the
/// page counts as a picture, so that nobody relies on its text.
fn is_picture(doc: &pdf_oxide::PdfDocument, page: usize) -> bool {
    let Ok(images) = doc.extract_images(page) else {
        return true;
    };
    let Ok((x0, y0, x1, y1)) = doc.get_page_media_box(page) else {
        return !images.is_empty();
    };
    let all = ((x1 - x0) * (y1 - y0)).abs();
    let covered: f32 = images
        .iter()
        .map(|i| i.bbox().map_or(all, |b| (b.width * b.height).abs()))
        .sum();
    !images.is_empty() && covered * 2.0 >= all
}

/// Scanners add what they recognized as invisible text. Nobody who looks at the
/// page can see that a digit in it is wrong.
fn has_invisible_text(doc: &pdf_oxide::PdfDocument, page: usize) -> bool {
    const INVISIBLE: [u8; 2] = [3, 7];
    let Ok(operators) = doc
        .get_page_content_data(page)
        .and_then(|data| parse_content_stream(&data))
    else {
        return true;
    };
    let mut mode = 0;
    let mut saved = Vec::new();
    for o in operators {
        match o {
            Operator::SaveState => saved.push(mode),
            Operator::RestoreState => mode = saved.pop().unwrap_or(mode),
            Operator::Tr { render } => mode = render,
            Operator::Tj { .. }
            | Operator::TJ { .. }
            | Operator::Quote { .. }
            | Operator::DoubleQuote { .. }
                if INVISIBLE.contains(&mode) =>
            {
                return true;
            }
            _ => {}
        }
    }
    false
}

/// The pictures on these pages of a PDF, as PNG files. An empty page has none.
pub fn page_pictures(path: &Path, pages: &[usize]) -> Result<Vec<Vec<Vec<u8>>>, String> {
    let read = || {
        let doc = pdf_oxide::PdfDocument::open(path).map_err(|e| e.to_string())?;
        if pages.len() > MAX_SCANNED_PAGES {
            return Err(format!(
                "it has more than {MAX_SCANNED_PAGES} scanned pages"
            ));
        }
        pages
            .iter()
            .map(|i| pictures(&doc, *i).map_err(|e| format!("page {}: {e}", i + 1)))
            .collect()
    };
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(read))
        .unwrap_or_else(|_| Err("the file seems to be damaged".into()))
}

fn pictures(doc: &pdf_oxide::PdfDocument, page: usize) -> Result<Vec<Vec<u8>>, String> {
    let mut images = doc.extract_images(page).map_err(|e| e.to_string())?;
    let some = !images.is_empty();
    images.retain(|i| i.width() >= MIN_WIDTH && i.height() >= MIN_HEIGHT);
    if some && images.is_empty() || images.len() > MAX_PIECES {
        return Err("it isn't one picture".into());
    }
    if images
        .iter()
        .any(|i| u64::from(i.width()) * u64::from(i.height()) > MAX_PIXELS)
    {
        return Err("the picture is too large".into());
    }
    images
        .iter()
        .map(|i| i.to_png_bytes().map_err(|e| e.to_string()))
        .collect()
}
