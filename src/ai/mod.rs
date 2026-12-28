//! Lets an AI read one document and report its facts. It has no tools, so text
//! in a document can't make it do anything else.

use anyhow::Result;

mod form;
mod ollama;

pub use form::{Reading, parse};
pub use ollama::{DEFAULT_MODEL, Ollama, PORT};

/// An AI that `scan` can use.
pub trait Reader {
    /// Reports the facts in a document's text.
    fn read(&self, document: &str) -> Result<Reading>;
    /// Copies the text in a photo, so that it can be read like any other text.
    fn copy(&self, photo: &[u8]) -> Result<String>;
}

const INSTRUCTIONS: &str = include_str!("instructions.md");
