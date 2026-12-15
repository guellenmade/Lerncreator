use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::time::Duration;

use eframe::egui;

use lernbau_core::error::german_message;
use lernbau_core::event::{Event, Outcome};
use lernbau_core::pipeline::RunConfig;
use lernbau_core::settings::{self, Settings, SourceSetting};
use lernbau_core::source::{SourceKind, SourceSpec};

use crate::logfile;
use crate::paths;
use crate::worker::{self, RunHandle, RunRequest};

const APP_TITLE: &str = "lernbau";
const MAX_LOG_LINES: usize = 500;
const ALLOWED_EXTENSIONS: [&str; 4] = ["pdf", "docx", "txt", "md"];

#[derive(Clone, Debug, Default)]
struct ProgressView {
    chunks_done: usize,
    chunks_total: usize,
    items_generated: usize,
    items_passed: usize,
    chunks_dropped: usize,
    source_name: String,
}

enum Status {
    None,
    Info(String),
    Ok(String),
    Error(String),
}

pub struct LernbauApp {
    settings: Settings,
    rows: Vec<SourceSetting>,
    api_key: String,
    status: Status,
    probe: Option<Receiver<Result<String, String>>>,
    run: Option<RunHandle>,
    progress: ProgressView,
    logs: Vec<String>,
    outcome: Option<Outcome>,
    dirty: bool,
    config_note: Option<String>,
}

impl LernbauApp {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let (settings, note) = Settings::load();
        let api_key = settings
            .api_key
            .clone()
            .filter(|_| settings.save_key)
            .unwrap_or_default();
        let rows = settings.sources.clone();
        let mut app = Self {
            settings,
            rows,
            api_key,
            status: Status::None,
            probe: None,
            run: None,
            progress: ProgressView::default(),
            logs: Vec::new(),
            outcome: None,
            dirty: false,
            config_note: note,
        };
        app.log("lernbau gestartet.");
        if let Some(path) = settings::config_path() {
            app.log(format!("Einstellungen: {}", path.display()));
        }
        if let Some(path) = logfile::path() {
            app.log(format!("Logdatei: {}", path.display()));
        }
        if let Some(note) = app.config_note.clone() {
            app.log(note);
        }
        app
    }

    fn log(&mut self, text: impl Into<String>) {
        let text = text.into();
        let redacted = self.redact(&text);
        self.logs.push(logfile::line(&redacted));
        if self.logs.len() > MAX_LOG_LINES {
            self.logs.remove(0);
        }
        logfile::append(&redacted);
    }

    fn redact(&self, text: &str) -> String {
        let key = self.api_key.trim();
        if key.len() < 4 {
            return text.to_string();
        }
        text.replace(key, "[KEY ENTFERNT]")
    }

    fn add_path(&mut self, path: &Path) {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        if SourceKind::from_path(path).is_none() {
            self.status = Status::Error(format!(
                "{name}: nur PDF, DOCX, TXT und MD werden unterstützt."
            ));
            self.log(format!("{name}: Dateityp nicht unterstützt."));
            return;
        }
        if self.rows.iter().any(|row| Path::new(&row.path) == path) {
            self.status = Status::Info(format!("{name} steht schon in der Liste."));
            return;
        }
        self.rows.push(SourceSetting {
            path: path.to_string_lossy().into_owned(),
            level: 1,
            subject: String::new(),
            language: settings::DEFAULT_LANGUAGE.to_string(),
            target_items: 10,
        });
        self.dirty = true;
        self.status = Status::Ok(format!("{name} hinzugefügt."));
        self.log(format!("Quelle hinzugefügt: {}", path.display()));
    }

    fn pick_files(&mut self) {
        let picked = rfd::FileDialog::new()
            .set_title("Quelldateien wählen")
            .add_filter("Quellen (PDF, DOCX, TXT, MD)", &ALLOWED_EXTENSIONS)
            .pick_files();
        if let Some(paths) = picked {
            for path in paths {
                self.add_path(&path);
            }
        }
    }

    fn drain_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|input| {
            input
                .raw
                .dropped_files
                .iter()
                .filter_map(|file| file.path.clone())
                .collect()
        });
        for path in dropped {
            self.add_path(&path);
        }
    }

    fn poll_worker(&mut self) {
        enum ProbeEvent {
            Done(Result<String, String>),
            Lost,
        }
        let probe_event = self.probe.as_ref().and_then(|rx| match rx.try_recv() {
            Ok(result) => Some(ProbeEvent::Done(result)),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Some(ProbeEvent::Lost),
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
        });
        if let Some(event) = probe_event {
            self.probe = None;
            match event {
                ProbeEvent::Done(Ok(answer)) => {
                    let answer = answer.trim().to_string();
                    let shown = if answer.is_empty() {
                        "(leer)".to_string()
                    } else {
                        answer
                    };
                    self.status = Status::Ok(format!("Verbindung steht. Modellantwort: {shown}"));
                    self.log("Verbindungstest erfolgreich.");
                }
                ProbeEvent::Done(Err(message)) => {
                    self.status = Status::Error(message.clone());
                    self.log(format!("Verbindungstest fehlgeschlagen: {message}"));
                }
                ProbeEvent::Lost => {
                    self.status =
                        Status::Error("Der Verbindungstest brach ohne Antwort ab.".to_string());
                }
            }
        }

        let events: Vec<Event> = match &self.run {
            Some(handle) => handle.rx.try_iter().collect(),
            None => Vec::new(),
        };
        let mut finished = false;
        for event in events {
            match event {
                Event::Progress {
                    chunks_done,
                    chunks_total,
                    items_generated,
                    items_passed,
                    chunks_dropped,
                    source_name,
                } => {
                    self.progress = ProgressView {
                        chunks_done,
                        chunks_total,
                        items_generated,
                        items_passed,
                        chunks_dropped,
                        source_name,
                    };
                }
                Event::Log(line) => self.log(line),
                Event::ItemDone { passed, source_ref } => {
                    if !passed {
                        self.log(format!("{source_ref}: Aufgabe verworfen."));
                    }
                }
                Event::Finished(outcome) => {
                    self.log(worker::summary_line(&outcome));
                    for error in &outcome.chunk_errors {
                        self.log(format!("{}: {}", error.source_ref, error.reason));
                    }
                    self.outcome = Some(outcome);
                    finished = true;
                }
                Event::Failed(message) => {
                    let message = self.redact(&message);
                    self.status = Status::Error(message.clone());
                    self.log(format!("Lauf gescheitert: {message}"));
                    finished = true;
                }
            }
        }
        if finished {
            if let Some(handle) = self.run.take() {
                if let Some(join) = handle.join {
                    let _ = join.join();
                }
            }
            self.dirty = true;
        }
    }

    fn test_connection(&mut self, ctx: &egui::Context) {
        if self.api_key.trim().is_empty() {
            self.status =
                Status::Error("Kein API-Key gesetzt. Erst den Key eintragen.".to_string());
            return;
        }
        if self.settings.model.trim().is_empty() {
            self.status = Status::Error("Es ist kein Modell eingetragen.".to_string());
            return;
        }
        self.log("Verbindungstest startet.");
        self.probe = Some(worker::spawn_probe(
            ctx.clone(),
            self.settings.base_url.clone(),
            self.settings.model.clone(),
            self.api_key.clone(),
        ));
    }

    fn can_start(&self) -> bool {
        !self.rows.is_empty()
            && !self.api_key.trim().is_empty()
            && !self.settings.base_url.trim().is_empty()
            && !self.settings.model.trim().is_empty()
            && self.run.is_none()
            && self.probe.is_none()
    }

    fn start_run(&mut self, ctx: &egui::Context) {
        if self.rows.is_empty() {
            self.status = Status::Error("Zuerst mindestens eine Quelle hinzufügen.".to_string());
            return;
        }
        if self.api_key.trim().is_empty() {
            self.status =
                Status::Error("Kein API-Key gesetzt. Trage ihn im Bereich API ein.".to_string());
            return;
        }
        let sources: Vec<SourceSpec> = self
            .rows
            .iter()
            .map(|row| SourceSpec {
                path: PathBuf::from(&row.path),
                level: row.level.clamp(1, 3),
                subject: row.subject.clone(),
                language: if row.language.trim().is_empty() {
                    settings::DEFAULT_LANGUAGE.to_string()
                } else {
                    row.language.clone()
                },
                target_items: row.target_items.clamp(1, 50),
            })
            .collect();

        let config = RunConfig {
            sources,
            out_root: paths::out_root(&self.settings),
            cache_dir: paths::cache_dir(),
            use_cache: self.settings.use_cache,
            cache_namespace: format!(
                "{}|{}",
                self.settings.base_url.trim(),
                self.settings.model.trim()
            ),
            max_items: lernbau_core::pipeline::MAX_ITEMS,
            chunk: Default::default(),
            template_path: paths::template_path(),
            run_slug: None,
            secret: Some(self.api_key.clone()),
        };

        self.progress = ProgressView::default();
        self.outcome = None;
        self.status = Status::Info("Lauf gestartet.".to_string());
        self.log(format!(
            "Lauf startet mit {} Quelle(n), Ausgabe {}.",
            self.rows.len(),
            config.out_root.display()
        ));
        self.run = Some(worker::spawn_run(
            ctx.clone(),
            RunRequest {
                config,
                base_url: self.settings.base_url.clone(),
                model: self.settings.model.clone(),
                api_key: self.api_key.clone(),
            },
        ));
    }

    fn cancel_run(&mut self) {
        if let Some(handle) = &self.run {
            worker::cancel(handle);
            self.log("Abbruch angefordert. Der Lauf endet nach dem laufenden Schritt.");
            self.status = Status::Info("Abbruch angefordert.".to_string());
        }
    }

    fn persist(&mut self) {
        self.settings.sources = self.rows.clone();
        self.settings.api_key = if self.settings.save_key && !self.api_key.trim().is_empty() {
            Some(self.api_key.trim().to_string())
        } else {
            None
        };
        match self.settings.save() {
            Ok(path) => self.log(format!("Einstellungen gespeichert: {}", path.display())),
            Err(err) => {
                let message = german_message(&err);
                self.status = Status::Error(format!("Einstellungen nicht gespeichert: {message}"));
                self.log(format!("Einstellungen nicht gespeichert: {message}"));
            }
        }
    }

    fn persist_if_dirty(&mut self) {
        if self.dirty && self.run.is_none() {
            self.dirty = false;
            self.persist();
        }
    }

    fn header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading(APP_TITLE);
            ui.label(
                egui::RichText::new(format!("v{}", lernbau_core::VERSION))
                    .small()
                    .weak(),
            );
        });
        ui.label(
            "Quelldateien hineinziehen, Lernen erzeugen. Das Ergebnis ist eine einzelne HTML-Datei, die ohne Netz läuft.",
        );
        if let Some(path) = settings::config_path() {
            ui.label(
                egui::RichText::new(format!("Einstellungen und Log: {}", path.display()))
                    .small()
                    .weak(),
            );
        }
    }

    fn status_line(&mut self, ui: &mut egui::Ui) {
        let (text, color) = match &self.status {
            Status::None => return,
            Status::Info(text) => (text.clone(), egui::Color32::from_rgb(0x4a, 0x46, 0x3d)),
            Status::Ok(text) => (text.clone(), egui::Color32::from_rgb(0x2f, 0x6f, 0x4e)),
            Status::Error(text) => (text.clone(), egui::Color32::from_rgb(0xa9, 0x55, 0x2b)),
        };
        ui.label(egui::RichText::new(text).color(color));
    }

    fn sources_section(&mut self, ui: &mut egui::Ui, hovering_files: bool) {
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.strong("1. Quellen");
                ui.label(
                    egui::RichText::new(format!("{} Datei(en)", self.rows.len()))
                        .small()
                        .weak(),
                );
            });
            let drop_text = if hovering_files {
                "Loslassen: Dateien werden übernommen."
            } else {
                "Dateien hierher ziehen (PDF, DOCX, TXT, MD) oder über den Knopf wählen."
            };
            let drop_color = if hovering_files {
                egui::Color32::from_rgb(0x2f, 0x6f, 0x4e)
            } else {
                egui::Color32::from_rgb(0x4a, 0x46, 0x3d)
            };
            ui.label(egui::RichText::new(drop_text).color(drop_color));
            ui.horizontal(|ui| {
                if ui.button("Dateien wählen").clicked() {
                    self.pick_files();
                }
                if ui.button("Liste leeren").clicked() {
                    self.rows.clear();
                    self.dirty = true;
                    self.log("Quellenliste geleert.");
                }
            });

            if self.rows.is_empty() {
                ui.label(egui::RichText::new("Noch keine Quelle in der Liste.").weak());
                return;
            }

            let mut remove: Option<usize> = None;
            egui::Grid::new("quellen-grid")
                .num_columns(6)
                .spacing([10.0, 6.0])
                .striped(true)
                .show(ui, |ui| {
                    ui.label(egui::RichText::new("Datei").strong());
                    ui.label(egui::RichText::new("Level").strong());
                    ui.label(egui::RichText::new("Fach").strong());
                    ui.label(egui::RichText::new("Sprache").strong());
                    ui.label(egui::RichText::new("Ziel").strong());
                    ui.label("");
                    ui.end_row();

                    for (index, row) in self.rows.iter_mut().enumerate() {
                        let path = PathBuf::from(&row.path);
                        let name = path
                            .file_name()
                            .map(|name| name.to_string_lossy().into_owned())
                            .unwrap_or_else(|| row.path.clone());
                        let exists = path.exists();
                        let label = if exists {
                            egui::RichText::new(name)
                        } else {
                            egui::RichText::new(format!("{name} (fehlt)"))
                                .color(egui::Color32::from_rgb(0xa9, 0x55, 0x2b))
                        };
                        ui.label(label).on_hover_text(row.path.clone());
                        if !exists {
                            self.dirty = true;
                        }

                        egui::ComboBox::from_id_salt(("level", index))
                            .selected_text(format!("Level {}", row.level))
                            .width(96.0)
                            .show_ui(ui, |ui| {
                                for level in 1..=3u8 {
                                    if ui
                                        .selectable_value(
                                            &mut row.level,
                                            level,
                                            format!("Level {level}"),
                                        )
                                        .changed()
                                    {
                                        self.dirty = true;
                                    }
                                }
                            });
                        if ui
                            .add(egui::TextEdit::singleline(&mut row.subject).desired_width(120.0))
                            .changed()
                        {
                            self.dirty = true;
                        }
                        if ui
                            .add(egui::TextEdit::singleline(&mut row.language).desired_width(96.0))
                            .changed()
                        {
                            self.dirty = true;
                        }
                        if ui
                            .add(
                                egui::DragValue::new(&mut row.target_items)
                                    .range(1..=50)
                                    .speed(0.2),
                            )
                            .changed()
                        {
                            self.dirty = true;
                        }
                        if ui.button("entfernen").clicked() {
                            remove = Some(index);
                        }
                        ui.end_row();
                    }
                });
            if let Some(index) = remove {
                if index < self.rows.len() {
                    let removed = self.rows.remove(index);
                    self.dirty = true;
                    self.log(format!("Quelle entfernt: {}", removed.path));
                }
            }
        });
    }

    fn api_section(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.strong("2. API");
            ui.label(
                egui::RichText::new(
                    "Jeder OpenAI-kompatible Dienst funktioniert: eigener Key, eigene Base-URL.",
                )
                .small()
                .weak(),
            );
            egui::Grid::new("api-grid")
                .num_columns(2)
                .spacing([10.0, 6.0])
                .show(ui, |ui| {
                    ui.label("Base-URL");
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut self.settings.base_url)
                                .desired_width(360.0)
                                .hint_text("https://api.openai.com/v1"),
                        )
                        .changed()
                    {
                        self.dirty = true;
                    }
                    ui.end_row();

                    ui.label("Modell");
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut self.settings.model)
                                .desired_width(360.0)
                                .hint_text("gpt-4o-mini"),
                        )
                        .changed()
                    {
                        self.dirty = true;
                    }
                    ui.end_row();

                    ui.label("Key");
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut self.api_key)
                                .desired_width(360.0)
                                .password(true),
                        )
                        .changed()
                    {
                        self.status = Status::None;
                    }
                    ui.end_row();
                });

            if ui
                .checkbox(&mut self.settings.save_key, "Key speichern")
                .changed()
            {
                self.dirty = true;
                if !self.settings.save_key {
                    self.settings.api_key = None;
                    self.log("Key wird nicht mehr gespeichert und aus der Konfiguration entfernt.");
                }
            }
            if self.settings.save_key {
                ui.label(
                    egui::RichText::new(
                        "Achtung: Der Key liegt dann im Klartext in der Konfigurationsdatei.",
                    )
                    .color(egui::Color32::from_rgb(0xa9, 0x55, 0x2b)),
                );
            } else {
                ui.label(
                    egui::RichText::new(
                        "Der Key bleibt nur im Arbeitsspeicher und landet nicht in der Datei.",
                    )
                    .small()
                    .weak(),
                );
            }

            ui.horizontal(|ui| {
                let running = self.probe.is_some();
                if ui
                    .add_enabled(
                        !running,
                        egui::Button::new(if running {
                            "Teste Verbindung ..."
                        } else {
                            "Verbindung testen"
                        }),
                    )
                    .clicked()
                {
                    self.test_connection(ctx);
                }
                if ui
                    .checkbox(&mut self.settings.use_cache, "Cache nutzen")
                    .changed()
                {
                    self.dirty = true;
                }
                ui.label(
                    egui::RichText::new("Wiederholung ohne API-Call aus .cache/")
                        .small()
                        .weak(),
                );
            });

            ui.horizontal(|ui| {
                ui.label("Ausgabeordner");
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut self.settings.out_root)
                            .desired_width(240.0),
                    )
                    .changed()
                {
                    self.dirty = true;
                }
                if ui.button("Ordner wählen").clicked() {
                    if let Some(dir) = rfd::FileDialog::new()
                        .set_title("Ausgabeordner wählen")
                        .pick_folder()
                    {
                        self.settings.out_root = dir.to_string_lossy().into_owned();
                        self.dirty = true;
                    }
                }
            });
            self.status_line(ui);
        });
    }

    fn run_section(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.strong("3. Lauf");
            let running = self.run.is_some();
            ui.horizontal(|ui| {
                let enabled = self.can_start();
                if ui
                    .add_enabled(enabled, egui::Button::new("Lernhilfe erzeugen"))
                    .on_disabled_hover_text(if self.rows.is_empty() {
                        "Erst eine Quelle hinzufügen."
                    } else if self.api_key.trim().is_empty() {
                        "Erst den API-Key eintragen."
                    } else {
                        "Läuft bereits."
                    })
                    .clicked()
                {
                    self.start_run(ctx);
                }
                if ui
                    .add_enabled(running, egui::Button::new("Abbrechen"))
                    .clicked()
                {
                    self.cancel_run();
                }
                if let Some(path) = logfile::path() {
                    ui.label(
                        egui::RichText::new(format!("Log: {}", path.display()))
                            .small()
                            .weak(),
                    );
                }
            });

            let fraction = if self.progress.chunks_total == 0 {
                0.0
            } else {
                (self.progress.chunks_done as f32 / self.progress.chunks_total as f32)
                    .clamp(0.0, 1.0)
            };
            let bar_text = if self.progress.chunks_total == 0 {
                "Noch kein Lauf gestartet.".to_string()
            } else {
                format!(
                    "{} von {} Abschnitten fertig",
                    self.progress.chunks_done, self.progress.chunks_total
                )
            };
            ui.add(egui::ProgressBar::new(fraction).text(bar_text));

            ui.label(format!(
                "Items erzeugt: {}   Items bestanden: {}   Abschnitte verworfen: {}",
                self.progress.items_generated,
                self.progress.items_passed,
                self.progress.chunks_dropped
            ));
            if !self.progress.source_name.is_empty() {
                ui.label(
                    egui::RichText::new(format!("Aktuelle Quelle: {}", self.progress.source_name))
                        .small()
                        .weak(),
                );
            }
            if let Some(outcome) = &self.outcome {
                if let Some((valid, calls)) = outcome.pass_rate() {
                    ui.label(format!("Prüfer-Pass-Rate: {valid} von {calls} Aufgaben"));
                }
            }

            ui.separator();
            ui.label(egui::RichText::new("Live-Log").strong());
            egui::ScrollArea::vertical()
                .max_height(180.0)
                .stick_to_bottom(true)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for line in &self.logs {
                        ui.label(egui::RichText::new(line).monospace().small());
                    }
                });
        });
    }

    fn result_section(&mut self, ui: &mut egui::Ui) {
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.strong("4. Ergebnis");
            let Some(outcome) = self.outcome.clone() else {
                ui.label(egui::RichText::new("Noch kein Ergebnis.").weak());
                return;
            };
            match &outcome.output_path {
                Some(path) => {
                    ui.label(format!("Pfad: {}", path.display()));
                    if outcome.below_five {
                        ui.label(
                            egui::RichText::new(format!(
                                "Hinweis: nur {} Aufgaben. Für eine ruhige Runde sind mindestens 5 besser.",
                                outcome.items_passed
                            ))
                            .color(egui::Color32::from_rgb(0xa9, 0x55, 0x2b)),
                        );
                    }
                    ui.horizontal(|ui| {
                        if ui.button("Im Browser öffnen").clicked() {
                            match paths::open_file(path) {
                                Ok(()) => self.log(format!("Browser geöffnet: {}", path.display())),
                                Err(err) => {
                                    let message = german_message(&err);
                                    self.status = Status::Error(message.clone());
                                    self.log(message);
                                }
                            }
                        }
                        if ui.button("Ordner öffnen").clicked() {
                            let dir = path.parent().map(|dir| dir.to_path_buf());
                            if let Some(dir) = dir {
                                match paths::open_dir(&dir) {
                                    Ok(()) => {
                                        self.log(format!("Ordner geöffnet: {}", dir.display()))
                                    }
                                    Err(err) => {
                                        let message = german_message(&err);
                                        self.status = Status::Error(message.clone());
                                        self.log(message);
                                    }
                                }
                            }
                        }
                    });
                }
                None => {
                    ui.label(
                        egui::RichText::new(
                            "Kein Ergebnis. Die Meldungen im Lauf-Bereich nennen den Grund.",
                        )
                        .weak(),
                    );
                }
            }
            if outcome.cancelled {
                ui.label("Der Lauf wurde abgebrochen.");
            }
            if !outcome.chunk_errors.is_empty() {
                ui.label(format!(
                    "{} Abschnitt(e) mit Fehler, siehe Live-Log.",
                    outcome.chunk_errors.len()
                ));
            }
            for warning in &outcome.warnings {
                ui.label(
                    egui::RichText::new(warning).color(egui::Color32::from_rgb(0xa9, 0x55, 0x2b)),
                );
            }
        });
    }
}

impl eframe::App for LernbauApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_worker();
        self.drain_dropped_files(ctx);
        let hovering_files = ctx.input(|input| !input.raw.hovered_files.is_empty());

        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    self.header(ui);
                    ui.add_space(6.0);
                    self.sources_section(ui, hovering_files);
                    self.api_section(ui, ctx);
                    self.run_section(ui, ctx);
                    self.result_section(ui);
                    ui.add_space(12.0);
                });
        });

        if self.run.is_some() {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        self.persist_if_dirty();
    }
}

pub fn start() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(APP_TITLE)
            .with_inner_size([1020.0, 780.0])
            .with_min_inner_size([560.0, 420.0]),
        ..Default::default()
    };
    eframe::run_native(
        APP_TITLE,
        options,
        Box::new(|cc| Ok(Box::new(LernbauApp::new(cc)))),
    )
}
