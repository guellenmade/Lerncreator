use anyhow::{anyhow, Result};
use serde_json::Value;

use crate::chunk::Chunk;
use crate::item::{parse_single_item, validate_raw, Item, RejectReason};
use crate::llm::{CallKind, CompletionRequest, LlmClient};
use crate::prompt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemVerdict {
    pub valid: bool,
    pub reason: String,
}

#[derive(Clone, Debug)]
pub struct VerifiedItem {
    pub item: Item,
    pub passed: bool,
    pub repaired: bool,
    pub reason: String,
    pub verify_calls: usize,
    pub repairs: usize,
}

pub fn parse_verdict(raw: &str) -> Result<ItemVerdict> {
    let json = crate::item::extract_json_object(raw)
        .ok_or_else(|| anyhow!("Prüfer-Antwort enthielt kein JSON-Objekt."))?;
    let value: Value = serde_json::from_str(&json)
        .map_err(|err| anyhow!("Prüfer-Antwort war kein gültiges JSON: {err}"))?;
    let valid = value
        .get("valid")
        .and_then(Value::as_bool)
        .ok_or_else(|| anyhow!("Prüfer-Antwort enthielt kein Feld 'valid'."))?;
    let reason = value
        .get("reason")
        .and_then(Value::as_str)
        .unwrap_or("ohne Begründung")
        .trim()
        .to_string();
    Ok(ItemVerdict { valid, reason })
}

fn verify_call(llm: &dyn LlmClient, item: &Item, chunk: &Chunk) -> Result<ItemVerdict> {
    let request = CompletionRequest::new(
        CallKind::Verify,
        prompt::verify_system(),
        prompt::verify_user(item, chunk),
    );
    let raw = llm.complete(&request)?;
    parse_verdict(&raw)
}

fn repair_call(
    llm: &dyn LlmClient,
    item: &Item,
    reason: &str,
    chunk: &Chunk,
    language: &str,
) -> Result<Item> {
    let request = CompletionRequest::new(
        CallKind::Repair,
        prompt::repair_system(language),
        prompt::repair_user(item, reason, chunk),
    );
    let raw = llm.complete(&request)?;
    let raw_item =
        parse_single_item(&raw).map_err(|err| anyhow!("Reparatur nicht lesbar: {err}"))?;
    let mut repaired = validate_raw(&raw_item).map_err(|reasons: Vec<RejectReason>| {
        anyhow!(
            "Reparatur blieb fehlerhaft: {}",
            crate::item::rejections_text(&reasons)
        )
    })?;
    if repaired.source_ref.trim().is_empty() {
        repaired.source_ref = item.source_ref.clone();
    }
    Ok(repaired)
}

pub fn verify_item(
    llm: &dyn LlmClient,
    item: &Item,
    chunk: &Chunk,
    language: &str,
) -> Result<VerifiedItem> {
    let first = verify_call(llm, item, chunk)?;
    let mut verify_calls = 1usize;
    if first.valid {
        return Ok(VerifiedItem {
            item: item.clone(),
            passed: true,
            repaired: false,
            reason: first.reason,
            verify_calls,
            repairs: 0,
        });
    }
    let repaired = match repair_call(llm, item, &first.reason, chunk, language) {
        Ok(repaired) => repaired,
        Err(err) => {
            return Ok(VerifiedItem {
                item: item.clone(),
                passed: false,
                repaired: false,
                reason: format!("{} (Reparatur nicht möglich: {err})", first.reason),
                verify_calls,
                repairs: 1,
            })
        }
    };
    let second = verify_call(llm, &repaired, chunk)?;
    verify_calls += 1;
    Ok(VerifiedItem {
        item: repaired,
        passed: second.valid,
        repaired: true,
        reason: second.reason,
        verify_calls,
        repairs: 1,
    })
}
