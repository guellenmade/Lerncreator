use lernbau_core::item::Item;
use lernbau_core::render::{render_player, template_source, PlayerMeta};

fn item_with(stem: &str, explanation: &str) -> Item {
    Item {
        id: "i1".to_string(),
        stem: stem.to_string(),
        options: vec![
            "Er speichert die Erbinformation.".to_string(),
            "Er produziert das Fett der Zelle.".to_string(),
            "Er baut die Zellwand von außen.".to_string(),
            "Er filtert das Wasser der Zelle.".to_string(),
        ],
        correct_index: 0,
        explanation: explanation.to_string(),
        difficulty: 2,
        source_ref: "test.txt#abs.3".to_string(),
    }
}

fn render(items: &[Item]) -> String {
    let meta = PlayerMeta {
        title: "Lernbau: Biologie".to_string(),
        source_note: "biologie.txt".to_string(),
        language: "Deutsch".to_string(),
        generated_at: String::new(),
    };
    render_player(items, &meta, &template_source(None)).expect("Template rendert")
}

#[test]
fn closing_tags_in_content_are_escaped_for_the_json_block() {
    let item = item_with(
        "Was steht im Skript zu </script><b>Text</b>?",
        "Das Skript nennt </script> als Beispiel.",
    );
    let html = render(&[item]);

    let start = html.find(r#"id="lern-data">"#).expect("Datenblock fehlt");
    let data_start = start + r#"id="lern-data">"#.len();
    let data_end = html[data_start..]
        .find("</script>")
        .map(|offset| data_start + offset)
        .expect("Datenblock endet");
    let data = &html[data_start..data_end];

    assert!(
        !data.contains("</"),
        "im Datenblock steht ein unescaptes </: {data}"
    );
    assert!(
        data.contains(r"<\/script>"),
        "die Escape-Sequenz fehlt: {data}"
    );
}

#[test]
fn player_is_offline_and_without_external_assets() {
    let html = render(&[item_with("Frage?", "Weil es so ist.")]);
    for forbidden in [
        "http://",
        "https://",
        "<link ",
        "<script src",
        "@import",
        "fonts.googleapis",
        "cdn.",
    ] {
        assert!(
            !html.contains(forbidden),
            "verbotene Referenz im HTML: {forbidden}"
        );
    }
}

#[test]
fn player_contains_language_landmarks_and_the_data_block() {
    let html = render(&[item_with("Frage?", "Weil es so ist.")]);
    assert!(html.starts_with("<!DOCTYPE html>"));
    assert!(html.contains(r#"<html lang="de">"#));
    assert!(html.contains("<title>Lernbau: Biologie</title>"));
    assert!(html.contains("<header"));
    assert!(html.contains("<main>"));
    assert!(html.contains("<footer"));
    assert!(html.contains("<h1>Lernbau</h1>"));
    assert!(html.contains(r#"<script type="application/json" id="lern-data">"#));
    assert!(html.contains("\"items\""));
    assert!(html.contains("\"source_ref\":\"test.txt#abs.3\""));
    assert!(html.contains("localStorage"));
}

#[test]
fn empty_item_list_still_renders_a_valid_document() {
    let html = render(&[]);
    assert!(html.contains("\"items\":[]"));
    assert!(html.contains("Noch keine Karten"));
}

#[test]
fn template_can_be_loaded_from_disk() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("player.html.tmpl");
    std::fs::write(
        &path,
        "<html><body>{{ title }}{{ data_json }}</body></html>",
    )
    .unwrap();
    let template = template_source(Some(&path));
    let meta = PlayerMeta::default();
    let html = render_player(&[item_with("Frage?", "Weil.")], &meta, &template).unwrap();
    assert!(!html.contains("<!--"));
    assert!(html.contains("Lernbau"));
    assert!(html.contains("Frage?"));
}
