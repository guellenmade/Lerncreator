# lernbau — Implementierungsplan

Stand: Etappe 0 (Plan). Alles unterhalb ist verbindlich für Etappe A (core) und Etappe B (app).

## 1. Ziel in einem Satz

Eine Rust-Desktop-App, in die man PDF/DOCX/TXT/MD zieht; sie erzeugt über eine
OpenAI-kompatible API eine einzelne, komplett offline lauffähige HTML-Lernhilfe mit
Multiple-Choice-Aufgaben, Punkten, Streak, Leveln und Fortschrittsbalken.

## 2. Crates

| Crate | Typ | Zweck | Abhängigkeiten (deklariert) |
|---|---|---|---|
| `lernbau-core` | lib | gesamte Logik, kein GUI-Code | `anyhow 1`, `serde 1` (derive), `serde_json 1`, `reqwest 0.12` (`blocking`,`json`,`rustls-tls`, default-features = false), `sha2 0.10`, `minijinja 2`, `pdf-extract 0.8`, `zip 2` (`deflate`, default-features = false), `quick-xml 0.37`; dev: `tempfile 3` |
| `lernbau-app` | bin | eframe/egui-Fenster, Worker-Thread, Persistenz | `lernbau-core`, `eframe 0.29`, `rfd 0.15`, `open 5`, `directories 5`, `toml 0.8`, `serde 1`, `serde_json 1`, `anyhow 1` |

Alle Versionen wurden gegen crates.io geprüft (`cargo add --dry-run`), keine erfundenen
Nummern. Es wird kein Crate außerhalb der freigegebenen Liste benutzt; `egui` kommt als
Re-Export aus `eframe` (`eframe::egui`), ist also keine zusätzliche Abhängigkeit.

Genau ein Binary: `lernbau-app` (`target/release/lernbau-app`). Die lib-Crates erzeugen keine Binaries.

## 3. Dateiliste

```
Cargo.toml                              # Workspace: members = crates/*
Cargo.lock
PLAN.md
README.md
templates/player.html.tmpl              # minijinja-Template, kompletter Player (HTML+CSS+JS inline)
crates/lernbau-core/Cargo.toml
crates/lernbau-core/src/lib.rs          # Re-Exports, VERSION
crates/lernbau-core/src/error.rs        # deutsche Fehlertexte (error_to_german)
crates/lernbau-core/src/source.rs       # SourceSpec, ParsedSource, SourceUnit (Seite/Absatz), source_ref-Bau
crates/lernbau-core/src/parse/mod.rs    # dispatch nach Endung
crates/lernbau-core/src/parse/text.rs   # TXT/MD (UTF-8 mit Fallback, Absätze)
crates/lernbau-core/src/parse/pdf.rs    # pdf-extract, seitenweise
crates/lernbau-core/src/parse/docx.rs   # zip + quick-xml, w:t je Absatz (w:p)
crates/lernbau-core/src/chunk.rs        # Normalisieren, Überschriften-Split, 800–1200 Tokens, <200 Zeichen verwerfen
crates/lernbau-core/src/prompt.rs       # Promptbau (generate/verify/repair), Sprach-/Regeltexte
crates/lernbau-core/src/llm/mod.rs      # trait LlmClient, CompletionRequest, CallKind, redact()
crates/lernbau-core/src/llm/openai.rs   # OpenAiCompat (blockierendes reqwest, Timeout, Retry 429/5xx, Backoff)
crates/lernbau-core/src/llm/mock.rs     # MockClient (Fixture-JSON, zählt Calls, keine Netzwerk-I/O)
crates/lernbau-core/src/item.rs         # Item, RawItem, ItemBatch, Validierung mit RejectReason
crates/lernbau-core/src/verify.rs       # Verifier-Call, Reparatur, Pass-Rate
crates/lernbau-core/src/pipeline.rs     # Lauf-Orchestrierung, Events, Cancellation, Cache, 300-Item-Deckel
crates/lernbau-core/src/cache.rs        # .cache/<sha256>.json (Rohantworten)
crates/lernbau-core/src/scoring.rs      # Punkte, Streak-Multiplikator, Level-Up, Level-Freischaltung, Fortschritt
crates/lernbau-core/src/event.rs        # Event, Progress, Outcome, DroppedChunk
crates/lernbau-core/src/render.rs       # minijinja-Render, JSON-Einbettung, `</` -> `<\/`
crates/lernbau-core/src/settings.rs     # Settings (serde), config.toml laden/speichern, Pfade via directories
crates/lernbau-core/tests/chunking.rs
crates/lernbau-core/tests/parsing.rs
crates/lernbau-core/tests/validation.rs
crates/lernbau-core/tests/scoring.rs
crates/lernbau-core/tests/render.rs
crates/lernbau-core/tests/pipeline_mock.rs
crates/lernbau-app/Cargo.toml
crates/lernbau-app/src/main.rs          # windows_subsystem, Fixture-Modus, Sonst: Fenster
crates/lernbau-app/src/app.rs           # AppState + die vier Bereiche
crates/lernbau-app/src/worker.rs        # std::thread, mpsc, Arc<AtomicBool>, request_repaint
crates/lernbau-app/src/paths.rs         # Config-Dir, Logdatei, Ausgabeordner, Ordner öffnen
crates/lernbau-app/src/fixtures.rs      # LERNBAU_OFFLINE_FIXTURES: Demo-Quelle + MockClient
crates/lernbau-app/src/logfile.rs       # lauf.log (append, Zeitstempel, ohne Key)
tests/player_ui.mjs                     # Node-Test des Player-JS (Klickpfad, Punkte, Reload)
out/demo/index.html                     # Ergebnis des Fixture-Smoke-Runs
.cache/                                 # Antwort-Cache und Demo-Quelle (kein Key drin)
```

## 4. Modulschnitt core / app

`lernbau-core` (kein GUI, kein `egui`, kein `eframe`, kein `rfd`, kein `std::process`):

- Parsing: `parse::parse_file(&Path) -> ParsedSource` (Endung entscheidet).
- Chunking: `chunk::chunk_source(&ParsedSource, &ChunkConfig) -> ChunkingReport`.
- Promptbau: `prompt::generate_messages(&Chunk, &ItemRequest)`, `verify_messages`, `repair_messages`.
- Modell: `llm::LlmClient` + `OpenAiCompat` + `MockClient`; alles andere nimmt `&dyn LlmClient`.
- Item-Logik: `item::validate_item` (rein), `verify::verify_item` (nutzt `&dyn LlmClient`).
- Lauf: `pipeline::run(&RunConfig, &dyn LlmClient, &AtomicBool, Option<&Sender<Event>>) -> Outcome`.
- Punkte/Level: `scoring` (rein, getestet; dieselben Formeln stehen im Player-JS).
- Rendern: `render::render_player(&[Item], &PlayerMeta, &str) -> Result<String>`.
- Einstellungen: `settings::Settings` + `settings::config_path()` (nutzt `directories`), Key-Handling
  (Standard: nicht speichern).

`lernbau-app` (dünn):

- Fenster, vier Bereiche, Drag & Drop (`ctx.input(|i| i.raw.dropped_files.clone())`), Dateidialog (`rfd`).
- Worker-Thread mit `std::sync::mpsc::Sender<Event>` und `Arc<AtomicBool>`; pro Event `ctx.request_repaint()`.
- Persistenz-Glue: `Settings` laden/speichern, Logdatei `<config>/lernbau/lauf.log`.
- Fehlertexte: `error_to_german` aus core, nie Panic im Eventpfad.
- `LERNBAU_OFFLINE_FIXTURES=1`: kopflicher Lauf ohne Fenster (Demo-Quelle + `MockClient`) → `out/demo/index.html`.

## 5. Datenfluss

```
Datei -> parse -> ParsedSource(units mit source_ref)
      -> chunk_source (800..1200 Tokens, <200 Zeichen raus)
      -> pro Chunk 1 Generate-Call (JSON)  -> RawItem -> validate_item
      -> pro Item 1 Verify-Call (JSON)     -> valid? behalten : (1 Reparatur -> erneut prüfen -> sonst verwerfen)
      -> Rendern (data-JSON escapt) -> out/<slug>/index.html
```

Modellaufrufe: `CompletionRequest { kind, system, user, temperature, max_tokens, timeout }`,
Timeout 60 s (im Client gesetzt), Retry bei 429/5xx mit Backoff (1 s, 2 s), max. 3 Versuche,
Fehler pro Chunk gesammelt. Cache-Key = `sha256(model | kind | system | user)` → `.cache/<key>.json`;
bei aktivem Cache wird der Call übersprungen.

## 6. Teststrategie

Alles ohne Netzwerk (`MockClient`), nichts mit echten Keys.

| Test | prüft |
|---|---|
| `tests/chunking.rs` | Chunkgrenzen 800–1200 Tokens, Chunks < 200 Zeichen verworfen + gezählt, Überschriften-Split, Token-Schätzung |
| `tests/parsing.rs` | TXT-Parsing (Absätze, source_ref), DOCX-Parsing aus selbst gebautem ZIP (`word/document.xml`, nur `w:t`), MD-Überschriften, PDF-Fehlerpfad ohne Panic (kaputte Datei), Scan-Hinweis bei <200 Zeichen/Seite |
| `tests/validation.rs` | falscher `correct_index` (4 und -1), doppelte Optionen, fehlende Erklärung, falsche Optionsanzahl, `difficulty` außerhalb 1..3, Verneinungsfalle, „alle der oben genannten“, zu langer Stamm |
| `tests/scoring.rs` | 10 Punkte, Multiplikator 1x/1.5x/2x, Level-Up-Bonus 50, Freischaltung ab 80 % (79 % nein, 80 % ja), Fortschrittswerte |
| `tests/render.rs` | `</` wird zu `<\/` (auch in Item-Text), Daten landen in `id="lern-data"`, kein `http://`/`https://`, kein `<script src` |
| `tests/pipeline_mock.rs` | Ende-zu-Ende mit `MockClient`: Items erzeugt/geprüft/verworfen, Pass-Rate, 300er-Deckel, Cache-Re-Run ohne Client-Calls, Abbruch via `AtomicBool`, Fehler pro Chunk gesammelt, HTML geschrieben |
| `tests/player_ui.mjs` (Node) | Player-JS: eine Frage sichtbar, Antwort per Taste/Klick, Feedback + Erklärung, Punkte, falsche Karte kommt erneut, Session-Ende bei 6, Reload aus `localStorage`, Reset |

## 7. Annahmen und offene Punkte

1. **Token-Schätzung**: ohne Tokenizer gilt `tokens ≈ ceil(chars/4)` (Latein/Gemischt), dokumentiert
   in `chunk.rs`; Zielgröße 1000 Tokens, Grenzen 800/1200.
2. **Items pro Chunk**: `ceil(Zielanzahl / Chunks der Quelle)`, geklemmt auf 1..=5.
3. **Reparatur**: nach der Reparatur wird das reparierte Item erneut geprüft; nur `valid: true` bleibt.
4. **Verneinungsfalle**: harte lokale Regel (`nicht`, `kein*`, `außer`, `falsch`) — bewusst streng,
   Treffer werden als `NegationTrap` gezählt und im Log ausgewiesen.
5. **Optionslänge**: zusätzlich zur Promptregel lokal geprüft, Toleranz 20 Zeichen Differenz.
6. **Punkteformel**: Streak wird vor der Multiplikation erhöht; 1–2 → 1x, 3–4 → 1.5x, ab 5 → 2x.
   Core (Rust) ist die getestete Referenz, das Player-JS spiegelt sie; der Node-Test prüft die Parität.
7. **Zielanzahl** pro Quelle steuert die Anzahl angeforderter Items, nicht die Anzahl geprüfter.
8. **Fenster/Sichtprüfung**: im Sandbox gibt es kein Display und keinen Browser; das wird im Bericht
   offen benannt, nicht behauptet. Der HTML-Player wird stattdessen per Node-Test gegen echtes
   `file://`-HTML geprüft.
9. **Ausgabeordner** ist konfigurierbar (Default `out` relativ zum Arbeitsverzeichnis), Cache liegt in `.cache`.
10. **Slug** = Dateiname des Quellbündels, kleingeschrieben, auf `[a-z0-9-]` reduziert; Demo-Lauf → `demo`.

## 8. Stand der Umsetzung (Etappe A und B abgeschlossen)

### Aufgelöste Versionen (Cargo.lock, echte crates.io-Versionen)

| Crate | Version |
|---|---|
| anyhow | 1.0.105 |
| serde | 1.0.230 |
| serde_json | 1.0.157 |
| reqwest | 0.12.28 (blocking, json, rustls-tls) |
| sha2 | 0.10.9 |
| minijinja | 2.24.0 |
| pdf-extract | 0.8.2 |
| zip | 2.6.1 (nur deflate) |
| quick-xml | 0.37.5 |
| toml | 0.8.23 |
| directories | 5.0.1 |
| eframe / egui | 0.29.1 |
| rfd | 0.15.4 |
| open | 5.4.5 |
| tempfile | 3.27.0 (dev) |

### Abweichungen vom Plan (jeweils mit Grund)

1. **`toml` und `directories` liegen in `lernbau-core`**, nicht in `lernbau-app`.
   Die Einstellungen sind Logik ohne GUI-Bezug, damit sind sie ohne Fenster
   testbar. Beide Crates stehen auf der freigegebenen Liste.
2. **Level-Freischaltung braucht mindestens fünf Antworten** im aktuellen Level
   zusätzlich zu 80 Prozent. Ohne diese Bedingung hätte die erste richtige
   Antwort (1 von 1 = 100 Prozent) sofort Level 2 freigeschaltet. Die Formel
   steht als `UNLOCK_MIN_ANSWERS` in `scoring.rs` und im Player-JS.
3. **Cache als Dekorator** (`CachingClient` in `cache.rs`) statt einer Funktion
   im Lauf. Nur so sind auch Prüfer- und Reparaturaufrufe gecacht, was "Re-Run
   ohne API-Calls" verlangt.
4. **`CompletionRequest` hat `kind: CallKind`** (`Generate`, `Verify`,
   `Repair`, `Probe`). Das brauchen `MockClient`, Cache-Schlüssel und Log.
5. **`RunConfig.secret`** hält den Key nur zum Redigieren von Meldungen und
   Logzeilen im Lauf; er landet in keiner Datei.
6. **Rundenfüllung**: Sind weniger als sechs ungelöste Karten frei, füllt der
   Player die Runde mit bereits gelösten Karten auf. Sonst wäre die zweite
   Runde nach sechs neuen Karten nur eine Karte lang.
7. **Demo-Fixture**: Der Fixture-Lauf nutzt `MockClient` mit einem kuratierten
   Aufgabensatz (acht Aufgaben zur Photosynthese), damit die Demo echte Inhalte
   zeigt. Es bleibt ein Fixture, kein Modellaufruf.

### Was im Sandbox nicht prüfbar war

- **Fensterstart**: Der Sandbox hat kein Display (`DISPLAY` und
  `WAYLAND_DISPLAY` leer). `cargo run` bricht mit der deutschen Meldung
  "Das Fenster ließ sich nicht öffnen: ... Läuft eine grafische Sitzung?" ab und
  endet mit Exitcode 1. Das Fenster wurde also nicht gesehen.
- **Sichtprüfung bei 375 px und 1440 px**: Es gibt keinen Browser im Sandbox.
  Stattdessen prüft `tests/player_ui.mjs` den Player gegen das echte
  `out/demo/index.html` in einem minimalen DOM: Klickpfad, Tastatur, Punkte,
  Belohnung, Reload aus `localStorage`, Reset.
