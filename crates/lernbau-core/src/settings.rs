use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result};
use directories::BaseDirs;
use serde::{Deserialize, Serialize};

pub const DEFAULT_BASE_URL: &str = "https://api.openai.com/v1";
pub const DEFAULT_MODEL: &str = "gpt-4o-mini";
pub const DEFAULT_OUT_ROOT: &str = "out";
pub const DEFAULT_LANGUAGE: &str = "Deutsch";

fn default_base_url() -> String {
    DEFAULT_BASE_URL.to_string()
}

fn default_model() -> String {
    DEFAULT_MODEL.to_string()
}

fn default_out_root() -> String {
    DEFAULT_OUT_ROOT.to_string()
}

fn default_language() -> String {
    DEFAULT_LANGUAGE.to_string()
}

fn default_level() -> u8 {
    1
}

fn default_target() -> usize {
    10
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SourceSetting {
    pub path: String,
    #[serde(default = "default_level")]
    pub level: u8,
    #[serde(default)]
    pub subject: String,
    #[serde(default = "default_language")]
    pub language: String,
    #[serde(default = "default_target")]
    pub target_items: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Settings {
    #[serde(default = "default_base_url")]
    pub base_url: String,
    #[serde(default = "default_model")]
    pub model: String,
    #[serde(default)]
    pub save_key: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
    #[serde(default)]
    pub use_cache: bool,
    #[serde(default = "default_out_root")]
    pub out_root: String,
    #[serde(default)]
    pub sources: Vec<SourceSetting>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            base_url: default_base_url(),
            model: default_model(),
            save_key: false,
            api_key: None,
            use_cache: true,
            out_root: default_out_root(),
            sources: Vec::new(),
        }
    }
}

impl Settings {
    pub fn load() -> (Self, Option<String>) {
        let Some(path) = config_path() else {
            return (
                Self::default(),
                Some("Kein Konfigurationsordner gefunden.".to_string()),
            );
        };
        if !path.exists() {
            return (Self::default(), None);
        }
        match fs::read_to_string(&path) {
            Ok(text) => match toml::from_str::<Settings>(&text) {
                Ok(mut settings) => {
                    if !settings.save_key {
                        settings.api_key = None;
                    }
                    (settings, None)
                }
                Err(err) => (
                    Self::default(),
                    Some(format!(
                        "Die Einstellungsdatei {} ist nicht lesbar ({err}). Es gelten die Standardwerte.",
                        path.display()
                    )),
                ),
            },
            Err(err) => (
                Self::default(),
                Some(format!(
                    "Die Einstellungsdatei {} ist nicht lesbar ({err}). Es gelten die Standardwerte.",
                    path.display()
                )),
            ),
        }
    }

    pub fn key_for_saving(&self) -> Option<String> {
        if !self.save_key {
            return None;
        }
        self.api_key
            .as_ref()
            .map(|key| key.trim().to_string())
            .filter(|key| !key.is_empty())
    }

    pub fn to_toml(&self) -> Result<String> {
        let mut copy = self.clone();
        if !copy.save_key {
            copy.api_key = None;
        }
        toml::to_string_pretty(&copy).context("Einstellungen nicht serialisierbar")
    }

    pub fn save(&self) -> Result<PathBuf> {
        let path = config_path().context("Kein Konfigurationsordner gefunden.")?;
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)
                .with_context(|| format!("Ordner {} nicht anlegbar", dir.display()))?;
        }
        let text = self.to_toml()?;
        fs::write(&path, text)
            .with_context(|| format!("Einstellungen nicht schreibbar: {}", path.display()))?;
        restrict_permissions(&path);
        Ok(path)
    }
}

#[cfg(unix)]
fn restrict_permissions(path: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(metadata) = fs::metadata(path) {
        let mut permissions = metadata.permissions();
        permissions.set_mode(0o600);
        let _ = fs::set_permissions(path, permissions);
    }
}

#[cfg(not(unix))]
fn restrict_permissions(_path: &std::path::Path) {}

pub fn config_dir() -> Option<PathBuf> {
    BaseDirs::new().map(|dirs| dirs.config_dir().join("lernbau"))
}

pub fn config_path() -> Option<PathBuf> {
    config_dir().map(|dir| dir.join("config.toml"))
}

pub fn log_path() -> Option<PathBuf> {
    config_dir().map(|dir| dir.join("lauf.log"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings_with_key(save_key: bool) -> Settings {
        Settings {
            save_key,
            api_key: Some("sk-test-nur-fuer-den-test".to_string()),
            ..Settings::default()
        }
    }

    #[test]
    fn key_never_reaches_the_file_without_opt_in() {
        let settings = settings_with_key(false);
        let text = settings.to_toml().unwrap();
        assert!(!text.contains("sk-test"), "Key steht in der Datei: {text}");
        assert!(
            !text.contains("api_key"),
            "api_key steht in der Datei: {text}"
        );
        assert!(settings.key_for_saving().is_none());
    }

    #[test]
    fn key_is_written_only_when_the_checkbox_is_set() {
        let settings = settings_with_key(true);
        let text = settings.to_toml().unwrap();
        assert!(text.contains("sk-test-nur-fuer-den-test"));
        assert!(text.contains("save_key = true"));
        assert_eq!(
            settings.key_for_saving().as_deref(),
            Some("sk-test-nur-fuer-den-test")
        );
    }

    #[test]
    fn default_settings_hold_no_key_and_no_sources() {
        let settings = Settings::default();
        assert!(settings.api_key.is_none());
        assert!(!settings.save_key);
        assert!(settings.use_cache);
        assert_eq!(settings.out_root, "out");
        assert!(settings.sources.is_empty());
    }

    #[test]
    fn toml_roundtrip_keeps_sources_and_output_folder() {
        let settings = Settings {
            out_root: "ergebnisse".to_string(),
            model: "mein-modell".to_string(),
            sources: vec![SourceSetting {
                path: "/tmp/biologie.pdf".to_string(),
                level: 2,
                subject: "Biologie".to_string(),
                language: "Deutsch".to_string(),
                target_items: 12,
            }],
            ..Settings::default()
        };
        let text = settings.to_toml().unwrap();
        let parsed: Settings = toml::from_str(&text).unwrap();
        assert_eq!(parsed.out_root, "ergebnisse");
        assert_eq!(parsed.model, "mein-modell");
        assert_eq!(parsed.sources.len(), 1);
        assert_eq!(parsed.sources[0].level, 2);
        assert_eq!(parsed.sources[0].target_items, 12);
    }

    #[test]
    fn config_path_ends_in_lernbau_config_toml() {
        if let Some(path) = config_path() {
            assert!(path.ends_with("lernbau/config.toml"), "{}", path.display());
        }
        if let Some(path) = log_path() {
            assert!(path.ends_with("lernbau/lauf.log"), "{}", path.display());
        }
    }
}
