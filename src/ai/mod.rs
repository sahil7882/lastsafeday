//! Lets an AI read one document and report its facts. It has no tools, so text
//! in a document can't make it do anything else.

use anyhow::Result;

mod form;
pub mod key;
mod ollama;
mod online;
mod service;

pub use form::{Reading, parse};
pub use ollama::{Address, DEFAULT_MODEL, Ollama, PORT};
pub use online::Online;
pub use service::Service;

/// An AI that `scan` can use.
pub trait Reader {
    /// Reports the facts in a document's text.
    fn read(&self, document: &str) -> Result<Reading>;
    /// Copies the text in a photo, so that it can be read like any other text.
    fn copy(&self, photo: &[u8]) -> Result<String>;
}

/// Nothing can be read anymore, such as when a key is wrong. Reading ends then
/// and changes nothing. Any other error is about one document.
#[derive(Debug)]
pub struct Stop(pub String);

impl std::fmt::Display for Stop {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Stop {}

/// Only for tests: a server on this computer that stands in for an online
/// service. Any other address is ignored, so nothing can lead documents away.
fn stand_in() -> Option<String> {
    let port = std::env::var("LASTSAFEDAY_TEST_PORT").ok()?;
    let port: u16 = port.parse().ok()?;
    Some(format!("http://127.0.0.1:{port}"))
}

const INSTRUCTIONS: &str = include_str!("instructions.md");

const COPY: &str = "Copy all the text in this picture exactly as it is written, line by line. Write only the \
text. Don't correct, translate, explain or leave out anything. If you can't read a word, write [unreadable].";
