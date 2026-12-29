//! Reads documents with Claude, on Anthropic's servers. The documents leave this
//! computer, so nothing here may run before the user has agreed to that.

use super::form::{Reading, parse, schema};
use super::{COPY, INSTRUCTIONS, Reader, Stop, key, stand_in};
use anyhow::{Context, Result, anyhow, bail};
use base64::{Engine, prelude::BASE64_STANDARD};
use rig_core::completion::CompletionRequest;
use rig_core::completion::message::{
    DocumentSourceKind, Image, ImageMediaType, Message, StopReason, UserContent,
};
use rig_core::completion::options::{Effort, Reasoning};
use rig_core::error::ErrorReport;
use rig_core::providers::anthropic::AnthropicConfig;
use rig_reqwest::{ReqwestClient, reqwest};
use schemars::Schema;
use serde_json::Value;
use std::time::Duration;

/// The first one is used unless the user chooses another.
pub const MODELS: [(&str, &str); 3] = [
    ("claude-sonnet-5-6", "Claude Sonnet 5.6"),
    ("claude-opus-5-6", "Claude Opus 5.6"),
    ("claude-haiku-5-5", "Claude Haiku 5.5"),
];

const TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// Its thinking counts, too.
const MAX_REPLY: u64 = 16_000;
/// How long to wait before it is asked again, if the service is busy.
const WAITS: [u64; 3] = [2, 10, 30];

#[derive(Debug)]
pub struct Claude {
    client: reqwest::Client,
    config: AnthropicConfig,
    model: String,
    runtime: tokio::runtime::Runtime,
}

impl Claude {
    /// Checks the key before any document is sent. That costs nothing.
    pub fn connect(model: &str) -> Result<Self> {
        let key = key::get().context("There is no API key for Claude")?;
        Self::with_key(model, &key)
    }

    pub fn with_key(model: &str, key: &str) -> Result<Self> {
        // A redirect could send documents somewhere else.
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(TIMEOUT);
        let mut config = AnthropicConfig::new(key);
        let client = if let Some(address) = stand_in() {
            config = config.with_base_url(address);
            client.no_proxy()
        } else {
            client.https_only(true)
        };
        let claude = Self {
            client: client.build()?,
            config,
            model: model.to_string(),
            runtime: tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?,
        };
        let service = claude
            .config
            .clone()
            .connect(ReqwestClient::from(claude.client.clone()));
        claude
            .runtime
            .block_on(async { service.verify().await })
            .map_err(|e| explain(&e.report()))?;
        Ok(claude)
    }

    fn ask(&self, request: CompletionRequest) -> Result<String> {
        let model = self
            .config
            .clone()
            .connect(ReqwestClient::from(self.client.clone()))
            .completion(&self.model);
        let request = request
            .max_tokens(MAX_REPLY)
            .reasoning(Reasoning::Effort(Effort::Medium));
        let mut waits = WAITS.iter();
        let reply = loop {
            let reply = self
                .runtime
                .block_on(async { model.call(request.clone()).await });
            match reply {
                Ok(reply) => break reply,
                Err(e) => {
                    let report = e.report();
                    match waits.next() {
                        Some(wait) if report.retryable => {
                            // A stand-in needs no rest.
                            let wait = if stand_in().is_some() { 0 } else { *wait };
                            std::thread::sleep(Duration::from_secs(wait));
                        }
                        _ => return Err(explain(&report)),
                    }
                }
            }
        };
        match reply.stop() {
            StopReason::Stop => {}
            StopReason::Length => bail!("its reply was too long"),
            StopReason::Error(_) => bail!("Claude didn't answer for this document"),
            other => bail!("it stopped early ({other:?})"),
        }
        Ok(reply.text())
    }
}

impl Reader for Claude {
    fn read(&self, document: &str) -> Result<Reading> {
        let request = CompletionRequest::new(format!("The document:\n\n{document}"))
            .preamble(INSTRUCTIONS)
            .output_schema(allowed_schema());
        parse(&self.ask(request)?)
    }

    fn copy(&self, photo: &[u8]) -> Result<String> {
        let kind = match photo {
            [0xff, 0xd8, ..] => ImageMediaType::JPEG,
            [0x89, b'P', b'N', b'G', ..] => ImageMediaType::PNG,
            [b'G', b'I', b'F', ..] => ImageMediaType::GIF,
            [
                b'R',
                b'I',
                b'F',
                b'F',
                _,
                _,
                _,
                _,
                b'W',
                b'E',
                b'B',
                b'P',
                ..,
            ] => ImageMediaType::WEBP,
            _ => bail!("this kind of picture can't be sent"),
        };
        let photo = UserContent::Image(Image {
            data: DocumentSourceKind::Base64(BASE64_STANDARD.encode(photo)),
            media_type: Some(kind),
            detail: None,
            native: None,
        });
        let message = Message::User {
            content: vec![photo, UserContent::text(COPY)],
        };
        self.ask(CompletionRequest::new(message))
    }
}

/// Claude's API answers with an error to limits for lists and numbers. They are only
/// needed by small models. `parse` checks the reply in any case.
fn allowed_schema() -> Schema {
    fn clean(schema: &mut Value) {
        let Some(schema) = schema.as_object_mut() else {
            return;
        };
        for limit in ["maxItems", "minimum", "maximum", "format", "$schema"] {
            schema.remove(limit);
        }
        for (keyword, value) in schema {
            match (keyword.as_str(), value) {
                // The keys in here are names of fields, not keywords.
                ("properties", Value::Object(fields)) => fields.values_mut().for_each(clean),
                (_, Value::Array(all)) => all.iter_mut().for_each(clean),
                (_, one) => clean(one),
            }
        }
    }
    let mut value = schema().to_value();
    clean(&mut value);
    value.try_into().unwrap_or_else(|_| schema())
}

/// Says what went wrong without the reply itself, which could repeat the
/// document or the key. What isn't about one document stops everything.
fn explain(e: &ErrorReport) -> anyhow::Error {
    let stop = |why: &str| anyhow!(Stop(why.into()));
    // The status for an empty account has changed before.
    let money = e.message.to_lowercase().contains("credit balance");
    match e.http_status {
        _ if money => stop("Your Anthropic account has no credit left"),
        Some(401) => stop("Anthropic doesn't accept the API key"),
        Some(402) => stop("Anthropic reports a problem with the payment for this key"),
        Some(403) => stop("The API key isn't allowed to do this"),
        Some(404) => stop("The API key can't use this model"),
        Some(429) => stop("Anthropic's limit for this key is reached. Try again later"),
        Some(500..) => stop("Claude isn't available at the moment. Try again later"),
        Some(413) => anyhow!("it is too large for Claude"),
        Some(status) => anyhow!("Claude can't read this document (error {status})"),
        None => stop("Anthropic can't be reached. Check the internet connection"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rig_core::error::ErrorKind;

    #[test]
    fn only_problems_with_one_document_let_the_others_go_on() {
        let error = |status, text: &str| {
            let report = ErrorReport::new(ErrorKind::ProviderResponse, text);
            explain(&report.with_http_status(status))
        };
        for status in [401, 402, 403, 404, 429, 500, 529] {
            assert!(error(status, "secret").is::<Stop>(), "{status}");
        }
        assert!(error(400, "Your credit balance is too low").is::<Stop>());
        for status in [400, 413] {
            let e = error(status, "secret");
            assert!(!e.is::<Stop>() && !e.to_string().contains("secret"));
        }
        assert!(explain(&ErrorReport::new(ErrorKind::Http, "x")).is::<Stop>());
    }
}
