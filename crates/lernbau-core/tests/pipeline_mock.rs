use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;

use lernbau_core::event::Event;
use lernbau_core::llm::mock::Script;
use lernbau_core::llm::{CallKind, MockClient};
use lernbau_core::pipeline::{run, RunConfig, MAX_ITEMS};
use lernbau_core::source::SourceSpec;

fn text_source(dir: &Path, name: &str, paragraphs: usize) -> PathBuf {
    let path = dir.join(name);
    let mut body = String::new();
    for index in 0..paragraphs {
        body.push_str(&format!(
            "Absatz {index} beschreibt die Photosynthese. Die Pflanze nimmt Licht auf und baut Zucker. \
             Chlorophyll in den Blättern fängt das Licht ein. Sauerstoff entsteht dabei als Nebenprodukt. \
             Die Reaktion läuft in den Chloroplasten ab und braucht Wasser.\n\n"
        ));
    }
    std::fs::write(&path, body).unwrap();
    path
}

fn config(dir: &Path, path: PathBuf) -> RunConfig {
    RunConfig {
        sources: vec![SourceSpec {
            path,
            level: 1,
            subject: "Biologie".to_string(),
            language: "Deutsch".to_string(),
            target_items: 9,
        }],
        out_root: dir.join("out"),
        cache_dir: dir.join(".cache"),
        use_cache: false,
        cache_namespace: "test".to_string(),
        max_items: MAX_ITEMS,
        chunk: Default::default(),
        template_path: None,
        run_slug: Some("demo".to_string()),
        secret: None,
    }
}

#[test]
fn mock_run_writes_html_and_reports_a_pass_rate() {
    let dir = tempfile::tempdir().unwrap();
    let path = text_source(dir.path(), "photosynthese.txt", 40);
    let cfg = config(dir.path(), path);
    let llm = MockClient::new();
    let cancel = AtomicBool::new(false);
    let (tx, rx) = mpsc::channel();

    let outcome = run(&cfg, &llm, &cancel, Some(&tx));

    assert!(!outcome.cancelled);
    assert!(outcome.chunks_total >= 2, "zu wenige Chunks");
    assert!(
        outcome.items_passed >= 5,
        "zu wenige Items: {}",
        outcome.items_passed
    );
    assert_eq!(outcome.items_generated, outcome.items_passed);
    assert!(outcome.rejected_by_validation == 0);
    let (valid, calls) = outcome.pass_rate().expect("Pass-Rate");
    assert_eq!(valid, calls, "alle Items bestehen die Prüfung");
    assert_eq!(outcome.pass_rate_percent(), Some(100));
    assert_eq!(llm.calls_of(CallKind::Generate), outcome.chunks_total);
    assert_eq!(llm.calls(), outcome.chunks_total + outcome.items_generated);

    let output = outcome.output_path.clone().expect("Ausgabepfad");
    assert!(output.ends_with("out/demo/index.html"));
    let html = std::fs::read_to_string(&output).unwrap();
    assert!(html.contains("\"items\""));
    assert!(html.contains("lernbau.v1"));

    let events: Vec<Event> = rx.try_iter().collect();
    assert!(events
        .iter()
        .any(|event| matches!(event, Event::Progress { .. })));
    assert!(events
        .iter()
        .any(|event| matches!(event, Event::Finished(_))));
    assert!(events
        .iter()
        .any(|event| matches!(event, Event::ItemDone { passed: true, .. })));
}

#[test]
fn second_run_uses_the_cache_and_needs_no_client_call() {
    let dir = tempfile::tempdir().unwrap();
    let path = text_source(dir.path(), "photosynthese.txt", 20);
    let mut cfg = config(dir.path(), path);
    cfg.use_cache = true;

    let first = MockClient::new();
    let cancel = AtomicBool::new(false);
    let outcome_one = run(&cfg, &first, &cancel, None);
    assert!(first.calls() > 0);
    assert!(
        outcome_one.chunks_total > 0,
        "die Quelle ergab keinen Chunk"
    );

    let second = MockClient::new();
    let outcome_two = run(&cfg, &second, &cancel, None);
    assert_eq!(second.calls(), 0, "Cache hätte alle Calls abfangen müssen");
    assert_eq!(outcome_one.items_passed, outcome_two.items_passed);
    assert!(outcome_two.output_path.is_some());
}

#[test]
fn cancel_before_start_stops_without_output() {
    let dir = tempfile::tempdir().unwrap();
    let path = text_source(dir.path(), "quelle.txt", 10);
    let cfg = config(dir.path(), path);
    let llm = MockClient::new();
    let cancel = AtomicBool::new(true);
    let outcome = run(&cfg, &llm, &cancel, None);
    assert!(outcome.cancelled);
    assert!(outcome.output_path.is_none());
    assert_eq!(llm.calls(), 0);
}

#[test]
fn chunk_errors_are_collected_and_the_run_continues() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fehler.txt");
    let mut body = String::new();
    for index in 0..40 {
        body.push_str(&format!(
            "QUELLE-FEHLER Absatz {index} mit genug Text für einen Abschnitt. Die Zelle teilt sich und \
             gibt Erbinformation weiter. Dabei entstehen zwei gleiche Tochterzellen.\n\n"
        ));
    }
    std::fs::write(&path, body).unwrap();
    let cfg = config(dir.path(), path);
    let llm = MockClient::new();
    let cancel = AtomicBool::new(false);
    let outcome = run(&cfg, &llm, &cancel, None);

    assert!(
        !outcome.chunk_errors.is_empty(),
        "Fehler wurden nicht gesammelt"
    );
    assert!(outcome.chunk_errors[0]
        .reason
        .contains("Fixture meldet einen Fehler"));
    assert!(
        outcome.items_passed == 0,
        "ohne Generate-Antwort kann kein Item entstehen"
    );
    assert!(outcome.output_path.is_none());
}

#[test]
fn rejected_items_are_counted_and_do_not_reach_the_player() {
    let dir = tempfile::tempdir().unwrap();
    let path = text_source(dir.path(), "quelle.txt", 6);
    let cfg = config(dir.path(), path);
    let generate = r#"{"items":[
        {"id":"gut","stem":"Welche Aufgabe hat der Zellkern?","options":["Er speichert die Erbinformation.","Er produziert das Fett der Zelle.","Er baut die Zellwand von außen.","Er filtert das Wasser der Zelle."],"correct_index":0,"explanation":"Im Zellkern liegt die DNA.","difficulty":1,"source_ref":"x"},
        {"id":"falscher-index","stem":"Was macht der Zellkern?","options":["Speichern","Teilen","Atmen","Wachsen"],"correct_index":9,"explanation":"Er speichert die DNA.","difficulty":1,"source_ref":"x"},
        {"id":"doppelt","stem":"Was macht der Zellkern?","options":["Speichern","Speichern","Atmen","Wachsen"],"correct_index":0,"explanation":"Er speichert die DNA.","difficulty":1,"source_ref":"x"},
        {"id":"ohne-erklaerung","stem":"Was macht der Zellkern?","options":["Speichern","Teilen","Atmen","Wachsen"],"correct_index":0,"explanation":"","difficulty":1,"source_ref":"x"}
    ]}"#;
    let llm = MockClient::scripted(Script {
        generate: vec![generate.to_string()],
        ..Script::default()
    });
    let cancel = AtomicBool::new(false);
    let outcome = run(&cfg, &llm, &cancel, None);

    assert_eq!(outcome.chunks_total, 1);
    assert_eq!(outcome.rejected_by_validation, 3);
    assert_eq!(outcome.items_generated, 4);
    assert_eq!(outcome.items_passed, 1);
    let html = std::fs::read_to_string(outcome.output_path.unwrap()).unwrap();
    assert!(html.contains("\"id\":\"gut\""));
    assert!(!html.contains("falscher-index"));
}

#[test]
fn rejected_item_is_repaired_once_and_then_passes() {
    let dir = tempfile::tempdir().unwrap();
    let path = text_source(dir.path(), "quelle.txt", 6);
    let cfg = config(dir.path(), path);
    let generate = r#"{"items":[{"id":"kandidat","stem":"Welche Aufgabe hat der Zellkern?","options":["Er speichert die Erbinformation.","Er produziert das Fett der Zelle.","Er baut die Zellwand von außen.","Er filtert das Wasser der Zelle."],"correct_index":0,"explanation":"Im Zellkern liegt die DNA.","difficulty":1,"source_ref":"x"}]}"#;
    let repair = r#"{"id":"kandidat","stem":"Welche Aufgabe hat der Zellkern?","options":["Er speichert die Erbinformation.","Er produziert das Fett der Zelle.","Er baut die Zellwand von außen.","Er filtert das Wasser der Zelle."],"correct_index":1,"explanation":"Der Zellkern speichert die Erbinformation.","difficulty":1,"source_ref":"x"}"#;
    let llm = MockClient::scripted(Script {
        generate: vec![generate.to_string()],
        verify: vec![
            r#"{"valid":false,"reason":"Falsche Option markiert."}"#.to_string(),
            r#"{"valid":true,"reason":"Jetzt stimmig."}"#.to_string(),
        ],
        repair: vec![repair.to_string()],
    });
    let cancel = AtomicBool::new(false);
    let outcome = run(&cfg, &llm, &cancel, None);

    assert_eq!(outcome.chunks_total, 1);
    assert_eq!(outcome.repairs, 1);
    assert_eq!(outcome.items_passed, 1);
    assert_eq!(outcome.verify_calls, 1);
    assert_eq!(outcome.verify_valid, 1);
    assert_eq!(outcome.pass_rate(), Some((1, 1)));
    assert_eq!(
        llm.calls_of(CallKind::Verify),
        2,
        "erst Prüfung, dann Nachprüfung"
    );
    assert_eq!(llm.calls_of(CallKind::Repair), 1);
}

#[test]
fn item_that_stays_invalid_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let path = text_source(dir.path(), "quelle.txt", 6);
    let cfg = config(dir.path(), path);
    let generate = r#"{"items":[{"id":"kandidat","stem":"Welche Aufgabe hat der Zellkern?","options":["Er speichert die Erbinformation.","Er produziert das Fett der Zelle.","Er baut die Zellwand von außen.","Er filtert das Wasser der Zelle."],"correct_index":0,"explanation":"Im Zellkern liegt die DNA.","difficulty":1,"source_ref":"x"}]}"#;
    let llm = MockClient::scripted(Script {
        generate: vec![generate.to_string()],
        verify: vec![r#"{"valid":false,"reason":"Passt nicht."}"#.to_string()],
        repair: vec![generate.to_string()],
    });
    let cancel = AtomicBool::new(false);
    let outcome = run(&cfg, &llm, &cancel, None);

    assert_eq!(outcome.chunks_total, 1);
    assert_eq!(outcome.items_passed, 0);
    assert_eq!(outcome.repairs, 1);
    assert_eq!(outcome.verify_valid, 0);
    assert_eq!(outcome.verify_calls, 1);
    assert_eq!(outcome.pass_rate(), Some((0, 1)));
    assert!(outcome.output_path.is_none());
}

#[test]
fn the_item_cap_stops_the_run() {
    let dir = tempfile::tempdir().unwrap();
    let path = text_source(dir.path(), "quelle.txt", 40);
    let mut cfg = config(dir.path(), path);
    cfg.max_items = 3;
    let llm = MockClient::new();
    let cancel = AtomicBool::new(false);
    let outcome = run(&cfg, &llm, &cancel, None);
    assert_eq!(outcome.items_passed, 3);
    assert_eq!(outcome.items_generated, 3);
}

#[test]
fn below_five_items_are_flagged() {
    let dir = tempfile::tempdir().unwrap();
    let path = text_source(dir.path(), "quelle.txt", 40);
    let mut cfg = config(dir.path(), path);
    cfg.max_items = 2;
    let llm = MockClient::new();
    let cancel = AtomicBool::new(false);
    let outcome = run(&cfg, &llm, &cancel, None);
    assert_eq!(outcome.items_passed, 2);
    assert!(outcome.below_five);
    assert!(outcome.output_path.is_some());
}

#[test]
fn missing_source_is_reported_but_does_not_abort_the_run() {
    let dir = tempfile::tempdir().unwrap();
    let good = text_source(dir.path(), "gut.txt", 30);
    let missing = dir.path().join("fehlt.txt");
    let mut cfg = config(dir.path(), good);
    cfg.sources.push(SourceSpec::new(missing));
    let llm = MockClient::new();
    let cancel = AtomicBool::new(false);
    let outcome = run(&cfg, &llm, &cancel, None);
    assert_eq!(outcome.sources.len(), 2);
    assert!(outcome
        .chunk_errors
        .iter()
        .any(|error| error.reason.contains("nicht lesbar")));
    assert!(outcome.items_passed >= 5);
}

struct GateClient {
    release: std::sync::Mutex<mpsc::Receiver<()>>,
    calls: std::sync::atomic::AtomicUsize,
}

impl lernbau_core::llm::LlmClient for GateClient {
    fn complete(&self, _req: &lernbau_core::llm::CompletionRequest) -> anyhow::Result<String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let release = self.release.lock().unwrap();
        let _ = release.recv_timeout(std::time::Duration::from_secs(10));
        Ok(r#"{"items":[]}"#.to_string())
    }
}

#[test]
fn abort_during_a_call_ends_the_run_without_a_freeze() {
    use std::sync::Arc;

    let dir = tempfile::tempdir().unwrap();
    let path = text_source(dir.path(), "quelle.txt", 40);
    let cfg = config(dir.path(), path);
    let (release_tx, release_rx) = mpsc::channel();
    let client = GateClient {
        release: std::sync::Mutex::new(release_rx),
        calls: std::sync::atomic::AtomicUsize::new(0),
    };
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_run = Arc::clone(&cancel);
    let (tx, rx) = mpsc::channel();

    let handle = std::thread::spawn(move || run(&cfg, &client, &cancel_run, Some(&tx)));

    let mut saw_progress = false;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while std::time::Instant::now() < deadline {
        match rx.recv_timeout(std::time::Duration::from_secs(10)) {
            Ok(Event::Progress { .. }) => {
                saw_progress = true;
                break;
            }
            Ok(_) => continue,
            Err(_) => break,
        }
    }
    assert!(saw_progress, "der Lauf meldete keinen Fortschritt");
    cancel.store(true, Ordering::SeqCst);
    release_tx.send(()).expect("Freigabe nicht zustellbar");

    let outcome = handle.join().expect("Worker-Thread lief nicht durch");
    assert!(outcome.cancelled, "Abbruch wurde nicht übernommen");
    assert!(outcome.output_path.is_none());
}
