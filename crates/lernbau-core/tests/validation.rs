use lernbau_core::item::{
    parse_item_batch, parse_single_item, validate_item, validate_raw, Item, RawItem, RejectReason,
};

fn raw(stem: &str, options: [&str; 4], index: i64, explanation: &str) -> RawItem {
    RawItem {
        id: "i1".to_string(),
        stem: stem.to_string(),
        options: options.iter().map(|option| option.to_string()).collect(),
        correct_index: Some(index),
        explanation: explanation.to_string(),
        difficulty: Some(1),
        source_ref: "test.txt#abs.1".to_string(),
    }
}

fn good() -> RawItem {
    raw(
        "Welche Aufgabe hat der Zellkern?",
        [
            "Er speichert die Erbinformation.",
            "Er produziert das Fett der Zelle.",
            "Er baut die Zellwand von außen.",
            "Er filtert das Wasser der Zelle.",
        ],
        0,
        "Im Zellkern liegt die DNA, also die Erbinformation.",
    )
}

#[test]
fn valid_item_passes() {
    let item = validate_raw(&good()).expect("gültiges Item");
    assert_eq!(item.correct_index, 0);
    assert_eq!(item.difficulty, 1);
    assert!(validate_item(&item).is_ok());
}

#[test]
fn correct_index_out_of_range_is_rejected() {
    let mut candidate = good();
    candidate.correct_index = Some(4);
    let reasons = validate_raw(&candidate).unwrap_err();
    assert!(reasons.contains(&RejectReason::CorrectIndexOutOfRange));

    candidate.correct_index = Some(-1);
    let reasons = validate_raw(&candidate).unwrap_err();
    assert!(reasons.contains(&RejectReason::CorrectIndexOutOfRange));

    candidate.correct_index = None;
    let reasons = validate_raw(&candidate).unwrap_err();
    assert!(reasons.contains(&RejectReason::CorrectIndexMissing));
}

#[test]
fn duplicate_options_are_rejected() {
    let candidate = raw(
        "Welche Aufgabe hat der Zellkern?",
        [
            "Er speichert die Erbinformation.",
            "Er speichert die Erbinformation.",
            "Er baut die Zellwand von außen.",
            "Er filtert das Wasser der Zelle.",
        ],
        0,
        "Im Zellkern liegt die DNA.",
    );
    let reasons = validate_raw(&candidate).unwrap_err();
    assert!(reasons.contains(&RejectReason::DuplicateOption));
}

#[test]
fn missing_explanation_is_rejected() {
    let mut candidate = good();
    candidate.explanation = "   ".to_string();
    let reasons = validate_raw(&candidate).unwrap_err();
    assert!(reasons.contains(&RejectReason::MissingExplanation));
}

#[test]
fn wrong_option_count_is_rejected() {
    let mut candidate = good();
    candidate.options.truncate(3);
    let reasons = validate_raw(&candidate).unwrap_err();
    assert!(reasons.contains(&RejectReason::WrongOptionCount));
    assert!(!reasons.contains(&RejectReason::CorrectIndexOutOfRange));
}

#[test]
fn empty_option_is_rejected() {
    let mut candidate = good();
    candidate.options[2] = "  ".to_string();
    let reasons = validate_raw(&candidate).unwrap_err();
    assert!(reasons.contains(&RejectReason::EmptyOption));
}

#[test]
fn difficulty_outside_one_to_three_is_rejected() {
    let mut candidate = good();
    candidate.difficulty = Some(0);
    let reasons = validate_raw(&candidate).unwrap_err();
    assert!(reasons.contains(&RejectReason::DifficultyOutOfRange));

    candidate.difficulty = Some(4);
    let reasons = validate_raw(&candidate).unwrap_err();
    assert!(reasons.contains(&RejectReason::DifficultyOutOfRange));

    candidate.difficulty = None;
    let reasons = validate_raw(&candidate).unwrap_err();
    assert!(reasons.contains(&RejectReason::DifficultyOutOfRange));
}

#[test]
fn negation_traps_are_rejected() {
    let candidate = raw(
        "Welche Aussage über den Zellkern ist nicht richtig?",
        [
            "Er speichert die Erbinformation.",
            "Er produziert das Fett der Zelle.",
            "Er baut die Zellwand von außen.",
            "Er filtert das Wasser der Zelle.",
        ],
        0,
        "Im Zellkern liegt die DNA.",
    );
    let reasons = validate_raw(&candidate).unwrap_err();
    assert!(reasons.contains(&RejectReason::NegationTrap));
}

#[test]
fn collective_options_are_rejected() {
    let candidate = raw(
        "Welche Aufgabe hat der Zellkern?",
        [
            "Er speichert die Erbinformation.",
            "Er produziert das Fett der Zelle.",
            "Er baut die Zellwand von außen.",
            "Alle der oben genannten",
        ],
        0,
        "Im Zellkern liegt die DNA.",
    );
    let reasons = validate_raw(&candidate).unwrap_err();
    assert!(reasons.contains(&RejectReason::AllOfTheAbove));
}

#[test]
fn long_stem_and_long_explanation_are_rejected() {
    let long_stem = "Wort ".repeat(26);
    let mut candidate = good();
    candidate.stem = format!("{}?", long_stem.trim());
    let reasons = validate_raw(&candidate).unwrap_err();
    assert!(reasons.contains(&RejectReason::StemTooLong));

    let mut candidate = good();
    candidate.explanation = "Wort ".repeat(31);
    let reasons = validate_raw(&candidate).unwrap_err();
    assert!(reasons.contains(&RejectReason::ExplanationTooLong));
}

#[test]
fn very_uneven_option_lengths_are_rejected() {
    let candidate = raw(
        "Welche Aufgabe hat der Zellkern?",
        [
            "Er speichert die Erbinformation.",
            "Fett.",
            "Er baut die Zellwand von außen.",
            "Er filtert das Wasser der Zelle.",
        ],
        0,
        "Im Zellkern liegt die DNA.",
    );
    let reasons = validate_raw(&candidate).unwrap_err();
    assert!(reasons.contains(&RejectReason::UnevenOptionLength));
}

#[test]
fn validate_item_catches_wrong_index_on_a_typed_item() {
    let item = Item {
        id: "i1".to_string(),
        stem: "Welche Aufgabe hat der Zellkern?".to_string(),
        options: vec![
            "Er speichert die Erbinformation.".to_string(),
            "Er produziert das Fett der Zelle.".to_string(),
            "Er baut die Zellwand von außen.".to_string(),
            "Er filtert das Wasser der Zelle.".to_string(),
        ],
        correct_index: 9,
        explanation: "Im Zellkern liegt die DNA.".to_string(),
        difficulty: 1,
        source_ref: "test.txt#abs.1".to_string(),
    };
    let reasons = validate_item(&item).unwrap_err();
    assert!(reasons.contains(&RejectReason::CorrectIndexOutOfRange));
}

#[test]
fn batch_parsing_reads_the_schema_and_tolerates_surrounding_prose() {
    let json = r#"```json
{"items":[{"id":"i1","stem":"Welche Aufgabe hat der Zellkern?","options":["Er speichert die Erbinformation.","Er produziert das Fett der Zelle.","Er baut die Zellwand von außen.","Er filtert das Wasser der Zelle."],"correct_index":0,"explanation":"Im Zellkern liegt die DNA.","difficulty":2,"source_ref":"test.txt#abs.1"}]}
```"#;
    let items = parse_item_batch(json).unwrap();
    assert_eq!(items.len(), 1);
    let item = validate_raw(&items[0]).unwrap();
    assert_eq!(item.difficulty, 2);
    assert_eq!(item.source_ref, "test.txt#abs.1");
}

#[test]
fn batch_parsing_rejects_answers_without_items_field() {
    let error = parse_item_batch(r#"{"aufgaben":[]}"#).unwrap_err();
    assert!(error.contains("items"), "unerwartet: {error}");
}

#[test]
fn single_item_parsing_accepts_an_object_and_a_one_item_batch() {
    let single = r#"{"id":"x","stem":"Frage?","options":["a","b","c","d"],"correct_index":0,"explanation":"weil","difficulty":1,"source_ref":"r"}"#;
    let parsed = parse_single_item(single).unwrap();
    assert_eq!(parsed.id, "x");

    let batch = r#"{"items":[{"id":"y","stem":"Frage?","options":["a","b","c","d"],"correct_index":1,"explanation":"weil","difficulty":1,"source_ref":"r"}]}"#;
    let parsed = parse_single_item(batch).unwrap();
    assert_eq!(parsed.id, "y");
}
