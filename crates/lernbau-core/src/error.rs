use std::fmt;

#[derive(Debug)]
pub enum ApiError {
    Config(String),
    MissingKey,
    Timeout { seconds: u64 },
    Connect(String),
    Status { status: u16, body: String },
    Response(String),
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Config(message) => write!(f, "{message}"),
            Self::MissingKey => write!(f, "Kein API-Key gesetzt."),
            Self::Timeout { seconds } => write!(f, "Zeitüberschreitung nach {seconds} s."),
            Self::Connect(message) => write!(f, "Verbindung fehlgeschlagen: {message}"),
            Self::Status { status, body } => write!(f, "HTTP {status}: {body}"),
            Self::Response(message) => write!(f, "Antwort nicht verwertbar: {message}"),
        }
    }
}

impl std::error::Error for ApiError {}

pub fn german_message(err: &anyhow::Error) -> String {
    let api = err
        .chain()
        .find_map(|cause| cause.downcast_ref::<ApiError>());
    match api {
        Some(ApiError::MissingKey) => {
            "Kein API-Key gesetzt. Trage den Key im Bereich API ein.".to_string()
        }
        Some(ApiError::Config(message)) => format!("Einstellung passt nicht: {message}"),
        Some(ApiError::Timeout { seconds }) => format!(
            "Der Anbieter hat nach {seconds} s nicht geantwortet. Prüfe die Base-URL oder versuche es später erneut."
        ),
        Some(ApiError::Connect(message)) => format!(
            "Der Anbieter ist nicht erreichbar ({message}). Prüfe Base-URL und Internetverbindung."
        ),
        Some(ApiError::Status { status, body }) => match status {
            401 | 403 => "Der Key wurde abgelehnt (HTTP 401/403). Prüfe den Key und ob das Modell freigeschaltet ist."
                .to_string(),
            404 => format!("Base-URL oder Modell nicht gefunden (HTTP 404). Antwort des Anbieters: {body}"),
            429 => "Der Anbieter bremst (HTTP 429). Warte kurz und starte erneut.".to_string(),
            500..=599 => format!(
                "Der Anbieter meldet einen Serverfehler (HTTP {status}). Drei Versuche sind fehlgeschlagen."
            ),
            _ => format!("Der Anbieter antwortet mit HTTP {status}: {body}"),
        },
        Some(ApiError::Response(message)) => {
            format!("Die Antwort des Anbieters war nicht verwertbar: {message}")
        }
        None => {
            let text = err.to_string();
            if text.trim().is_empty() {
                "Unbekannter Fehler. Details stehen in der Logdatei.".to_string()
            } else {
                text
            }
        }
    }
}
