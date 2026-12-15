#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod fixtures;
mod logfile;
mod paths;
mod worker;

fn main() {
    let log_path = lernbau_core::settings::log_path();
    logfile::init(log_path.clone());
    logfile::append(&format!(
        "lernbau {} startet (Log: {}).",
        lernbau_core::VERSION,
        log_path
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "kein Logpfad".to_string())
    ));

    if fixtures::enabled() {
        let code = fixtures::run_headless();
        std::process::exit(code);
    }

    match app::start() {
        Ok(()) => logfile::append("Fenster geschlossen."),
        Err(err) => {
            let message = format!(
                "Das Fenster ließ sich nicht öffnen: {err}. Läuft eine grafische Sitzung? Details stehen in {}.",
                log_path
                    .as_ref()
                    .map(|path| path.display().to_string())
                    .unwrap_or_else(|| "der Logdatei".to_string())
            );
            logfile::append(&message);
            eprintln!("{message}");
            std::process::exit(1);
        }
    }
}
