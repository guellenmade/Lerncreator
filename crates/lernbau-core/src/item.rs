use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const REQUIRED_OPTIONS: usize = 4;
pub const MAX_STEM_WORDS: usize = 25;
pub const MAX_EXPLANATION_WORDS: usize = 30;
pub const OPTION_LENGTH_TOLERANCE: usize = 20;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub stem: String,
    pub options: Vec<String>,
    pub correct_index: usize,
    pub explanation: String,
    pub difficulty: u8,
    pub source_ref: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct RawItem {
    pub id: String,
    pub stem: String,
    pub options: Vec<String>,
    pub correct_index: Option<i64>,
    pub explanation: String,
    pub difficulty: Option<i64>,
    pub source_ref: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RejectReason {
    MissingStem,
    MissingExplanation,
    WrongOptionCount,
    EmptyOption,
    DuplicateOption,
    CorrectIndexMissing,
    CorrectIndexOutOfRange,
    DifficultyOutOfRange,
    StemTooLong,
    ExplanationTooLong,
    NegationTrap,
    AllOfTheAbove,
    UnevenOptionLength,
}

impl RejectReason {
    pub fn key(self) -> &'static str {
        match self {
            Self::MissingStem => "stamm_fehlt",
            Self::MissingExplanation => "erklaerung_fehlt",
            Self::WrongOptionCount => "optionsanzahl",
            Self::EmptyOption => "leere_option",
            Self::DuplicateOption => "doppelte_option",
            Self::CorrectIndexMissing => "index_fehlt",
            Self::CorrectIndexOutOfRange => "index_ausserhalb",
            Self::DifficultyOutOfRange => "difficulty_ausserhalb",
            Self::StemTooLong => "stamm_zu_lang",
            Self::ExplanationTooLong => "erklaerung_zu_lang",
            Self::NegationTrap => "verneinungsfalle",
            Self::AllOfTheAbove => "alle_da_oben",
            Self::UnevenOptionLength => "optionen_ungleich_lang",
        }
    }
}

impl fmt::Display for RejectReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::MissingStem => "Aufgabentext fehlt",
            Self::MissingExplanation => "Erklärung fehlt",
            Self::WrongOptionCount => "es müssen genau 4 Optionen sein",
            Self::EmptyOption => "eine Option ist leer",
            Self::DuplicateOption => "doppelte Option",
            Self::CorrectIndexMissing => "correct_index fehlt",
            Self::CorrectIndexOutOfRange => "correct_index zeigt auf keine Option",
            Self::DifficultyOutOfRange => "difficulty liegt nicht zwischen 1 und 3",
            Self::StemTooLong => "Aufgabentext ist länger als 25 Wörter",
            Self::ExplanationTooLong => "Erklärung ist länger als 30 Wörter",
            Self::NegationTrap => "Verneinungsfalle im Aufgabentext",
            Self::AllOfTheAbove => "unzulässige Sammeloption",
            Self::UnevenOptionLength => "Optionen sind sehr unterschiedlich lang",
        };
        f.write_str(text)
    }
}

fn word_count(text: &str) -> usize {
    text.split_whitespace().count()
}

fn lower_tokens(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|ch: char| !ch.is_alphanumeric() && ch != 'ß')
        .filter(|part| !part.is_empty())
        .map(|part| part.to_string())
        .collect()
}

const NEGATIONS: [&str; 9] = [
    "nicht", "kein", "keine", "keinen", "keinem", "keiner", "außer", "ausser", "falsch",
];

const COLLECTIVE_PHRASES: [&str; 6] = [
    "alle der oben genannten",
    "alle oben genannten",
    "alle genannten",
    "keine der oben genannten",
    "alle antworten",
    "alle optionen sind richtig",
];

pub fn has_negation_trap(stem: &str) -> bool {
    lower_tokens(stem)
        .iter()
        .any(|token| NEGATIONS.contains(&token.as_str()))
}

fn has_collective_option(options: &[String]) -> bool {
    options.iter().any(|option| {
        let lower = option.to_lowercase();
        COLLECTIVE_PHRASES
            .iter()
            .any(|phrase| lower.contains(phrase))
    })
}

fn duplicate_options(options: &[String]) -> bool {
    let mut seen: Vec<String> = Vec::new();
    for option in options {
        let normalized = option.trim().to_lowercase();
        if seen.contains(&normalized) {
            return true;
        }
        seen.push(normalized);
    }
    false
}

fn lengths_spread(options: &[String]) -> usize {
    let lengths: Vec<usize> = options
        .iter()
        .map(|option| option.trim().chars().count())
        .collect();
    match (lengths.iter().min(), lengths.iter().max()) {
        (Some(min), Some(max)) => max - min,
        _ => 0,
    }
}

pub fn validate_item(item: &Item) -> Result<(), Vec<RejectReason>> {
    validate_fields(
        &item.stem,
        &item.options,
        Some(item.correct_index as i64),
        &item.explanation,
        Some(item.difficulty as i64),
    )
}

pub fn validate_raw(raw: &RawItem) -> Result<Item, Vec<RejectReason>> {
    let correct_index = raw.correct_index.unwrap_or(-1);
    validate_fields(
        &raw.stem,
        &raw.options,
        raw.correct_index,
        &raw.explanation,
        raw.difficulty,
    )?;
    let difficulty = raw.difficulty.unwrap_or(1);
    Ok(Item {
        id: if raw.id.trim().is_empty() {
            format!("item-{}", raw.stem.chars().take(12).collect::<String>())
        } else {
            raw.id.trim().to_string()
        },
        stem: raw.stem.trim().to_string(),
        options: raw.options.iter().map(|o| o.trim().to_string()).collect(),
        correct_index: correct_index as usize,
        explanation: raw.explanation.trim().to_string(),
        difficulty: difficulty.clamp(1, 3) as u8,
        source_ref: raw.source_ref.trim().to_string(),
    })
}

fn validate_fields(
    stem: &str,
    options: &[String],
    correct_index: Option<i64>,
    explanation: &str,
    difficulty: Option<i64>,
) -> Result<(), Vec<RejectReason>> {
    let mut reasons = Vec::new();
    if stem.trim().is_empty() {
        reasons.push(RejectReason::MissingStem);
    }
    if explanation.trim().is_empty() {
        reasons.push(RejectReason::MissingExplanation);
    }
    if options.len() != REQUIRED_OPTIONS {
        reasons.push(RejectReason::WrongOptionCount);
    }
    if options.iter().any(|option| option.trim().is_empty()) {
        reasons.push(RejectReason::EmptyOption);
    }
    if duplicate_options(options) {
        reasons.push(RejectReason::DuplicateOption);
    }
    if has_collective_option(options) {
        reasons.push(RejectReason::AllOfTheAbove);
    }
    match correct_index {
        None => reasons.push(RejectReason::CorrectIndexMissing),
        Some(index) => {
            if index < 0 || index as usize >= options.len() {
                reasons.push(RejectReason::CorrectIndexOutOfRange);
            }
        }
    }
    match difficulty {
        None => reasons.push(RejectReason::DifficultyOutOfRange),
        Some(level) => {
            if !(1..=3).contains(&level) {
                reasons.push(RejectReason::DifficultyOutOfRange);
            }
        }
    }
    if word_count(stem) > MAX_STEM_WORDS {
        reasons.push(RejectReason::StemTooLong);
    }
    if word_count(explanation) > MAX_EXPLANATION_WORDS {
        reasons.push(RejectReason::ExplanationTooLong);
    }
    if has_negation_trap(stem) {
        reasons.push(RejectReason::NegationTrap);
    }
    if options.len() == REQUIRED_OPTIONS
        && !options.iter().any(|option| option.trim().is_empty())
        && lengths_spread(options) > OPTION_LENGTH_TOLERANCE
    {
        reasons.push(RejectReason::UnevenOptionLength);
    }
    if reasons.is_empty() {
        Ok(())
    } else {
        Err(reasons)
    }
}

pub fn extract_json_object(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with('{') && trimmed.ends_with('}') {
        return Some(trimmed.to_string());
    }
    let start = trimmed.find('{')?;
    let end = trimmed.rfind('}')?;
    if end <= start {
        return None;
    }
    Some(trimmed[start..=end].to_string())
}

pub fn parse_item_batch(raw: &str) -> Result<Vec<RawItem>, String> {
    let json =
        extract_json_object(raw).ok_or_else(|| "Antwort enthielt kein JSON-Objekt.".to_string())?;
    let value: Value = serde_json::from_str(&json)
        .map_err(|err| format!("Antwort war kein gültiges JSON: {err}"))?;
    let items = value
        .get("items")
        .and_then(|items| items.as_array())
        .ok_or_else(|| "Antwort enthielt kein Feld 'items'.".to_string())?;
    let mut raw_items = Vec::with_capacity(items.len());
    for entry in items {
        let parsed: RawItem = serde_json::from_value(entry.clone())
            .map_err(|err| format!("Item nicht lesbar: {err}"))?;
        raw_items.push(parsed);
    }
    Ok(raw_items)
}

pub fn parse_single_item(raw: &str) -> Result<RawItem, String> {
    let json =
        extract_json_object(raw).ok_or_else(|| "Antwort enthielt kein JSON-Objekt.".to_string())?;
    let value: Value = serde_json::from_str(&json)
        .map_err(|err| format!("Antwort war kein gültiges JSON: {err}"))?;
    if let Some(items) = value.get("items").and_then(|items| items.as_array()) {
        let first = items
            .first()
            .ok_or_else(|| "Antwort enthielt eine leere Item-Liste.".to_string())?;
        return serde_json::from_value(first.clone())
            .map_err(|err| format!("Item nicht lesbar: {err}"));
    }
    serde_json::from_value(value).map_err(|err| format!("Item nicht lesbar: {err}"))
}

pub fn item_to_json(item: &Item) -> String {
    serde_json::to_string(item).unwrap_or_else(|_| "{}".to_string())
}

pub fn rejections_text(reasons: &[RejectReason]) -> String {
    reasons
        .iter()
        .map(|reason| reason.to_string())
        .collect::<Vec<_>>()
        .join("; ")
}
