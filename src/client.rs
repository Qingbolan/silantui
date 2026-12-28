//! HTTP transport. The iterator owns its connection, including on early drop.
use crate::Message;
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read},
    time::Duration,
};

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Openai,
    Anthropic,
}

#[derive(Clone)]
pub struct AIClient {
    pub model: String,
    pub base_url: String,
    pub max_tokens: u32,
    pub timeout: Duration,
    pub provider: Provider,
    pub user: Option<String>,
    key: String,
    agent: ureq::Agent,
}
impl AIClient {
    pub fn new(provider: Provider, key: impl Into<String>, model: impl Into<String>) -> Self {
        let base_url = match provider {
            Provider::Openai => "https://api.openai.com/v1",
            Provider::Anthropic => "https://api.anthropic.com/v1",
        };
        Self {
            model: model.into(),
            base_url: base_url.into(),
            key: key.into(),
            user: None,
            agent: ureq::AgentBuilder::new().redirects(0).build(),
            max_tokens: 4096,
            timeout: Duration::from_secs(60),
            provider,
        }
    }
    fn request(
        &self,
        history: &[Message],
        system: Option<&str>,
        temperature: f64,
        stream: bool,
    ) -> Result<ureq::Response> {
        let anthropic = self.provider == Provider::Anthropic;
        let mut messages: Vec<_> = history.iter().map(Message::api).collect();
        let mut body = json!({"model":self.model,"max_tokens":self.max_tokens,"stream":stream,"temperature":temperature});
        if let Some(text) = system.filter(|s| !s.is_empty()) {
            if anthropic {
                body["system"] = json!(text)
            } else {
                messages.insert(0, json!({"role":"system","content":text}))
            }
        }
        if let Some(user) = &self.user {
            if anthropic {
                body["metadata"] = json!({"user_id":user});
            } else {
                body["user"] = json!(user);
            }
        }
        body["messages"] = messages.into();
        let base = self.base_url.trim_end_matches('/');
        let path = if !anthropic {
            "chat/completions"
        } else if base.ends_with("/v1") {
            "messages"
        } else {
            "v1/messages"
        };
        let req = self
            .agent
            .post(&format!("{base}/{path}"))
            .timeout(self.timeout);
        let req = if self.key.is_empty() && !anthropic {
            req
        } else if anthropic {
            req.set("x-api-key", &self.key)
                .set("anthropic-version", "2023-06-01")
        } else {
            req.set("Authorization", &format!("Bearer {}", self.key))
        };
        let response = match req.send_json(body) {
            Ok(r) => r,
            Err(ureq::Error::Status(code, _)) => {
                bail!("HTTP {code} from model API. Check provider, model and credentials.")
            }
            Err(e) => return Err(e.into()),
        };
        ensure!(
            (200..300).contains(&response.status()),
            "Unexpected HTTP {}",
            response.status()
        );
        Ok(response)
    }
    pub fn chat(
        &self,
        history: &[Message],
        system: Option<&str>,
        temperature: f64,
    ) -> Result<String> {
        let data: Value = self
            .request(history, system, temperature, false)?
            .into_json()?;
        let content = match self.provider {
            Provider::Anthropic => &data["content"][0]["text"],
            Provider::Openai => &data["choices"][0]["message"]["content"],
        };
        Ok(content.as_str().context("Missing model response")?.into())
    }
    pub fn chat_stream(
        &self,
        history: &[Message],
        system: Option<&str>,
        temperature: f64,
    ) -> Result<ResponseStream> {
        Ok(ResponseStream::new(
            self.request(history, system, temperature, true)?
                .into_reader(),
        ))
    }
}

pub struct ResponseStream {
    reader: BufReader<Box<dyn Read + Send>>,
    done: bool,
    finished: bool,
}
impl ResponseStream {
    pub fn new(reader: impl Read + Send + 'static) -> Self {
        Self {
            reader: BufReader::new(Box::new(reader)),
            done: false,
            finished: false,
        }
    }
    fn read_chunk(&mut self) -> Result<Option<String>> {
        let mut line = String::new();
        loop {
            line.clear();
            if self.reader.read_line(&mut line)? == 0 {
                ensure!(self.finished, "Response stream interrupted");
                return Ok(None);
            }
            let Some(data) = line.strip_prefix("data:").map(str::trim) else {
                continue;
            };
            if data == "[DONE]" {
                return Ok(None);
            }
            if data.is_empty() {
                continue;
            }
            let event: Value = serde_json::from_str(data).context("Invalid streaming event")?;
            ensure!(
                event.get("error").is_none(),
                "Model reported a streaming error"
            );
            if event["type"] == "message_stop" {
                return Ok(None);
            }
            let choice = &event["choices"][0];
            self.finished |= !choice["finish_reason"].is_null();
            if let Some(s) = choice["delta"]["content"]
                .as_str()
                .or_else(|| event["delta"]["text"].as_str())
            {
                return Ok(Some(s.into()));
            }
        }
    }
}
impl Iterator for ResponseStream {
    type Item = Result<String>;
    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        let result = self.read_chunk();
        self.done = !matches!(result, Ok(Some(_)));
        result.transpose()
    }
}
