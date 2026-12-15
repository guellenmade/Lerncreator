use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};

use crate::error::ApiError;
use crate::llm::{redact, truncate, CallKind, CompletionRequest, LlmClient, DEFAULT_TIMEOUT_SECS};

pub const MAX_ATTEMPTS: u32 = 3;
pub const DEFAULT_BACKOFF_MS: u64 = 1000;

pub struct OpenAiCompat {
    client: reqwest::blocking::Client,
    endpoint: String,
    model: String,
    api_key: String,
    max_attempts: u32,
    backoff: Duration,
}

impl OpenAiCompat {
    pub fn new(base_url: &str, model: &str, api_key: &str) -> Result<Self> {
        if api_key.trim().is_empty() {
            return Err(anyhow::Error::new(ApiError::MissingKey));
        }
        if model.trim().is_empty() {
            return Err(anyhow::Error::new(ApiError::Config(
                "Es ist kein Modell eingetragen.".to_string(),
            )));
        }
        let endpoint = chat_endpoint(base_url)?;
        let client = reqwest::blocking::Client::builder()
            .user_agent(concat!("lernbau/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(DEFAULT_TIMEOUT_SECS))
            .build()
            .map_err(|err| anyhow!("HTTP-Client nicht erstellbar: {err}"))?;
        Ok(Self {
            client,
            endpoint,
            model: model.trim().to_string(),
            api_key: api_key.trim().to_string(),
            max_attempts: MAX_ATTEMPTS,
            backoff: Duration::from_millis(DEFAULT_BACKOFF_MS),
        })
    }

    pub fn with_backoff(mut self, backoff: Duration) -> Self {
        self.backoff = backoff;
        self
    }

    pub fn with_max_attempts(mut self, attempts: u32) -> Self {
        self.max_attempts = attempts.max(1);
        self
    }

    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    pub fn model(&self) -> &str {
        &self.model
    }

    pub fn probe(&self) -> Result<String> {
        let request = CompletionRequest::new(
            CallKind::Probe,
            crate::prompt::probe_system(),
            crate::prompt::probe_user(),
        )
        .with_max_tokens(16)
        .with_temperature(0.0);
        self.complete(&request)
    }

    fn send_once(&self, request: &CompletionRequest) -> Result<String> {
        let body = json!({
            "model": self.model,
            "messages": [
                {"role": "system", "content": request.system},
                {"role": "user", "content": request.user}
            ],
            "temperature": request.temperature,
            "max_tokens": request.max_tokens,
            "stream": false
        });
        let response = self
            .client
            .post(&self.endpoint)
            .bearer_auth(&self.api_key)
            .header("content-type", "application/json")
            .timeout(request.timeout)
            .json(&body)
            .send()
            .map_err(|err| self.map_transport_error(err, request.timeout))?;
        let status = response.status();
        let text = response.text().map_err(|err| {
            anyhow::Error::new(ApiError::Response(format!("Body nicht lesbar: {err}")))
        })?;
        if !status.is_success() {
            return Err(anyhow::Error::new(ApiError::Status {
                status: status.as_u16(),
                body: truncate(&redact(&text, &self.api_key), 400),
            }));
        }
        extract_content(&text)
    }

    fn map_transport_error(&self, err: reqwest::Error, timeout: Duration) -> anyhow::Error {
        if err.is_timeout() {
            return anyhow::Error::new(ApiError::Timeout {
                seconds: timeout.as_secs(),
            });
        }
        let redacted = redact(&err.to_string(), &self.api_key);
        anyhow::Error::new(ApiError::Connect(truncate(&redacted, 200)))
    }
}

impl LlmClient for OpenAiCompat {
    fn complete(&self, request: &CompletionRequest) -> Result<String> {
        let mut attempt = 0u32;
        loop {
            attempt += 1;
            match self.send_once(request) {
                Ok(text) => return Ok(text),
                Err(err) => {
                    let retriable = matches!(
                        err.downcast_ref::<ApiError>(),
                        Some(ApiError::Status { status, .. }) if *status == 429 || *status >= 500
                    );
                    if !retriable || attempt >= self.max_attempts {
                        return Err(err);
                    }
                    std::thread::sleep(self.backoff * attempt);
                }
            }
        }
    }
}

pub fn chat_endpoint(base_url: &str) -> Result<String> {
    let trimmed = base_url.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        bail!(ApiError::Config(
            "Die Base-URL ist leer. Beispiel: https://api.openai.com/v1".to_string()
        ));
    }
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        bail!(ApiError::Config(
            "Die Base-URL muss mit http:// oder https:// beginnen.".to_string()
        ));
    }
    let base = trimmed.trim_end_matches("/chat/completions");
    Ok(format!("{base}/chat/completions"))
}

fn extract_content(body: &str) -> Result<String> {
    let value: Value = serde_json::from_str(body).map_err(|err| {
        anyhow::Error::new(ApiError::Response(format!("JSON nicht lesbar: {err}")))
    })?;
    if let Some(error) = value.get("error") {
        let message = error
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("unbekannter Fehler");
        return Err(anyhow::Error::new(ApiError::Response(truncate(
            message, 300,
        ))));
    }
    let choice = value
        .get("choices")
        .and_then(|choices| choices.get(0))
        .ok_or_else(|| {
            anyhow::Error::new(ApiError::Response(
                "kein Feld 'choices' in der Antwort".to_string(),
            ))
        })?;
    let content = choice
        .get("message")
        .and_then(|message| message.get("content"));
    let text = match content {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .filter_map(|part| part.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join(""),
        _ => {
            return Err(anyhow::Error::new(ApiError::Response(
                "kein Text in 'choices[0].message.content'".to_string(),
            )))
        }
    };
    if text.trim().is_empty() {
        return Err(anyhow::Error::new(ApiError::Response(
            "die Antwort war leer".to_string(),
        )));
    }
    Ok(text)
}
