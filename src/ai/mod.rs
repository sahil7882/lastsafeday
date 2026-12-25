//! Lets an AI read one document and report its facts. It has no tools, so text
//! in a document can't make it do anything else.

mod form;
mod ollama;

pub use form::{Reading, parse};
pub use ollama::{DEFAULT_MODEL, Ollama};

const INSTRUCTIONS: &str = include_str!("instructions.md");
