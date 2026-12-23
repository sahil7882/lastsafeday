//! Gets text out of PDF, Word and text files. Photos are only recognised.

use std::path::{Component, Path};

const MAX_BYTES: u64 = 50 * 1024 * 1024;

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
}

impl Source {
    pub fn unreadable(why: &str) -> Self {
        Self {
            content: Content::Unreadable(why.into()),
            paged: false,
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
                format!("{}\n{}\n\n", heading(page), text.trim())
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
    };
    match extension.as_str() {
        "pdf" => Source {
            content: guarded(|| pdf(&real)),
            paged: true,
        },
        "docx" => single(guarded(|| {
            let file = std::fs::File::open(&real).map_err(|e| e.to_string())?;
            crate::docx::text(std::io::BufReader::new(file)).map(|t| Content::Text(vec![t]))
        })),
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

fn pdf(path: &Path) -> Result<Content, String> {
    let doc = pdf_oxide::PdfDocument::open(path).map_err(|e| e.to_string())?;
    let count = doc.page_count().map_err(|e| e.to_string())?;
    let pages = (0..count)
        .map(|i| {
            doc.extract_text(i)
                .map_err(|e| format!("page {}: {e}", i + 1))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let has_text = pages.iter().any(|p| p.chars().any(char::is_alphanumeric));
    Ok(if has_text {
        Content::Text(pages)
    } else {
        Content::Scan
    })
}
