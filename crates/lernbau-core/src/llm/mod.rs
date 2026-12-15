pub mod mock;
pub mod openai;

use std::time::Duration;

use anyhow::Result;
use sha2::{Digest, Sha256};

pub use mock::MockClient;
pub use openai::OpenAiCompat;

pub const DEFAULT_TIMEOUT_SECS: u64 = 60;
pub const DEFAULT_MAX_TOKENS: u32 = 2048;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallKind {
    Generate,
    Verify,
    Repair,
    Probe,
}

impl CallKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Generate => "generate",
            Self::Verify => "verify",
            Self::Repair => "repair",
            Self::Probe => "probe",
        }
    }
}

#[derive(Clone, Debug)]
pub struct CompletionRequest {
    pub kind: CallKind,
    pub system: String,
    pub user: String,
    pub temperature: f32,
    pub max_tokens: u32,
    pub timeout: Duration,
}

impl CompletionRequest {
    pub fn new(kind: CallKind, system: String, user: String) -> Self {
        Self {
            kind,
            system,
            user,
            temperature: 0.3,
            max_tokens: DEFAULT_MAX_TOKENS,
            timeout: Duration::from_secs(DEFAULT_TIMEOUT_SECS),
        }
    }

    pub fn with_temperature(mut self, temperature: f32) -> Self {
        self.temperature = temperature;
        self
    }

    pub fn with_max_tokens(mut self, max_tokens: u32) -> Self {
        self.max_tokens = max_tokens;
        self
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub fn cache_key(&self, namespace: &str) -> String {
        let mut hasher = Sha256::new();
        hasher.update(namespace.as_bytes());
        hasher.update([0u8]);
        hasher.update(self.kind.as_str().as_bytes());
        hasher.update([0u8]);
        hasher.update(self.system.as_bytes());
        hasher.update([0u8]);
        hasher.update(self.user.as_bytes());
        let digest = hasher.finalize();
        digest.iter().map(|byte| format!("{byte:02x}")).collect()
    }
}

pub trait LlmClient {
    fn complete(&self, req: &CompletionRequest) -> Result<String>;
}

pub fn redact(text: &str, secret: &str) -> String {
    let trimmed = secret.trim();
    if trimmed.is_empty() || trimmed.len() < 4 {
        return text.to_string();
    }
    text.replace(trimmed, "[KEY ENTFERNT]")
}

pub fn truncate(text: &str, max_chars: usize) -> String {
    let mut out: String = text.chars().take(max_chars).collect();
    if text.chars().count() > max_chars {
        out.push('…');
    }
    out
}
