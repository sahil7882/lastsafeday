//! Reads documents with an online service. The documents leave this computer, so
//! nothing here may run before the user has agreed to that.

use super::form::{Reading, parse, schema};
use super::{COPY, INSTRUCTIONS, Reader, Service, Stop, key, stand_in};
use anyhow::{Context, Result, anyhow, bail};
use base64::{Engine, prelude::BASE64_STANDARD};
use rig_core::completion::CompletionRequest;
use rig_core::completion::message::{
    DocumentSourceKind, Image, ImageMediaType, Message, StopReason, UserContent,
};
use rig_core::completion::options::{Effort, Reasoning};
use rig_core::error::{ErrorKind, ErrorReport};
use rig_core::providers::anthropic::AnthropicConfig;
use rig_core::providers::gemini::GeminiConfig;
use rig_core::providers::openai::{OpenAIConfig, extension::OpenAiOptions};
use rig_reqwest::{ReqwestClient, reqwest};
use schemars::Schema;
use serde_json::Value;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// Its thinking counts, too.
const MAX_REPLY: u64 = 16_000;
/// How long to wait before it is asked again, if the service is busy.
const WAITS: [u64; 3] = [2, 10, 30];

#[derive(Debug)]
pub struct Online {
    service: Service,
    account: Account,
    client: reqwest::Client,
    model: String,
    runtime: tokio::runtime::Runtime,
}

#[derive(Debug)]
#[allow(clippy::large_enum_variant, reason = "there is only one")]
enum Account {
    Claude(AnthropicConfig),
    OpenAi(OpenAIConfig),
    Gemini(GeminiConfig),
}

impl Online {
    /// Checks the key before any document is sent. That costs nothing.
    pub fn connect(service: Service, model: &str) -> Result<Self> {
        let key = key::get(service)
            .with_context(|| format!("There is no API key for {}", service.name()))?;
        // One from the environment may be for another service.
        let key =
            key::check(service, &key).with_context(|| match key::from_environment(service) {
                Some(_) => format!("The key in {} can't be used", service.variable()),
                None => "The saved key can't be used".into(),
            })?;
        Self::with_key(service, model, key)
    }

    pub fn with_key(service: Service, model: &str, key: &str) -> Result<Self> {
        // A redirect could send documents somewhere else.
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(TIMEOUT);
        let test = stand_in();
        let client = if test.is_some() {
            client.no_proxy()
        } else {
            client.https_only(true)
        };
        let account = match service {
            Service::Claude => {
                let account = AnthropicConfig::new(key);
                Account::Claude(match test {
                    Some(address) => account.with_base_url(address),
                    None => account,
                })
            }
            Service::OpenAi => {
                let account = OpenAIConfig::new(key);
                Account::OpenAi(match test {
                    Some(address) => account.with_base_url(format!("{address}/v1")),
                    None => account,
                })
            }
            Service::Gemini => {
                let account = GeminiConfig::new(key);
                Account::Gemini(match test {
                    Some(address) => account.with_base_url(address),
                    None => account,
                })
            }
        };
        let online = Self {
            service,
            account,
            client: client.build()?,
            model: model.to_string(),
            runtime: tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?,
        };
        let http = ReqwestClient::from(online.client.clone());
        let checked = online.runtime.block_on(async {
            match &online.account {
                Account::Claude(a) => a.clone().connect(http).verify().await,
                Account::OpenAi(a) => a.clone().connect(http).verify().await,
                Account::Gemini(a) => a.clone().connect(http).verify().await,
            }
        });
        checked.map_err(|e| explain(service, &e.report()))?;
        Ok(online)
    }

    fn ask(&self, request: CompletionRequest) -> Result<String> {
        let request = request
            .max_tokens(MAX_REPLY)
            .reasoning(Reasoning::Effort(Effort::Medium));
        let mut waits = WAITS.iter();
        let (stop, text) = loop {
            let request = request.clone();
            let http = ReqwestClient::from(self.client.clone());
            let reply = self.runtime.block_on(async {
                match &self.account {
                    Account::Claude(a) => {
                        let model = a.clone().connect(http).completion(&self.model);
                        let reply = model.call(request).await?;
                        Ok((reply.stop(), reply.text()))
                    }
                    Account::OpenAi(a) => {
                        // Otherwise it keeps the document for later requests.
                        let request = request.provider_option(OpenAiOptions::new().store(false));
                        let model = a.clone().connect(http).responses(&self.model);
                        let reply = model.call(request).await?;
                        let stop = if refused(&reply.raw) {
                            StopReason::Error(String::new())
                        } else {
                            reply.stop()
                        };
                        Ok((stop, reply.text()))
                    }
                    Account::Gemini(a) => {
                        let model = a.clone().connect(http).completion(&self.model);
                        let reply = model.call(request).await?;
                        Ok((reply.stop(), reply.text()))
                    }
                }
            });
            let reply: Result<_, rig_core::error::ProviderError> = reply;
            match reply {
                Ok(reply) => break reply,
                Err(e) => {
                    let report = e.report();
                    match waits.next() {
                        Some(wait) if report.retryable && !no_money(&report) => {
                            // A stand-in needs no rest.
                            let wait = if stand_in().is_some() { 0 } else { *wait };
                            std::thread::sleep(Duration::from_secs(wait));
                        }
                        _ => return Err(explain(self.service, &report)),
                    }
                }
            }
        };
        match stop {
            StopReason::Stop => {}
            StopReason::Length => bail!("its reply was too long"),
            StopReason::Error(_) => {
                bail!("{} didn't answer for this document", self.service.name())
            }
            other => bail!("it stopped early ({other:?})"),
        }
        Ok(text)
    }
}

impl Reader for Online {
    fn read(&self, document: &str) -> Result<Reading> {
        let request = CompletionRequest::new(format!("The document:\n\n{document}"))
            .preamble(INSTRUCTIONS)
            .output_schema(allowed_schema(self.service));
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

/// Claude's API answers with an error to limits for lists and numbers, and OpenAI's to
/// formats it doesn't know. They are only needed by small models. `parse` checks the reply in any case.
fn allowed_schema(service: Service) -> Schema {
    fn clean(schema: &mut Value, service: Service) {
        let Some(schema) = schema.as_object_mut() else {
            return;
        };
        for limit in ["maxItems", "minimum", "maximum", "format", "$schema"] {
            schema.remove(limit);
        }
        if service == Service::Gemini {
            // It doesn't list these two, so it could ignore them or refuse them.
            schema.remove("pattern");
            if let Some(only) = schema.remove("const") {
                schema.insert("enum".into(), Value::Array(vec![only]));
            }
        }
        for (keyword, value) in schema {
            match (keyword.as_str(), value) {
                // The keys in here are names of fields, not keywords.
                ("properties", Value::Object(fields)) => {
                    fields.values_mut().for_each(|f| clean(f, service))
                }
                (_, Value::Array(all)) => all.iter_mut().for_each(|s| clean(s, service)),
                (_, one) => clean(one, service),
            }
        }
    }
    let mut value = schema().to_value();
    clean(&mut value, service);
    value.try_into().unwrap_or_else(|_| schema())
}

/// OpenAI writes a refusal in place of the answer. As text, it would count as what is
/// written in a photo.
fn refused(reply: &Value) -> bool {
    let list = |v: &Value, key: &str| v[key].as_array().cloned().unwrap_or_default();
    let mut parts = list(reply, "output")
        .into_iter()
        .flat_map(|item| list(&item, "content"));
    parts.any(|part| part["type"] == "refusal")
}

/// The account is empty or has reached a limit for spending. OpenAI reports that with
/// the status for too many requests, and Anthropic has changed its status before.
fn no_money(e: &ErrorReport) -> bool {
    let code = e.code.as_deref().unwrap_or_default();
    e.message.to_lowercase().contains("credit balance")
        || code == "insufficient_quota"
        || code == "credit_balance_exhausted"
        || code.ends_with("spend_limit_exceeded")
        || code.ends_with("usage_limit_exceeded")
}

/// Says what went wrong without the reply itself, which could repeat the
/// document or the key. What isn't about one document stops everything.
fn explain(service: Service, e: &ErrorReport) -> anyhow::Error {
    let (name, company) = (service.name(), service.company());
    let stop = |why: String| anyhow!(Stop(why));
    let text = e.message.to_lowercase();
    match e.http_status {
        _ if no_money(e) => stop(format!(
            "Your {company} account has no credit left, or has reached its spending limit"
        )),
        // Google has no status of its own for these.
        Some(400) if text.contains("api key") => {
            stop(format!("{company} doesn't accept the API key"))
        }
        Some(400) if text.contains("location is not supported") => {
            stop(format!("{company} doesn't offer {name} where you are"))
        }
        Some(401) => stop(format!("{company} doesn't accept the API key")),
        Some(402) => stop(format!(
            "{company} reports a problem with the payment for this key"
        )),
        Some(403) => stop("The API key isn't allowed to do this".into()),
        Some(404) => stop("The API key can't use this model".into()),
        Some(429) => stop(format!(
            "{company}'s limit for this key is reached. Try again later"
        )),
        Some(500..) => stop(format!(
            "{name} isn't available at the moment. Try again later"
        )),
        Some(413) => anyhow!("it is too large for {name}"),
        Some(status) => anyhow!("{name} can't read this document (error {status})"),
        // It has answered, such as that it doesn't want to read this.
        None if !matches!(e.kind, ErrorKind::Http | ErrorKind::Timeout) => {
            anyhow!("{name} didn't answer for this document")
        }
        None => stop(format!(
            "{company} can't be reached. Check the internet connection"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_problems_with_one_document_let_the_others_go_on() {
        let error = |status, text: &str| {
            let report = ErrorReport::new(ErrorKind::ProviderResponse, text);
            explain(Service::Claude, &report.with_http_status(status))
        };
        for status in [401, 402, 403, 404, 429, 500, 529] {
            assert!(error(status, "secret").is::<Stop>(), "{status}");
        }
        assert!(error(400, "Your credit balance is too low").is::<Stop>());
        for status in [400, 413] {
            let e = error(status, "secret");
            assert!(!e.is::<Stop>() && !e.to_string().contains("secret"));
        }
        assert!(explain(Service::OpenAi, &ErrorReport::new(ErrorKind::Http, "x")).is::<Stop>());
    }
}
