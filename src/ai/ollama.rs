//! Reads documents with a model on this computer, through Ollama. Nothing here
//! may send a document to another computer.

use super::form::{Reading, parse, schema};
use super::{INSTRUCTIONS, Reader};
use anyhow::{Context, Result, anyhow, bail, ensure};
use base64::{Engine, prelude::BASE64_STANDARD};
use rig_core::completion::CompletionRequest;
use rig_core::completion::message::{DocumentSourceKind, Image, Message, StopReason, UserContent};
use rig_core::completion::options::Reasoning;
use rig_core::providers::ollama::{OllamaConfig, extension::OllamaOptions};
use rig_reqwest::{ReqwestClient, reqwest};
use serde_json::{Value, json};
use std::time::Duration;

pub const DEFAULT_MODEL: &str = "qwen3.5:4b";
/// Where Ollama listens, unless the user changed it.
pub const PORT: u16 = 11434;

/// A small model on a slow computer can take minutes for a long contract.
const TIMEOUT: Duration = Duration::from_secs(15 * 60);
const MAX_REPLY: u32 = 4096;
const MIN_CONTEXT: u32 = 8192;
const MAX_CONTEXT: u32 = 32768;

const COPY: &str = "Copy all the text in this picture exactly as it is written, line by line. Write only the \
text. Don't correct, translate, explain or leave out anything. If you can't read a word, write [unreadable].";

#[derive(Debug)]
pub struct Ollama {
    client: reqwest::Client,
    address: String,
    model: String,
    runtime: tokio::runtime::Runtime,
}

impl Ollama {
    /// Finds the model, and makes sure that it runs on this computer.
    pub fn connect(port: u16, model: &str) -> Result<Self> {
        // A proxy or a redirect could send documents somewhere else.
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(TIMEOUT)
            .build()?;
        let ollama = Self {
            client,
            address: format!("http://127.0.0.1:{port}"),
            model: model.to_string(),
            runtime: tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?,
        };
        let models = ollama.models().context(
            "can't reach Ollama. Install it from https://ollama.com, start it and try again",
        )?;
        check_local(&models, model)?;
        Ok(ollama)
    }

    /// Rig's own list leaves out whether a model runs somewhere else.
    fn models(&self) -> Result<Value> {
        let request = self.client.get(format!("{}/api/tags", self.address));
        let text = self
            .runtime
            .block_on(async { request.send().await?.error_for_status()?.text().await })?;
        Ok(serde_json::from_str(&text)?)
    }

    fn ask(&self, request: CompletionRequest, context: u32) -> Result<String> {
        let config = OllamaConfig::new().with_base_url(&self.address);
        let model = config
            .connect(ReqwestClient::from(self.client.clone()))
            .native_completion(&self.model);
        let request = request
            .temperature(0.0)
            .max_tokens(u64::from(MAX_REPLY))
            .reasoning(Reasoning::Off)
            .provider_option(OllamaOptions::default().num_ctx(context))
            // Without this, Ollama silently drops the start of a long document.
            .additional_params(json!({"truncate": false, "shift": false}));
        let reply = self
            .runtime
            .block_on(async { model.call(request).await })
            .map_err(|e| anyhow!("{}", e.report().message))?;
        match reply.stop() {
            StopReason::Stop => {}
            StopReason::Length => bail!("its reply was too long"),
            other => bail!("it stopped early ({other:?})"),
        }
        Ok(reply.text())
    }
}

impl Reader for Ollama {
    fn read(&self, document: &str) -> Result<Reading> {
        let request = CompletionRequest::new(format!("The document:\n\n{document}"))
            .preamble(INSTRUCTIONS)
            .output_schema(schema());
        parse(&self.ask(request, context_size(document)?)?)
    }

    fn copy(&self, photo: &[u8]) -> Result<String> {
        let photo = UserContent::Image(Image {
            data: DocumentSourceKind::Base64(BASE64_STANDARD.encode(photo)),
            media_type: None,
            detail: None,
            native: None,
        });
        let message = Message::User {
            content: vec![UserContent::text(COPY), photo],
        };
        self.ask(CompletionRequest::new(message), MIN_CONTEXT)
    }
}

/// Ollama also offers models that run on its own servers.
fn check_local(models: &Value, model: &str) -> Result<()> {
    let same = |name: &str| name == model || name.strip_suffix(":latest") == Some(model);
    let found = models["models"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|m| {
            ["name", "model"]
                .iter()
                .any(|k| m[*k].as_str().is_some_and(same))
        })
        .with_context(|| format!("the model isn't installed. Run: ollama pull {model}"))?;
    let remote = ["remote_host", "remote_model"]
        .iter()
        .any(|k| found[*k].as_str().is_some_and(|v| !v.is_empty()));
    ensure!(
        !remote && !model.ends_with("cloud"),
        "{model} runs on Ollama's servers, not on this computer. Choose a local model"
    );
    Ok(())
}

/// Room for the instructions, the document and the reply. Three bytes for a
/// token is a cautious guess.
fn context_size(document: &str) -> Result<u32> {
    let text = u32::try_from((INSTRUCTIONS.len() + document.len()) / 3).unwrap_or(u32::MAX);
    let needed = text.saturating_add(MAX_REPLY);
    ensure!(
        needed <= MAX_CONTEXT,
        "the document is too long for a local model"
    );
    Ok(needed.max(MIN_CONTEXT))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn models_that_run_elsewhere_are_refused() {
        let models = json!({"models": [
            {"name": "small:4b", "model": "small:4b", "size": 3_400_000_000_u64},
            {"name": "plain:latest", "model": "plain:latest"},
            {"name": "big:480b-cloud", "model": "big:480b-cloud"},
            {"name": "mine:latest", "model": "mine:latest", "remote_model": "big:480b", "remote_host": "https://ollama.com:443"}
        ]});
        for ok in ["small:4b", "plain", "plain:latest"] {
            check_local(&models, ok).unwrap();
        }
        for (name, why) in [
            ("big:480b-cloud", "servers"),
            ("mine", "servers"),
            ("small", "isn't installed"),
            ("", "isn't installed"),
        ] {
            let e = check_local(&models, name).unwrap_err().to_string();
            assert!(e.contains(why), "{name}: {e}");
        }
    }

    #[test]
    fn long_documents_are_refused_instead_of_cut() {
        assert_eq!(context_size("short").unwrap(), MIN_CONTEXT);
        assert!(context_size(&"a".repeat(30_000)).unwrap() > 10_000);
        assert!(context_size(&"a".repeat(200_000)).is_err());
    }
}
