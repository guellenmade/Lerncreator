use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::time::Instant;

use crate::cache::{Cache, CachingClient};
use crate::chunk::{chunk_source, Chunk, ChunkConfig};
use crate::error::german_message;
use crate::event::{DroppedChunk, Event, Outcome, SourceOutcome};
use crate::item::{parse_item_batch, rejections_text, validate_raw};
use crate::llm::{redact, CallKind, CompletionRequest, LlmClient};
use crate::prompt::{self, ItemRequest};
use crate::render::{self, PlayerMeta};
use crate::source::{parse_file, ParsedSource, SourceSpec};
use crate::verify::verify_item;

pub const MAX_ITEMS: usize = 300;
pub const MAX_ITEMS_PER_CHUNK: usize = 5;

#[derive(Clone, Debug)]
pub struct RunConfig {
    pub sources: Vec<SourceSpec>,
    pub out_root: PathBuf,
    pub cache_dir: PathBuf,
    pub use_cache: bool,
    pub cache_namespace: String,
    pub max_items: usize,
    pub chunk: ChunkConfig,
    pub template_path: Option<PathBuf>,
    pub run_slug: Option<String>,
    pub secret: Option<String>,
}

impl Default for RunConfig {
    fn default() -> Self {
        Self {
            sources: Vec::new(),
            out_root: PathBuf::from("out"),
            cache_dir: PathBuf::from(".cache"),
            use_cache: true,
            cache_namespace: String::new(),
            max_items: MAX_ITEMS,
            chunk: ChunkConfig::default(),
            template_path: None,
            run_slug: None,
            secret: None,
        }
    }
}

impl RunConfig {
    fn scrub(&self, text: &str) -> String {
        match self.secret.as_deref() {
            Some(secret) => redact(text, secret),
            None => text.to_string(),
        }
    }
}

fn emit(tx: Option<&Sender<Event>>, event: Event) {
    if let Some(tx) = tx {
        let _ = tx.send(event);
    }
}

fn log(tx: Option<&Sender<Event>>, message: impl Into<String>) {
    emit(tx, Event::Log(message.into()));
}

fn items_per_chunk(target: usize, chunks: usize) -> usize {
    if chunks == 0 {
        return 1;
    }
    target.div_ceil(chunks).clamp(1, MAX_ITEMS_PER_CHUNK)
}

pub fn run(
    config: &RunConfig,
    llm: &dyn LlmClient,
    cancel: &AtomicBool,
    tx: Option<&Sender<Event>>,
) -> Outcome {
    let started = Instant::now();
    let cache = Cache::new(config.cache_dir.clone());
    let llm = CachingClient::new(llm, &cache, &config.cache_namespace, config.use_cache);
    let llm: &dyn LlmClient = &llm;
    let mut outcome = Outcome::default();
    let mut items: Vec<crate::item::Item> = Vec::new();
    let mut chunks_done = 0usize;

    for spec in &config.sources {
        if cancel.load(Ordering::SeqCst) {
            outcome.cancelled = true;
            log(tx, "Abgebrochen vor der nächsten Quelle.");
            break;
        }
        let file_name = spec.file_name();
        log(tx, format!("Quelle wird gelesen: {file_name}"));
        let parsed = match parse_file(&spec.path) {
            Ok(parsed) => parsed,
            Err(err) => {
                let message = config.scrub(&german_message(&err));
                log(tx, format!("{file_name}: {message}"));
                outcome.chunk_errors.push(DroppedChunk {
                    source_ref: file_name.clone(),
                    reason: message,
                });
                outcome.sources.push(SourceOutcome {
                    name: file_name,
                    ..SourceOutcome::default()
                });
                continue;
            }
        };
        for warning in &parsed.warnings {
            log(tx, config.scrub(warning));
            outcome.warnings.push(warning.clone());
        }
        let report = chunk_source(&parsed, &config.chunk);
        outcome.chunks_dropped_short += report.dropped_short;
        outcome.chunks_total += report.chunks.len();
        if report.dropped_short > 0 {
            log(
                tx,
                format!(
                    "{file_name}: {} Abschnitt(e) unter {} Zeichen verworfen.",
                    report.dropped_short, config.chunk.min_chars
                ),
            );
        }
        log(
            tx,
            format!(
                "{file_name}: {} Abschnitt(e) mit {} bis {} Tokens geschnitten.",
                report.chunks.len(),
                config.chunk.min_tokens,
                config.chunk.max_tokens
            ),
        );

        let mut source_outcome = SourceOutcome {
            name: file_name.clone(),
            chunks: report.chunks.len(),
            chunks_dropped: report.dropped_short,
            ..SourceOutcome::default()
        };
        let per_chunk = items_per_chunk(spec.target_items, report.chunks.len());

        emit(
            tx,
            Event::Progress {
                chunks_done,
                chunks_total: outcome.chunks_total,
                items_generated: outcome.items_generated,
                items_passed: outcome.items_passed,
                chunks_dropped: outcome.chunks_dropped_short,
                source_name: file_name.clone(),
            },
        );

        for chunk in &report.chunks {
            if cancel.load(Ordering::SeqCst) {
                outcome.cancelled = true;
                log(tx, "Abgebrochen vor dem nächsten Abschnitt.");
                break;
            }
            if items.len() >= config.max_items {
                log(
                    tx,
                    format!(
                        "Deckel erreicht: {} Items. Der Rest wird übersprungen.",
                        config.max_items
                    ),
                );
                break;
            }
            let request = CompletionRequest::new(
                CallKind::Generate,
                prompt::generate_system(&spec.language),
                prompt::generate_user(
                    chunk,
                    &ItemRequest {
                        count: per_chunk,
                        difficulty: spec.level.clamp(1, 3),
                        language: spec.language.clone(),
                        subject: spec.subject.clone(),
                        source_ref: chunk.source_ref.clone(),
                    },
                ),
            )
            .with_temperature(0.4);
            let raw = match llm.complete(&request) {
                Ok(raw) => raw,
                Err(err) => {
                    let message = config.scrub(&german_message(&err));
                    log(tx, format!("{}: {message}", chunk.source_ref));
                    outcome.chunk_errors.push(DroppedChunk {
                        source_ref: chunk.source_ref.clone(),
                        reason: message,
                    });
                    chunks_done += 1;
                    emit(
                        tx,
                        Event::Progress {
                            chunks_done,
                            chunks_total: outcome.chunks_total,
                            items_generated: outcome.items_generated,
                            items_passed: outcome.items_passed,
                            chunks_dropped: outcome.chunks_dropped_short,
                            source_name: file_name.clone(),
                        },
                    );
                    continue;
                }
            };
            let raw_items = match parse_item_batch(&raw) {
                Ok(raw_items) => raw_items,
                Err(message) => {
                    let message = config.scrub(&message);
                    log(tx, format!("{}: {message}", chunk.source_ref));
                    outcome.chunk_errors.push(DroppedChunk {
                        source_ref: chunk.source_ref.clone(),
                        reason: message,
                    });
                    chunks_done += 1;
                    continue;
                }
            };
            outcome.items_generated += raw_items.len();
            source_outcome.items_generated += raw_items.len();
            log(
                tx,
                format!(
                    "{}: {} Aufgabe(n) erzeugt.",
                    chunk.source_ref,
                    raw_items.len()
                ),
            );

            for raw_item in raw_items {
                if cancel.load(Ordering::SeqCst) {
                    outcome.cancelled = true;
                    break;
                }
                if items.len() >= config.max_items {
                    break;
                }
                let mut candidate = match validate_raw(&raw_item) {
                    Ok(item) => item,
                    Err(reasons) => {
                        outcome.rejected_by_validation += 1;
                        log(
                            tx,
                            format!(
                                "{}: Aufgabe verworfen ({}).",
                                chunk.source_ref,
                                rejections_text(&reasons)
                            ),
                        );
                        continue;
                    }
                };
                if candidate.source_ref.trim().is_empty() {
                    candidate.source_ref = chunk.source_ref.clone();
                }
                match verify_item(llm, &candidate, chunk, &spec.language) {
                    Ok(verified) => {
                        outcome.verify_calls += 1;
                        outcome.repairs += verified.repairs;
                        if verified.passed {
                            outcome.verify_valid += 1;
                            outcome.items_passed += 1;
                            source_outcome.items_passed += 1;
                            let source_ref = verified.item.source_ref.clone();
                            items.push(verified.item);
                            emit(
                                tx,
                                Event::ItemDone {
                                    passed: true,
                                    source_ref,
                                },
                            );
                        } else {
                            let source_ref = candidate.source_ref.clone();
                            log(
                                tx,
                                format!(
                                    "{source_ref}: Prüfer lehnt ab ({}) nach {} Prüf-Call(s).",
                                    config.scrub(&verified.reason),
                                    verified.verify_calls
                                ),
                            );
                            emit(
                                tx,
                                Event::ItemDone {
                                    passed: false,
                                    source_ref,
                                },
                            );
                        }
                    }
                    Err(err) => {
                        let message = config.scrub(&german_message(&err));
                        log(
                            tx,
                            format!("{}: Prüfung fehlgeschlagen: {message}", chunk.source_ref),
                        );
                        outcome.chunk_errors.push(DroppedChunk {
                            source_ref: chunk.source_ref.clone(),
                            reason: message,
                        });
                    }
                }
            }

            chunks_done += 1;
            emit(
                tx,
                Event::Progress {
                    chunks_done,
                    chunks_total: outcome.chunks_total,
                    items_generated: outcome.items_generated,
                    items_passed: outcome.items_passed,
                    chunks_dropped: outcome.chunks_dropped_short,
                    source_name: file_name.clone(),
                },
            );
        }

        outcome.chunks_done = chunks_done;
        outcome.sources.push(source_outcome);
        if outcome.cancelled {
            break;
        }
    }

    outcome.chunks_done = chunks_done;
    outcome.below_five = items.len() < 5;

    if items.is_empty() {
        let message = if outcome.cancelled {
            "Abgebrochen, bevor eine Aufgabe fertig geprüft war. Es wurde keine Datei geschrieben."
                .to_string()
        } else {
            "Es ist keine Aufgabe übrig geblieben. Prüfe Key, Modell und die Quelle.".to_string()
        };
        log(tx, message.clone());
        outcome.duration_secs = started.elapsed().as_secs();
        emit(tx, Event::Failed(message));
        return outcome;
    }

    let slug = config
        .run_slug
        .clone()
        .unwrap_or_else(|| match config.sources.first() {
            Some(spec) => spec.slug(),
            None => "lernbau".to_string(),
        });
    let out_dir = config.out_root.join(&slug);
    let meta = PlayerMeta {
        title: format!("Lernbau: {}", title_for(config, &slug)),
        source_note: config
            .sources
            .iter()
            .map(|spec| spec.file_name())
            .collect::<Vec<_>>()
            .join(", "),
        language: config
            .sources
            .first()
            .map(|spec| spec.language.clone())
            .unwrap_or_else(|| "Deutsch".to_string()),
        generated_at: String::new(),
    };
    let template_path = config.template_path.as_deref();
    let template = render::template_source(template_path);
    let html = match render::render_player(&items, &meta, &template) {
        Ok(html) => html,
        Err(err) => {
            let message = config.scrub(&format!(
                "HTML konnte nicht geschrieben werden: {}",
                german_message(&err)
            ));
            log(tx, message.clone());
            outcome.duration_secs = started.elapsed().as_secs();
            emit(tx, Event::Failed(message));
            return outcome;
        }
    };
    if let Err(err) = fs::create_dir_all(&out_dir) {
        let message = format!("Ausgabeordner {} nicht anlegbar: {err}", out_dir.display());
        log(tx, message.clone());
        outcome.duration_secs = started.elapsed().as_secs();
        emit(tx, Event::Failed(message));
        return outcome;
    }
    let path = out_dir.join("index.html");
    if let Err(err) = fs::write(&path, html) {
        let message = format!("{} nicht schreibbar: {err}", path.display());
        log(tx, message.clone());
        outcome.duration_secs = started.elapsed().as_secs();
        emit(tx, Event::Failed(message));
        return outcome;
    }
    outcome.output_path = Some(path.clone());
    outcome.duration_secs = started.elapsed().as_secs();
    log(
        tx,
        format!("Fertig: {} Aufgabe(n) in {}.", items.len(), path.display()),
    );
    emit(tx, Event::Finished(outcome.clone()));
    outcome
}

fn title_for(config: &RunConfig, slug: &str) -> String {
    config
        .sources
        .first()
        .map(|spec| spec.slug())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| slug.to_string())
}

pub fn parsed_chunk_count(parsed: &ParsedSource, config: &ChunkConfig) -> usize {
    chunk_source(parsed, config).chunks.len()
}

pub fn chunk_refs(chunks: &[Chunk]) -> Vec<String> {
    chunks
        .iter()
        .map(|chunk| chunk.source_ref.clone())
        .collect()
}
