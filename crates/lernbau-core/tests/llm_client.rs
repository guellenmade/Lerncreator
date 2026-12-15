use std::time::Duration;

use lernbau_core::error::{german_message, ApiError};
use lernbau_core::llm::openai::chat_endpoint;
use lernbau_core::llm::{redact, truncate, CallKind, CompletionRequest, OpenAiCompat};

#[test]
fn base_url_becomes_a_chat_completions_endpoint() {
    assert_eq!(
        chat_endpoint("https://api.openai.com/v1").unwrap(),
        "https://api.openai.com/v1/chat/completions"
    );
    assert_eq!(
        chat_endpoint("https://api.openai.com/v1/").unwrap(),
        "https://api.openai.com/v1/chat/completions"
    );
    assert_eq!(
        chat_endpoint("https://api.mistral.ai/v1/chat/completions").unwrap(),
        "https://api.mistral.ai/v1/chat/completions"
    );
    assert_eq!(
        chat_endpoint("http://localhost:1234/v1").unwrap(),
        "http://localhost:1234/v1/chat/completions"
    );
}

#[test]
fn broken_base_urls_are_rejected_with_a_hint() {
    let empty = chat_endpoint("").unwrap_err();
    assert!(german_message(&empty).contains("Base-URL"));

    let without_scheme = chat_endpoint("api.example.org/v1").unwrap_err();
    assert!(german_message(&without_scheme).contains("http://"));
}

#[test]
fn missing_key_or_model_is_reported_in_german() {
    let missing_key = match OpenAiCompat::new("https://example.org/v1", "modell", "  ") {
        Ok(_) => panic!("ohne Key darf kein Client entstehen"),
        Err(err) => err,
    };
    assert_eq!(
        german_message(&missing_key),
        "Kein API-Key gesetzt. Trage den Key im Bereich API ein."
    );

    let missing_model = match OpenAiCompat::new("https://example.org/v1", "  ", "sk-test") {
        Ok(_) => panic!("ohne Modell darf kein Client entstehen"),
        Err(err) => err,
    };
    assert!(german_message(&missing_model).contains("Modell"));

    let client = OpenAiCompat::new("https://api.example.org/v1", "test-modell", "sk-test-1234")
        .expect("Client mit Key und Modell");
    assert_eq!(
        client.endpoint(),
        "https://api.example.org/v1/chat/completions"
    );
    assert_eq!(client.model(), "test-modell");
}

#[test]
fn key_is_removed_from_texts() {
    let text = "Fehler bei Bearer sk-geheim-1234 im Header";
    let redacted = redact(text, "sk-geheim-1234");
    assert!(!redacted.contains("sk-geheim-1234"));
    assert!(redacted.contains("[KEY ENTFERNT]"));
    assert_eq!(redact(text, ""), text);
    assert_eq!(
        redact(text, "ab"),
        text,
        "zu kurze Treffer bleiben unangetastet"
    );
}

#[test]
fn truncate_keeps_short_text_and_cuts_long_text() {
    assert_eq!(truncate("kurz", 10), "kurz");
    let cut = truncate(&"x".repeat(50), 10);
    assert_eq!(cut.chars().count(), 11);
    assert!(cut.ends_with('…'));
}

#[test]
fn cache_key_depends_on_kind_and_content_but_not_on_the_key() {
    let request = CompletionRequest::new(
        CallKind::Generate,
        "system".to_string(),
        "nutzer".to_string(),
    );
    let same = request.clone();
    let other_user = CompletionRequest::new(
        CallKind::Generate,
        "system".to_string(),
        "anderer nutzer".to_string(),
    );
    let other_kind =
        CompletionRequest::new(CallKind::Verify, "system".to_string(), "nutzer".to_string());

    assert_eq!(request.cache_key("ns"), same.cache_key("ns"));
    assert_ne!(request.cache_key("ns"), other_user.cache_key("ns"));
    assert_ne!(request.cache_key("ns"), other_kind.cache_key("ns"));
    assert_ne!(
        request.cache_key("ns"),
        request.cache_key("anderer namensraum")
    );
    assert_eq!(request.cache_key("ns").len(), 64);
    assert!(request
        .cache_key("ns")
        .chars()
        .all(|ch| ch.is_ascii_hexdigit()));
}

#[test]
fn default_request_uses_60_seconds_and_json_friendly_temperature() {
    let request = CompletionRequest::new(CallKind::Probe, "s".to_string(), "u".to_string());
    assert_eq!(request.timeout, Duration::from_secs(60));
    assert!(request.temperature >= 0.0 && request.temperature <= 2.0);
    assert!(request.max_tokens > 0);
}

#[test]
fn api_errors_map_to_useful_german_messages() {
    let timeout = anyhow::Error::new(ApiError::Timeout { seconds: 60 });
    assert!(german_message(&timeout).contains("60 s"));

    let unauthorized = anyhow::Error::new(ApiError::Status {
        status: 401,
        body: "no".to_string(),
    });
    assert!(german_message(&unauthorized).contains("Key wurde abgelehnt"));

    let rate_limit = anyhow::Error::new(ApiError::Status {
        status: 429,
        body: "slow down".to_string(),
    });
    assert!(german_message(&rate_limit).contains("bremst"));

    let server = anyhow::Error::new(ApiError::Status {
        status: 503,
        body: "down".to_string(),
    });
    assert!(german_message(&server).contains("Serverfehler"));

    let connect = anyhow::Error::new(ApiError::Connect("dns".to_string()));
    assert!(german_message(&connect).contains("nicht erreichbar"));
}
