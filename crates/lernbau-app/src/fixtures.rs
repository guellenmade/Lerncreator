use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;

use lernbau_core::event::{Event, Outcome};
use lernbau_core::llm::mock::Script;
use lernbau_core::llm::MockClient;
use lernbau_core::pipeline::{run, RunConfig};
use lernbau_core::source::SourceSpec;

use crate::logfile;

pub const FIXTURE_ENV: &str = "LERNBAU_OFFLINE_FIXTURES";

pub const DEMO_SOURCE: &str = "Photosynthese

Die Photosynthese ist der Weg, auf dem Pflanzen Lichtenergie in chemische Energie umwandeln. Sie läuft in den Chloroplasten ab, kleinen grünen Organellen in den Blattzellen. Dort sitzt der Farbstoff Chlorophyll, der rotes und blaues Licht aufnimmt. Grünes Licht wird kaum geschluckt, deshalb erscheinen Blätter grün.

Für den Aufbau von Zucker braucht die Pflanze zwei Bausteine: Wasser und Kohlenstoffdioxid. Das Wasser holt sie über die Wurzeln aus dem Boden und leitet es durch feine Leitungsbahnen bis in die Blätter. Das Kohlenstoffdioxid nimmt sie über kleine Öffnungen in der Blattoberfläche aus der Luft auf. Diese Öffnungen heißen Spaltöffnungen und lassen sich öffnen und schließen.

Mit der Energie des Lichts zerlegt die Pflanze das Wasser in seine Bestandteile. Der Sauerstoff wird als Nebenprodukt an die Luft abgegeben, der Wasserstoff wird für den Aufbau des Zuckers gebraucht. Aus Kohlenstoffdioxid und Wasserstoff entsteht Traubenzucker. Diese Reaktion nennen Fachleute Lichtreaktion, der zweite Teil heißt Calvin-Zyklus.

Der gewonnene Zucker ist Nahrung und Baustoff zugleich. Die Pflanze speichert einen Teil davon als Stärke in den Blättern, einen anderen Teil nutzt sie für Wachstum. Tiere und Menschen bekommen die Energie über die Nahrungskette zurück. Jede Nahrungskette beginnt letztlich bei der Photosynthese.

Im Herbst stellt die Pflanze die Photosynthese ein. Das Chlorophyll wird abgebaut, und andere Blattfarbstoffe werden sichtbar. Das erklärt die gelben und roten Blätter. Ohne Licht kann die Pflanze keinen Zucker aufbauen, deshalb wächst sie im Dunkeln nicht weiter und verbraucht langsam ihre Vorräte.
";

pub const DEMO_ITEMS: &str = r#"{"items":[
{"id":"demo-1","stem":"Wozu braucht die Pflanze Licht bei der Photosynthese?","options":["Um Zucker aufzubauen.","Um Wasser zu speichern.","Um Erde aufzunehmen.","Um Wärme zu erzeugen."],"correct_index":0,"explanation":"Das Licht liefert die Energie, mit der die Pflanze Zucker aufbaut.","difficulty":1,"source_ref":"demo.txt#abs.1"},
{"id":"demo-2","stem":"Wo läuft die Photosynthese in der Zelle ab?","options":["In den Mitochondrien.","In den Chloroplasten.","Im Zellkern der Zelle.","In der Vakuole selbst."],"correct_index":1,"explanation":"In den Chloroplasten sitzt das Chlorophyll, dort entsteht der Zucker.","difficulty":1,"source_ref":"demo.txt#abs.1"},
{"id":"demo-3","stem":"Welcher Stoff entsteht bei der Photosynthese als Nebenprodukt?","options":["Kohlenstoff","Wasserstoff","Sauerstoff","Stickstoff"],"correct_index":2,"explanation":"Die Pflanze gibt Sauerstoff an die Luft ab, Tiere und Menschen atmen ihn.","difficulty":1,"source_ref":"demo.txt#abs.2"},
{"id":"demo-4","stem":"Was nimmt die Pflanze für die Photosynthese aus der Luft auf?","options":["Sauerstoffgas","Wasserdampf","Stickstoffgas","Kohlenstoffdioxid"],"correct_index":3,"explanation":"Kohlenstoffdioxid kommt über die Spaltöffnungen ins Blatt und wird zu Zucker.","difficulty":1,"source_ref":"demo.txt#abs.2"},
{"id":"demo-5","stem":"Welche Farbe hat der Blattfarbstoff Chlorophyll?","options":["Blau","Grün","Rot","Gelb"],"correct_index":1,"explanation":"Chlorophyll schluckt rotes und blaues Licht, deshalb wirken Blätter grün.","difficulty":1,"source_ref":"demo.txt#abs.1"},
{"id":"demo-6","stem":"Was holt die Pflanze über die Wurzeln aus dem Boden?","options":["Wasser für den Zuckerbau","Salz für den Zuckerbau","Sand für den Zuckerbau","Steine für den Zuckerbau"],"correct_index":0,"explanation":"Wasser steigt durch die Leitungsbahnen bis in die Blätter.","difficulty":1,"source_ref":"demo.txt#abs.2"},
{"id":"demo-7","stem":"Warum sind Blätter im Herbst oft gelb?","options":["Das Chlorophyll wird abgebaut.","Das Chlorophyll wird verstärkt.","Das Chlorophyll bleibt erhalten.","Das Chlorophyll wird neu gebildet."],"correct_index":0,"explanation":"Im Herbst baut die Pflanze den grünen Farbstoff ab, andere Farbstoffe werden sichtbar.","difficulty":2,"source_ref":"demo.txt#abs.5"},
{"id":"demo-8","stem":"Welche Bilanz beschreibt die Photosynthese am treffendsten?","options":["Aus Wasser und Kohlenstoffdioxid wird Zucker.","Aus Zucker und Sauerstoff wird Wasser.","Aus Zucker und Wasser wird Sauerstoff.","Aus Licht und Wasser wird Kohlenstoffdioxid."],"correct_index":0,"explanation":"Die Pflanze baut aus Wasser und Kohlenstoffdioxid mit Lichtenergie Zucker auf.","difficulty":3,"source_ref":"demo.txt#abs.3"}
]}"#;

pub fn enabled() -> bool {
    match std::env::var(FIXTURE_ENV) {
        Ok(value) => {
            let value = value.trim().to_ascii_lowercase();
            value == "1" || value == "true" || value == "yes"
        }
        Err(_) => false,
    }
}

pub fn demo_config(cache_dir: PathBuf, source_path: PathBuf) -> RunConfig {
    RunConfig {
        sources: vec![SourceSpec {
            path: source_path,
            level: 1,
            subject: "Biologie".to_string(),
            language: "Deutsch".to_string(),
            target_items: 8,
        }],
        out_root: PathBuf::from("out"),
        cache_dir,
        use_cache: false,
        cache_namespace: "fixtures".to_string(),
        max_items: 300,
        chunk: Default::default(),
        template_path: None,
        run_slug: Some("demo".to_string()),
        secret: None,
    }
}

pub fn fixture_client() -> MockClient {
    MockClient::scripted(Script {
        generate: vec![DEMO_ITEMS.to_string()],
        verify: vec![r#"{"valid": true, "reason": "Fixture-Aufgabe ist stimmig."}"#.to_string()],
        repair: Vec::new(),
    })
}

pub fn run_headless() -> i32 {
    logfile::append("Fixture-Lauf ohne Netzwerk gestartet.");

    let cache_dir = PathBuf::from(".cache");
    if let Err(err) = fs::create_dir_all(&cache_dir) {
        println!("FEHLER: Cache-Ordner .cache nicht anlegbar: {err}");
        return 1;
    }
    let source_path = cache_dir.join("demo-quelle.txt");
    if let Err(err) = fs::write(&source_path, DEMO_SOURCE) {
        println!("FEHLER: Demo-Quelle nicht schreibbar: {err}");
        return 1;
    }

    let config = demo_config(cache_dir, source_path);
    let client = fixture_client();
    let cancel = AtomicBool::new(false);
    let (tx, rx) = mpsc::channel();
    let outcome = run(&config, &client, &cancel, Some(&tx));
    drop(tx);

    let mut log_lines = Vec::new();
    for event in rx.try_iter() {
        if let Event::Log(line) = event {
            log_lines.push(line);
        }
    }
    for line in &log_lines {
        println!("{}", logfile::line(line));
    }
    report(&outcome)
}

fn report(outcome: &Outcome) -> i32 {
    match &outcome.output_path {
        Some(path) => {
            let pass = outcome
                .pass_rate()
                .map(|(valid, calls)| format!("{valid} von {calls}"))
                .unwrap_or_else(|| "keine Prüfung".to_string());
            let text = format!(
                "Fixture-Lauf fertig: {} Items, {} Chunks, Pass-Rate {pass}, Datei {}. Kein Netzwerkcall, kein Key.",
                outcome.items_passed,
                outcome.chunks_total,
                path.display()
            );
            println!("{text}");
            logfile::append(&text);
            if outcome.items_passed < 5 {
                println!(
                    "FEHLER: unter 5 Items im Demo-Lauf ({}). Das verletzt die Definition of Done.",
                    outcome.items_passed
                );
                1
            } else {
                0
            }
        }
        None => {
            let text = format!(
                "Fixture-Lauf gescheitert: {} Fehler, {} Items.",
                outcome.chunk_errors.len(),
                outcome.items_passed
            );
            println!("{text}");
            for error in &outcome.chunk_errors {
                println!("  {}: {}", error.source_ref, error.reason);
            }
            logfile::append(&text);
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lernbau_core::item::{parse_item_batch, validate_raw};

    #[test]
    fn demo_items_are_valid_for_the_player() {
        let items = parse_item_batch(DEMO_ITEMS).expect("Fixture-JSON lesbar");
        assert!(items.len() >= 5);
        for raw in &items {
            let item = validate_raw(raw).unwrap_or_else(|reasons| {
                panic!("Fixture-Item {} ist ungültig: {reasons:?}", raw.id)
            });
            assert!(item.correct_index < item.options.len());
        }
    }

    #[test]
    fn demo_source_fits_into_a_single_chunk() {
        use lernbau_core::chunk::{chunk_source, ChunkConfig};
        use lernbau_core::source::{ParsedSource, SourceKind, SourceUnit, UnitLabel};

        let units: Vec<SourceUnit> = DEMO_SOURCE
            .split("\n\n")
            .enumerate()
            .filter(|(_, block)| !block.trim().is_empty())
            .map(|(index, block)| SourceUnit {
                label: UnitLabel::Paragraph(index + 1),
                text: block.trim().to_string(),
                heading: false,
            })
            .collect();
        let source = ParsedSource {
            path: "demo.txt".into(),
            file_name: "demo.txt".to_string(),
            kind: SourceKind::Text,
            units,
            warnings: Vec::new(),
        };
        let report = chunk_source(&source, &ChunkConfig::default());
        assert_eq!(
            report.chunks.len(),
            1,
            "Demo-Quelle soll genau einen Chunk haben"
        );
        assert!(report.chunks[0].text.chars().count() >= 200);
    }
}
