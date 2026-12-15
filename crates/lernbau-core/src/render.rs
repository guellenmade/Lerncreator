use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use serde::Serialize;

use crate::item::Item;

pub const EMBEDDED_TEMPLATE: &str = include_str!("../../../templates/player.html.tmpl");

#[derive(Clone, Debug, Serialize)]
pub struct PlayerMeta {
    pub title: String,
    pub source_note: String,
    pub language: String,
    pub generated_at: String,
}

impl Default for PlayerMeta {
    fn default() -> Self {
        Self {
            title: "Lernbau".to_string(),
            source_note: String::new(),
            language: "Deutsch".to_string(),
            generated_at: String::new(),
        }
    }
}

#[derive(Serialize)]
struct PlayerData<'a> {
    version: u32,
    items: &'a [Item],
    meta: &'a PlayerMeta,
}

pub fn escape_script_json(json: &str) -> String {
    json.replace("</", "<\\/")
}

pub fn template_source(path: Option<&Path>) -> String {
    if let Some(path) = path {
        if let Ok(text) = fs::read_to_string(path) {
            return text;
        }
    }
    EMBEDDED_TEMPLATE.to_string()
}

pub fn render_player(items: &[Item], meta: &PlayerMeta, template: &str) -> Result<String> {
    let mut env = minijinja::Environment::new();
    env.set_auto_escape_callback(|_name| minijinja::AutoEscape::None);
    env.add_template("player", template)
        .context("Player-Template ist nicht gültig")?;
    let template = env
        .get_template("player")
        .context("Player-Template fehlt")?;
    let data = PlayerData {
        version: 1,
        items,
        meta,
    };
    let data_json = escape_script_json(
        &serde_json::to_string(&data).context("Player-Daten nicht serialisierbar")?,
    );
    template
        .render(minijinja::context! {
            data_json => data_json,
            title => meta.title.as_str(),
            source_note => meta.source_note.as_str(),
            item_count => items.len(),
        })
        .context("Player-Template nicht renderbar")
}
