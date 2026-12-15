use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::thread;

use lernbau_core::error::german_message;
use lernbau_core::event::{Event, Outcome};
use lernbau_core::llm::OpenAiCompat;
use lernbau_core::pipeline::{run, RunConfig};

use eframe::egui;

use crate::logfile;

pub struct RunRequest {
    pub config: RunConfig,
    pub base_url: String,
    pub model: String,
    pub api_key: String,
}

pub struct RunHandle {
    pub rx: Receiver<Event>,
    pub cancel: Arc<AtomicBool>,
    pub join: Option<thread::JoinHandle<()>>,
}

pub fn spawn_run(ctx: egui::Context, request: RunRequest) -> RunHandle {
    let (app_tx, app_rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_worker = Arc::clone(&cancel);
    let forward_ctx = ctx.clone();

    let join = thread::spawn(move || {
        let (inner_tx, inner_rx) = mpsc::channel::<Event>();
        let forward_tx = app_tx.clone();
        let forwarder = thread::spawn(move || {
            for event in inner_rx {
                if forward_tx.send(event).is_err() {
                    break;
                }
                forward_ctx.request_repaint();
            }
        });

        let client = match OpenAiCompat::new(&request.base_url, &request.model, &request.api_key) {
            Ok(client) => client,
            Err(err) => {
                let message = german_message(&err);
                logfile::append(&format!("Lauf nicht gestartet: {message}"));
                let _ = inner_tx.send(Event::Failed(message));
                drop(inner_tx);
                let _ = forwarder.join();
                return;
            }
        };

        let outcome: Outcome = run(&request.config, &client, &cancel_worker, Some(&inner_tx));
        logfile::append(&summary_line(&outcome));
        drop(inner_tx);
        let _ = forwarder.join();
    });

    RunHandle {
        rx: app_rx,
        cancel,
        join: Some(join),
    }
}

pub fn spawn_probe(
    ctx: egui::Context,
    base_url: String,
    model: String,
    api_key: String,
) -> Receiver<Result<String, String>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let result = match OpenAiCompat::new(&base_url, &model, &api_key) {
            Ok(client) => client.probe().map_err(|err| german_message(&err)),
            Err(err) => Err(german_message(&err)),
        };
        match &result {
            Ok(_) => logfile::append("Verbindungstest erfolgreich."),
            Err(message) => logfile::append(&format!("Verbindungstest fehlgeschlagen: {message}")),
        }
        let _ = tx.send(result);
        ctx.request_repaint();
    });
    rx
}

pub fn summary_line(outcome: &Outcome) -> String {
    let pass = outcome
        .pass_rate()
        .map(|(valid, calls)| format!("{valid} von {calls}"))
        .unwrap_or_else(|| "keine Prüfung".to_string());
    match &outcome.output_path {
        Some(path) => format!(
            "Lauf fertig: {} Items, {} Chunks ({} verworfen), Pass-Rate {pass}, {} Fehler, {} Reparaturen, Datei {}.",
            outcome.items_passed,
            outcome.chunks_total,
            outcome.chunks_dropped_short,
            outcome.chunk_errors.len(),
            outcome.repairs,
            path.display()
        ),
        None => format!(
            "Lauf ohne Ergebnis: {} Items, {} Fehler{}",
            outcome.items_passed,
            outcome.chunk_errors.len(),
            if outcome.cancelled { ", abgebrochen" } else { "" }
        ),
    }
}

pub fn cancel(handle: &RunHandle) {
    handle.cancel.store(true, Ordering::SeqCst);
}
