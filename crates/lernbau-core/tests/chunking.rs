use lernbau_core::chunk::{chunk_source, estimate_tokens, normalize_text, ChunkConfig};
use lernbau_core::source::{ParsedSource, SourceKind, SourceUnit, UnitLabel};

fn source_from(units: Vec<SourceUnit>) -> ParsedSource {
    ParsedSource {
        path: "test.txt".into(),
        file_name: "test.txt".to_string(),
        kind: SourceKind::Text,
        units,
        warnings: Vec::new(),
    }
}

fn body(paragraph: usize, target_chars: usize) -> String {
    let mut text = format!("Absatz {paragraph} erklärt den Aufbau der Zelle. ");
    while text.chars().count() < target_chars {
        text.push_str("Die Membran trennt innen von außen und lässt Stoffe gezielt durch. ");
    }
    text
}

#[test]
fn estimate_tokens_counts_four_chars_per_token() {
    assert_eq!(estimate_tokens(""), 0);
    assert_eq!(estimate_tokens("abcd"), 1);
    assert_eq!(estimate_tokens(&"a".repeat(400)), 100);
    assert_eq!(estimate_tokens(&"ä".repeat(401)), 101);
}

#[test]
fn normalize_text_unifies_line_endings_and_blank_lines() {
    let raw = "Zeile eins  \r\n\r\n\r\n\r\nZeile\tzwei   mit   Abstand\r\n";
    let normalized = normalize_text(raw);
    assert_eq!(normalized, "Zeile eins\n\nZeile zwei mit Abstand");
}

#[test]
fn chunk_sizes_stay_inside_800_to_1200_tokens() {
    let units: Vec<SourceUnit> = (1..=24)
        .map(|index| SourceUnit {
            label: UnitLabel::Paragraph(index),
            text: body(index, 500),
            heading: false,
        })
        .collect();
    let source = source_from(units);
    let config = ChunkConfig::default();
    let report = chunk_source(&source, &config);

    assert!(
        report.chunks.len() >= 2,
        "zu wenige Chunks: {}",
        report.chunks.len()
    );
    assert_eq!(report.dropped_short, 0);
    for chunk in &report.chunks {
        assert!(
            chunk.approx_tokens <= config.max_tokens,
            "Chunk {} hat {} Tokens",
            chunk.id,
            chunk.approx_tokens
        );
        assert!(chunk.text.chars().count() >= config.min_chars);
    }
    assert!(
        report
            .chunks
            .iter()
            .any(|chunk| chunk.approx_tokens >= config.min_tokens),
        "kein Chunk erreicht die Untergrenze"
    );
}

#[test]
fn short_text_is_dropped_and_counted() {
    let short = "Nur ein kurzer Satz mit knapp hundert Zeichen, der unter der Grenze bleibt und deshalb wegfaellt.";
    assert!(short.chars().count() < 200);
    let source = source_from(vec![SourceUnit {
        label: UnitLabel::Paragraph(1),
        text: short.to_string(),
        heading: false,
    }]);
    let report = chunk_source(&source, &ChunkConfig::default());
    assert!(report.chunks.is_empty());
    assert_eq!(report.dropped_short, 1);
    assert!(report.dropped_chars > 0);
}

#[test]
fn headings_start_a_new_chunk_and_keep_the_reference() {
    let long_body = body(1, 6000);
    let units = vec![
        SourceUnit {
            label: UnitLabel::Paragraph(1),
            text: "## Erster Teil".to_string(),
            heading: true,
        },
        SourceUnit {
            label: UnitLabel::Paragraph(2),
            text: long_body.clone(),
            heading: false,
        },
        SourceUnit {
            label: UnitLabel::Paragraph(3),
            text: "## Zweiter Teil".to_string(),
            heading: true,
        },
        SourceUnit {
            label: UnitLabel::Paragraph(4),
            text: long_body,
            heading: false,
        },
    ];
    let source = source_from(units);
    let report = chunk_source(&source, &ChunkConfig::default());
    assert!(report.chunks.len() >= 2);
    let first = &report.chunks[0];
    assert_eq!(first.heading.as_deref(), Some("Erster Teil"));
    assert_eq!(first.source_ref, "test.txt#abs.2");
    assert!(first.text.starts_with("Erster Teil"));
    let last = report.chunks.last().unwrap();
    assert_eq!(last.heading.as_deref(), Some("Zweiter Teil"));
    assert_eq!(last.source_ref, "test.txt#abs.4");
}

#[test]
fn oversized_paragraph_is_split_at_word_boundaries() {
    let huge = body(1, 30_000);
    let source = source_from(vec![SourceUnit {
        label: UnitLabel::Paragraph(1),
        text: huge,
        heading: false,
    }]);
    let config = ChunkConfig::default();
    let report = chunk_source(&source, &config);
    assert!(report.chunks.len() >= 5);
    for chunk in &report.chunks {
        assert!(chunk.approx_tokens <= config.max_tokens);
        assert!(!chunk.text.contains("  "));
    }
}

#[test]
fn custom_config_respects_its_bounds() {
    let units: Vec<SourceUnit> = (1..=6)
        .map(|index| SourceUnit {
            label: UnitLabel::Paragraph(index),
            text: body(index, 300),
            heading: false,
        })
        .collect();
    let source = source_from(units);
    let config = ChunkConfig {
        min_tokens: 50,
        max_tokens: 100,
        min_chars: 40,
    };
    let report = chunk_source(&source, &config);
    assert!(!report.chunks.is_empty());
    for chunk in &report.chunks {
        assert!(chunk.approx_tokens <= 100, "{} Tokens", chunk.approx_tokens);
    }
}
