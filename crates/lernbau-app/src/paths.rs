use std::path::{Path, PathBuf};

use anyhow::{bail, Result};

use lernbau_core::settings::Settings;

pub const DEFAULT_OUT_ROOT: &str = "out";
pub const CACHE_DIR: &str = ".cache";
pub const TEMPLATE_PATH: &str = "templates/player.html.tmpl";

pub fn out_root(settings: &Settings) -> PathBuf {
    let value = settings.out_root.trim();
    if value.is_empty() {
        PathBuf::from(DEFAULT_OUT_ROOT)
    } else {
        PathBuf::from(value)
    }
}

pub fn cache_dir() -> PathBuf {
    PathBuf::from(CACHE_DIR)
}

pub fn template_path() -> Option<PathBuf> {
    let path = PathBuf::from(TEMPLATE_PATH);
    if path.exists() {
        Some(path)
    } else {
        None
    }
}

pub fn open_file(path: &Path) -> Result<()> {
    if !path.exists() {
        bail!("Die Datei {} gibt es nicht mehr.", path.display());
    }
    open::that(path).map_err(|err| anyhow::anyhow!("Browser konnte nicht geöffnet werden: {err}"))
}

pub fn open_dir(path: &Path) -> Result<()> {
    if !path.exists() {
        bail!("Den Ordner {} gibt es nicht mehr.", path.display());
    }
    open::that(path).map_err(|err| anyhow::anyhow!("Ordner konnte nicht geöffnet werden: {err}"))
}
