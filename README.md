# lernbau

Lernbau macht aus Schulmaterial eine einzelne HTML-Datei zum Üben: Aufgaben
zum Anklicken, Punkte, Serie, Level, Fortschrittsbalken. Die Datei läuft
komplett offline im Browser, ohne CDN, ohne Webfonts, ohne Server.

Zielgruppe sind Kinder mit ADHS: kein Timer, kein Zeitdruck, eine Frage pro
Bildschirm, sofortige Rückmeldung mit Erklärung, falsch beantwortete Karten
kommen in derselben Runde noch einmal.

## Schnellstart

```bash
cargo run -p lernbau-app
```

Im Fenster:

1. Quelldateien hineinziehen (PDF, DOCX, TXT, MD) oder über "Dateien wählen"
   holen. Pro Datei sind Level (1 bis 3), Fach, Sprache und Zielanzahl
   einstellbar.
2. Base-URL, Modell und Key eintragen, dann "Verbindung testen".
3. "Lernhilfe erzeugen" starten. Fortschritt, Live-Log und Abbruch stehen
   direkt darunter.
4. Im Ergebnisbereich "Im Browser öffnen" oder "Ordner öffnen".

Die Lernhilfe landet in `out/<slug>/index.html`. Der Slug kommt aus dem
Dateinamen der ersten Quelle, `biologie.pdf` wird zu `out/biologie/index.html`.

### Demo ohne Key und ohne Netz

```bash
LERNBAU_OFFLINE_FIXTURES=1 cargo run -p lernbau-app
```

Dieser Lauf startet kein Fenster, nutzt den `MockClient` aus `lernbau-core`
und schreibt `out/demo/index.html` mit acht Aufgaben. Es gibt keinen
Netzwerkaufruf und es wird kein Key gebraucht. Die Aufgaben und der Quelltext
stammen aus einer Fixture in `crates/lernbau-app/src/fixtures.rs`, nicht aus
einem Modell.

## Key, Konfiguration, Logs

- Der Key liegt standardmäßig nur im Arbeitsspeicher. Er wird nicht in die
  Konfiguration geschrieben, nicht geloggt, nicht in den Cache gelegt und in
  Fehlermeldungen durch `[KEY ENTFERNT]` ersetzt.
- Nur mit gesetztem Haken "Key speichern" landet der Key im Klartext in
  `<config>/lernbau/config.toml`. Das Fenster weist sichtbar darauf hin.
  Unter Linux und macOS setzt lernbau die Dateirechte auf `0600`.
- Konfigurationsort (`directories`, `BaseDirs::config_dir()`):
  - Linux: `~/.config/lernbau/config.toml`
  - macOS: `~/Library/Application Support/lernbau/config.toml`
  - Windows: `%APPDATA%\lernbau\config.toml`
- Logdatei: `<config>/lernbau/lauf.log`, mit Zeitstempel in UTC. Sie ist auch
  dann gefüllt, wenn das Release-Binary ohne Konsolenfenster läuft
  (`windows_subsystem = "windows"`).
- Gespeichert werden Base-URL, Modell, Ausgabeordner, letzte Quellen,
  "Key speichern" und "Cache nutzen".

## Kosten

Jeder Abschnitt kostet einen Aufruf (Text erzeugen), jede Aufgabe einen
weiteren (Prüfer), und eine abgelehnte Aufgabe einen dritten (Reparatur) plus
Nachprüfung. Bei vielen Quellen sind das schnell hunderte Aufrufe.

- Ein Lauf ist auf 300 bestandene Aufgaben begrenzt.
- "Ziel" pro Quelle steuert, wie viele Aufgaben pro Abschnitt angefragt werden
  (1 bis 5, abhängig von der Abschnittszahl).
- Mit "Cache nutzen" laufen Wiederholungen ohne API-Aufruf, solange sich
  Abschnitte und Prompts nicht ändern.
- Kosten pro Anbieter und Modell stehen in dessen Preisliste. Lernbau selbst
  nennt keine Preise und schickt keine Telemetrie.

## Grenzen

- **Gescannte PDFs ohne Textebene**: `pdf-extract` findet dort keinen Text.
  Seiten unter 200 Zeichen werden im Lauf gemeldet ("deutet auf einen Scan
  ohne Textebene hin"), OCR ist nicht eingebaut. Solche PDFs vorher mit einer
  OCR-Software in Text umwandeln.
- **DOCX**: gelesen wird nur `word/document.xml`, ausschließlich der Text aus
  `w:t`. Eingebettete Bilder, Fußnoten und Felder bleiben außen vor.
- **PDF**: Seiten werden zu Abschnitten, `source_ref` ist `datei.pdf#s.3`.
- **Token-Schätzung**: ohne Tokenizer gilt `Tokens ≈ Zeichen / 4`. Geschnitten
  wird auf 800 bis 1200 geschätzte Tokens, Abschnitte unter 200 Zeichen
  entfallen (und werden gezählt).
- **Unter 5 Aufgaben** zeigt das Ergebnis einen Hinweis. Unter 5 Karten ist
  eine Runde dünn, deshalb ist das ein sichtbarer Warnhinweis, kein Fehler.
- **Ein Binary**, aber kein Installer, kein Auto-Update, keine Webview.

## Prüfung der Aufgaben

Zwei Stufen:

1. Lokale Prüfung in `lernbau-core/src/item.rs`: genau vier Optionen, keine
   doppelten oder leeren Optionen, `correct_index` innerhalb der Optionen,
   `difficulty` 1 bis 3, Stamm höchstens 25 Wörter, Erklärung höchstens 30
   Wörter, Erklärung vorhanden, keine Verneinungsfalle im Stamm (Wörter wie
   "nicht", "kein", "außer", "falsch"), keine Sammeloption, Optionslängen
   höchstens 20 Zeichen auseinander.
2. Modell-Prüfer: pro Aufgabe ein Aufruf mit Aufgabe und Quellabschnitt,
   Antwort `{"valid": bool, "reason": "string"}`. Nur `valid: true` kommt in
   die Lernhilfe. Eine abgelehnte Aufgabe wird einmal repariert und erneut
   geprüft, danach verworfen.

Die Pass-Rate (bestandene geteilt durch geprüfte Aufgaben) steht im
Lauf-Bereich und in der Logdatei.

## Der Player

Eine Frage pro Bildschirm, Antwort per Klick oder Taste 1 bis 4, danach
Rückmeldung mit Erklärung. Sechs Karten pro Runde, danach Belohnung mit
"Noch eine Runde" und "Schluss für heute".

- Punkte: 10 pro richtiger Antwort.
- Serie: 1x bis zwei richtige in Folge, 1,5x ab drei, 2x ab fünf. Eine falsche
  Antwort setzt die Serie auf 0.
- Level 1 bis 3 entsprechen `difficulty`. Level N+1 wird frei, sobald in
  Level N mindestens 80 Prozent der Antworten richtig sind und mindestens
  fünf Antworten vorliegen. Level-Up bringt 50 Bonuspunkte.
- Fortschrittsbalken pro Level (Anteil richtig) und global (geschaffte Karten).
- Alles liegt im `localStorage` unter `lernbau.v1`, der Knopf "Fortschritt
  zurücksetzen" fragt einmal nach.

## Architektur

```
crates/lernbau-core   Logik, kein GUI-Code
crates/lernbau-app    Fenster (eframe/egui), Worker-Thread, Persistenz
templates/player.html.tmpl   minijinja-Template, HTML+CSS+JS in einer Datei
```

`lernbau-core` enthält Parser, Chunking, Promptbau, den LLM-Client hinter
`trait LlmClient`, den Verifier, Item-Validierung, Punkte- und Level-Logik,
Cache und HTML-Rendering. Netzwerk gibt es nur in `OpenAiCompat`
(blockierendes `reqwest` mit `rustls-tls`, 60 s Timeout, drei Versuche mit
Backoff bei 429 und 5xx). `MockClient` ist der Test- und Demo-Client.

`lernbau-app` ist dünn: Fenster, Drag and Drop, Dateidialog, Worker-Thread mit
`std::sync::mpsc::Sender<Event>`, Abbruch über `Arc<AtomicBool>`,
`ctx.request_repaint()` nach jedem Event. Kein tokio, kein async.

Ablauf pro Lauf:

```
Datei -> ParsedSource (Seite/Absatz) -> Chunks (800..1200 Tokens, >= 200 Zeichen)
      -> 1 Generate-Call pro Chunk -> lokale Prüfung -> 1 Prüfer-Call pro Aufgabe
      -> (bei Ablehnung: 1 Reparatur + Nachprüfung) -> Render -> out/<slug>/index.html
```

Cache: Rohantworten liegen unter `.cache/<sha256>.json`, der Schlüssel besteht
aus Namespace (Base-URL und Modell), Aufrufart, System- und Nutzertext. Kein
Key im Cache.

## Tests und Prüfungen

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
node tests/player_ui.mjs out/demo/index.html
```

- `cargo test` läuft ohne Netzwerk. Alle Modelltests nutzen `MockClient` oder
  ein eigenes Skript.
- Abgedeckt: Chunking und Größen, TXT-, MD-, DOCX- und PDF-Parsing (inklusive
  Hinweis auf dünne Seiten), Item-Validierung (falscher `correct_index`,
  doppelte Optionen, fehlende Erklärung und weitere Regeln), Punktelogik,
  Level-Freischaltung, Escaping von `</` im JSON-Block, Lauf mit
  `MockClient` (Pass-Rate, Cache, Deckel, Fehler pro Abschnitt, Abbruch),
  Key-Handling in der Konfiguration.
- `tests/player_ui.mjs` lädt `out/demo/index.html`, baut ein minimales DOM und
  spielt den Klickpfad durch: Start, Tastatur 1 bis 4, Rückmeldung, Punkte,
  erneutes Auftauchen einer falschen Karte, Belohnung, "Noch eine Runde",
  "Schluss für heute", Reload aus `localStorage`, Reset.

## Gestaltungsentscheidungen (je ein Satz Begründung)

- Papierfarbener Hintergrund und dunkle Schrift: hoher Kontrast, ruhige Fläche
  für Kinder, die schnell abgelenkt werden.
- Grün für richtig, Ton in Terrakotta für "Fast": Rückmeldung ohne Alarmfarbe,
  Fehler werden nicht bestraft.
- Keine Töne und kein Timer: keine negativen Reize, kein Zeitdruck.
- Eine Frage pro Bildschirm mit großen Schaltflächen (mindestens 48 px): wenig
  Auswahl, gut treffbar, auch auf dem Handy.
- Sechs Kästchen als Rundenanzeige: sichtbarer, abzählbarer Fortschritt statt
  Prozentzahl allein.
- Systemschrift statt Webfont: die Datei bleibt offline und lädt nichts nach.
- `prefers-reduced-motion` schaltet Übergänge ab.

## Nicht enthalten

Kein Login, keine Cloud, keine Spaced Repetition, kein TTS,
Übersetzungsmodus, Multi-User, Telemetrie, Websocket, Node, Installer oder
Auto-Update.
