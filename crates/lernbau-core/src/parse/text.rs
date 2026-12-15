use std::fs;
use std::path::Path;

use anyhow::{Context, Result};

use crate::chunk::is_heading_line;
use crate::source::{ParsedSource, SourceKind, SourceUnit, UnitLabel};

pub fn parse_text(path: &Path, kind: SourceKind, markdown: bool) -> Result<ParsedSource> {
    let bytes = fs::read(path).with_context(|| format!("Datei {} nicht lesbar", path.display()))?;
    let raw = match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(err) => String::from_utf8_lossy(err.as_bytes()).into_owned(),
    };
    let unified = raw.replace("\r\n", "\n").replace('\r', "\n");
    let mut units = Vec::new();
    let mut index = 0usize;
    for block in unified.split("\n\n") {
        let trimmed = block.trim();
        if trimmed.is_empty() {
            continue;
        }
        index += 1;
        let heading = markdown
            && trimmed
                .lines()
                .next()
                .map(|line| line.trim_start().starts_with('#'))
                .unwrap_or(false);
        let heading = heading || (markdown && is_heading_line(trimmed) && !trimmed.contains('\n'));
        units.push(SourceUnit {
            label: UnitLabel::Paragraph(index),
            text: trimmed.to_string(),
            heading,
        });
    }
    Ok(ParsedSource {
        path: path.to_path_buf(),
        file_name: path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        kind,
        units,
        warnings: Vec::new(),
    })
}
