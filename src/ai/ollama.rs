//! Reads documents with a model on this computer, through Ollama. Nothing here
//! may send a document to another computer, except to the one whose address the
//! user gave.

use super::form::{Reading, parse, schema};
use super::{COPY, INSTRUCTIONS, Reader};
use anyhow::{Context, Result, anyhow, bail, ensure};
use base64::{Engine, prelude::BASE64_STANDARD};
use rig_core::completion::CompletionRequest;
use rig_core::completion::message::{DocumentSourceKind, Image, Message, StopReason, UserContent};
use rig_core::completion::options::Reasoning;
use rig_core::providers::ollama::{OllamaConfig, extension::OllamaOptions};
use rig_reqwest::{ReqwestClient, reqwest};
use serde_json::{Value, json};
use std::net::IpAddr;
use std::time::Duration;

pub const DEFAULT_MODEL: &str = "qwen3.5:4b";
/// Where Ollama listens, unless the user changed it.
pub const PORT: u16 = 11434;

/// A small model on a slow computer can take minutes for a long contract.
const TIMEOUT: Duration = Duration::from_secs(15 * 60);
const MAX_REPLY: u32 = 4096;
const MIN_CONTEXT: u32 = 8192;
const MAX_CONTEXT: u32 = 32768;

/// Where Ollama listens: a name or an IP address, and a port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    text: String,
    here: bool,
}

impl Address {
    pub fn here(port: u16) -> Self {
        Self {
            text: format!("127.0.0.1:{port}"),
            here: true,
        }
    }

    /// Such as "ollama:11434". Takes nothing else of a web address, so that it is
    /// plain to see where the documents go.
    pub fn parse(text: &str) -> Result<Self> {
        let wrong = || format!("use the name and the port, such as ollama:{PORT}");
        let allowed = |c: char| c.is_ascii_alphanumeric() || "._-:[]".contains(c);
        ensure!(text.chars().all(allowed), wrong());
        let (_, port) = text.rsplit_once(':').with_context(wrong)?;
        let port: u16 = port.parse().ok().filter(|p| *p > 0).with_context(wrong)?;
        // Read as the client reads it: "127.1" is an address of this computer, too.
        let url = reqwest::Url::parse(&format!("http://{text}")).with_context(wrong)?;
        let host = url.host_str().with_context(wrong)?;
        let ip = host.trim_matches(['[', ']']).parse::<IpAddr>();
        Ok(Self {
            text: format!("{host}:{port}"),
            here: host == "localhost" || ip.is_ok_and(|ip| ip.is_loopback()),
        })
    }

    /// Whether documents stay on this computer.
    pub fn is_here(&self) -> bool {
        self.here
    }
}

impl std::fmt::Display for Address {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

#[derive(Debug)]
pub struct Ollama {
    client: reqwest::Client,
    address: String,
    model: String,
    runtime: tokio::runtime::Runtime,
}

impl Ollama {
    /// Finds the model, and makes sure that it runs there and not on Ollama's servers.
    pub fn connect(at: &Address, model: &str) -> Result<Self> {
        // A proxy or a redirect could send documents somewhere else.
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(TIMEOUT)
            .build()?;
        let ollama = Self {
            client,
            address: format!("http://{at}"),
            model: model.to_string(),
            runtime: tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?,
        };
        let models = ollama.models().with_context(|| {
            if at.is_here() {
                "can't reach Ollama. Install it from https://ollama.com, start it and try again"
                    .into()
            } else {
                format!("can't reach Ollama at {at}. Check the address, and that it runs there")
            }
        })?;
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
        "{model} runs on Ollama's servers, not on your own computer. Choose a local model"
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
    fn an_address_says_whether_documents_stay_here() {
        for here in [
            "127.0.0.1:1",
            "localhost:80",
            "LOCALHOST:1",
            "127.1:1",
            "[::1]:1",
        ] {
            assert!(Address::parse(here).unwrap().is_here(), "{here}");
        }
        for other in [
            "ollama:11434",
            "192.168.1.5:1",
            "0.0.0.0:1",
            "localhost.example:1",
            "127.0.0.1.example:1",
            "host.docker.internal:80",
        ] {
            let address = Address::parse(other).unwrap();
            assert!(!address.is_here(), "{other}");
            assert_eq!(address.to_string(), other);
        }
        assert_eq!(Address::here(5), Address::parse("127.0.0.1:5").unwrap());
        for wrong in [
            "",
            "ollama",
            "ollama:",
            ":11434",
            "ollama:0",
            "ollama:99999",
            "http://ollama:1",
            "ollama:1/",
            "localhost@evil.example:1",
            "evil.example#localhost:1",
            "[::1]",
            "a b:1",
        ] {
            assert!(Address::parse(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn long_documents_are_refused_instead_of_cut() {
        assert_eq!(context_size("short").unwrap(), MIN_CONTEXT);
        assert!(context_size(&"a".repeat(30_000)).unwrap() > 10_000);
        assert!(context_size(&"a".repeat(200_000)).is_err());
    }
}
