use crate::chunk::Chunk;
use crate::item::Item;

pub const JSON_SCHEMA: &str = r#"{"items":[{"id":"string","stem":"string","options":["a","b","c","d"],"correct_index":0,"explanation":"string","difficulty":1,"source_ref":"string"}]}"#;

const RULES: &str = r#"Regeln für jede Aufgabe:
- Genau vier Optionen, genau eine davon ist eindeutig richtig.
- Distraktoren sind plausibel und ungefähr so lang wie die richtige Option.
- Keine Verneinungsfallen im Aufgabentext (Wörter wie "nicht", "kein", "außer", "falsch").
- Keine Sammeloption wie "alle der oben genannten".
- Der Aufgabentext hat höchstens 25 Wörter.
- Die Erklärung hat höchstens 30 Wörter, ruhige, kindgerechte Sprache, keine Beschämung.
- difficulty liegt zwischen 1 und 3.
- source_ref ist genau der Wert aus der Anfrage."#;

pub struct ItemRequest {
    pub count: usize,
    pub difficulty: u8,
    pub language: String,
    pub subject: String,
    pub source_ref: String,
}

pub fn generate_system(language: &str) -> String {
    format!(
        "Du baust Lernaufgaben für Kinder im Schulalter.\nSprache aller Inhalte: {language}. Die Sprache gilt auch für Optionen und Erklärungen.\nAntworte ausschließlich mit einem JSON-Objekt, ohne Prosa, ohne Code-Fences, ohne Kommentare.\nSchema:\n{JSON_SCHEMA}\n{RULES}"
    )
}

pub fn generate_user(chunk: &Chunk, request: &ItemRequest) -> String {
    let subject = if request.subject.trim().is_empty() {
        "allgemein"
    } else {
        request.subject.trim()
    };
    let heading = chunk.heading.clone().unwrap_or_default();
    format!(
        "source_ref: {source_ref}\nFach: {subject}\nSprache: {language}\nSchwierigkeit: {difficulty}\nAnzahl der Aufgaben: {count}\nAbschnitt: {heading}\n\nTextabschnitt:\n---\n{text}\n---\n\nAntworte nur mit dem JSON-Objekt. Setze in jeder Aufgabe \"source_ref\": \"{source_ref}\".",
        source_ref = request.source_ref,
        subject = subject,
        language = request.language,
        difficulty = request.difficulty,
        count = request.count,
        heading = heading,
        text = chunk.text
    )
}

pub fn verify_system() -> String {
    "Du prüfst eine Multiple-Choice-Aufgabe für Kinder.\nAntworte ausschließlich mit JSON, ohne Prosa: {\"valid\": true, \"reason\": \"kurz\"} oder {\"valid\": false, \"reason\": \"kurz\"}.\nPrüfe: genau vier Optionen; correct_index zeigt auf die einzig richtige Option; die anderen Optionen sind falsch, aber plausibel und ähnlich lang; keine doppelte Option; die Erklärung ist sachlich richtig; die Aufgabe ist mit dem Textabschnitt beantwortbar; keine Verneinungsfalle; keine Sammeloption.\nSetze valid nur dann auf true, wenn alle Punkte erfüllt sind.".to_string()
}

pub fn verify_user(item: &Item, chunk: &Chunk) -> String {
    format!(
        "source_ref: {source_ref}\n\nAufgabe:\n{item_json}\n\nTextabschnitt:\n---\n{text}\n---",
        source_ref = item.source_ref,
        item_json = crate::item::item_to_json(item),
        text = chunk.text
    )
}

pub fn repair_system(language: &str) -> String {
    format!(
        "Du reparierst genau eine Multiple-Choice-Aufgabe für Kinder.\nSprache der Inhalte: {language}.\nAntworte ausschließlich mit dem JSON-Objekt dieser einen Aufgabe, ohne Array, ohne Prosa, ohne Code-Fences.\nSchema einer Aufgabe:\n{{\"id\":\"string\",\"stem\":\"string\",\"options\":[\"a\",\"b\",\"c\",\"d\"],\"correct_index\":0,\"explanation\":\"string\",\"difficulty\":1,\"source_ref\":\"string\"}}\n{RULES}"
    )
}

pub fn repair_user(item: &Item, reason: &str, chunk: &Chunk) -> String {
    format!(
        "source_ref: {source_ref}\nBeanstandung: {reason}\n\nFehlerhafte Aufgabe:\n{item_json}\n\nTextabschnitt:\n---\n{text}\n---\n\nGib die korrigierte Aufgabe als JSON-Objekt zurück.",
        source_ref = item.source_ref,
        reason = reason,
        item_json = crate::item::item_to_json(item),
        text = chunk.text
    )
}

pub fn probe_system() -> String {
    "Antworte ausschließlich mit dem Wort OK.".to_string()
}

pub fn probe_user() -> String {
    "Verbindungstest von lernbau. Antworte mit OK.".to_string()
}
