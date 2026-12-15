use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use anyhow::{bail, Result};
use serde_json::json;

use crate::llm::{CallKind, CompletionRequest, LlmClient};

pub const BAD_MARKER: &str = "MOCK-FALSCH";

#[derive(Clone, Debug, Default)]
pub struct Script {
    pub generate: Vec<String>,
    pub verify: Vec<String>,
    pub repair: Vec<String>,
}

pub struct MockClient {
    calls: AtomicUsize,
    requests: Mutex<Vec<CompletionRequest>>,
    counters: Mutex<[usize; 4]>,
    script: Option<Script>,
}

impl Default for MockClient {
    fn default() -> Self {
        Self::new()
    }
}

impl MockClient {
    pub fn new() -> Self {
        Self {
            calls: AtomicUsize::new(0),
            requests: Mutex::new(Vec::new()),
            counters: Mutex::new([0; 4]),
            script: None,
        }
    }

    pub fn scripted(script: Script) -> Self {
        Self {
            calls: AtomicUsize::new(0),
            requests: Mutex::new(Vec::new()),
            counters: Mutex::new([0; 4]),
            script: Some(script),
        }
    }

    pub fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    pub fn calls_of(&self, kind: CallKind) -> usize {
        let index = match kind {
            CallKind::Generate => 0,
            CallKind::Verify => 1,
            CallKind::Repair => 2,
            CallKind::Probe => 3,
        };
        self.counters
            .lock()
            .map(|counters| counters[index])
            .unwrap_or(0)
    }

    pub fn requests(&self) -> Vec<CompletionRequest> {
        self.requests
            .lock()
            .map(|requests| requests.clone())
            .unwrap_or_default()
    }

    fn next_scripted(&self, kind: CallKind, position: usize) -> Option<String> {
        let script = self.script.as_ref()?;
        let list = match kind {
            CallKind::Generate => &script.generate,
            CallKind::Verify => &script.verify,
            CallKind::Repair => &script.repair,
            CallKind::Probe => return None,
        };
        if list.is_empty() {
            return None;
        }
        Some(list[position % list.len()].clone())
    }

    fn register(&self, kind: CallKind) -> usize {
        let index = match kind {
            CallKind::Generate => 0,
            CallKind::Verify => 1,
            CallKind::Repair => 2,
            CallKind::Probe => 3,
        };
        let mut counters = self.counters.lock().unwrap_or_else(|err| err.into_inner());
        let position = counters[index];
        counters[index] += 1;
        position
    }
}

impl LlmClient for MockClient {
    fn complete(&self, req: &CompletionRequest) -> Result<String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut requests) = self.requests.lock() {
            requests.push(req.clone());
        }
        let position = self.register(req.kind);
        if req.user.contains("QUELLE-FEHLER") {
            bail!("Fixture meldet einen Fehler für diesen Abschnitt.");
        }
        if let Some(scripted) = self.next_scripted(req.kind, position) {
            return Ok(scripted);
        }
        match req.kind {
            CallKind::Generate => Ok(self.generate_fixture(req)),
            CallKind::Verify => Ok(verify_fixture(&req.user)),
            CallKind::Repair => Ok(repair_fixture(req)),
            CallKind::Probe => Ok("OK".to_string()),
        }
    }
}

fn source_ref_from(user: &str) -> String {
    user.lines()
        .find_map(|line| line.trim().strip_prefix("source_ref:"))
        .map(|value| value.trim().to_string())
        .unwrap_or_else(|| "quelle#abs.1".to_string())
}

fn difficulty_from(user: &str) -> u8 {
    user.lines()
        .find_map(|line| line.trim().strip_prefix("Schwierigkeit:"))
        .and_then(|value| value.trim().parse::<u8>().ok())
        .unwrap_or(1)
        .clamp(1, 3)
}

impl MockClient {
    fn generate_fixture(&self, req: &CompletionRequest) -> String {
        let source_ref = source_ref_from(&req.user);
        let difficulty = difficulty_from(&req.user);
        let token = self.calls.load(Ordering::SeqCst);
        let scale = ['a', 'b', 'c'];
        let topic_hint = req
            .user
            .lines()
            .find_map(|line| line.trim().strip_prefix("Abschnitt:"))
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "Grundlagen".to_string());
        let items: Vec<_> = scale
            .iter()
            .enumerate()
            .map(|(position, letter)| {
                json!({
                    "id": format!("m{token}-{position}"),
                    "stem": format!("Was gehört zum Thema {topic_hint}? ({letter})"),
                    "options": [
                        format!("Antwort {letter} eins"),
                        format!("Antwort {letter} zwei"),
                        format!("Antwort {letter} drei"),
                        format!("Antwort {letter} vier")
                    ],
                    "correct_index": position % 4,
                    "explanation": format!("Antwort {letter} eins passt, weil der Abschnitt genau das beschreibt."),
                    "difficulty": difficulty,
                    "source_ref": source_ref
                })
            })
            .collect();
        json!({ "items": items }).to_string()
    }
}

fn verify_fixture(user: &str) -> String {
    if user.contains(BAD_MARKER) {
        json!({"valid": false, "reason": "Fixture: Aufgabe passt nicht zum Abschnitt."}).to_string()
    } else {
        json!({"valid": true, "reason": "Fixture: Aufgabe ist stimmig."}).to_string()
    }
}

fn repair_fixture(req: &CompletionRequest) -> String {
    let source_ref = source_ref_from(&req.user);
    json!({
        "id": "reparatur-1",
        "stem": "Welche Aussage stimmt laut Abschnitt?",
        "options": [
            "Die erste Aussage",
            "Die zweite Aussage",
            "Die dritte Aussage",
            "Die vierte Aussage"
        ],
        "correct_index": 0,
        "explanation": "Der Abschnitt nennt die erste Aussage als richtig.",
        "difficulty": 2,
        "source_ref": source_ref
    })
    .to_string()
}
