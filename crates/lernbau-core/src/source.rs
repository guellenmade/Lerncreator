use std::path::{Path, PathBuf};

use anyhow::{bail, Result};

use crate::chunk::normalize_text;
use crate::parse;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceKind {
    Text,
    Markdown,
    Pdf,
    Docx,
}

impl SourceKind {
    pub fn from_path(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "txt" => Some(Self::Text),
            "md" | "markdown" => Some(Self::Markdown),
            "pdf" => Some(Self::Pdf),
            "docx" => Some(Self::Docx),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Text => "TXT",
            Self::Markdown => "MD",
            Self::Pdf => "PDF",
            Self::Docx => "DOCX",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceSpec {
    pub path: PathBuf,
    pub level: u8,
    pub subject: String,
    pub language: String,
    pub target_items: usize,
}

impl SourceSpec {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            level: 1,
            subject: String::new(),
            language: "Deutsch".to_string(),
            target_items: 10,
        }
    }

    pub fn file_name(&self) -> String {
        self.path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.path.to_string_lossy().into_owned())
    }

    pub fn slug(&self) -> String {
        let stem = self
            .path
            .file_stem()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        slugify(&stem)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnitLabel {
    Page(usize),
    Paragraph(usize),
}

impl UnitLabel {
    pub fn suffix(self) -> String {
        match self {
            Self::Page(number) => format!("s.{number}"),
            Self::Paragraph(number) => format!("abs.{number}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceUnit {
    pub label: UnitLabel,
    pub text: String,
    pub heading: bool,
}

#[derive(Clone, Debug)]
pub struct ParsedSource {
    pub path: PathBuf,
    pub file_name: String,
    pub kind: SourceKind,
    pub units: Vec<SourceUnit>,
    pub warnings: Vec<String>,
}

impl ParsedSource {
    pub fn total_chars(&self) -> usize {
        self.units
            .iter()
            .map(|unit| unit.text.chars().count())
            .sum()
    }

    pub fn source_ref(&self, label: UnitLabel) -> String {
        format!("{}#{}", self.file_name, label.suffix())
    }
}

pub fn parse_file(path: &Path) -> Result<ParsedSource> {
    let kind = match SourceKind::from_path(path) {
        Some(kind) => kind,
        None => bail!(
            "Dateityp wird nicht unterstützt: {}. Erlaubt sind PDF, DOCX, TXT und MD.",
            path.file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.to_string_lossy().into_owned())
        ),
    };
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned());
    let mut parsed = match kind {
        SourceKind::Text => parse::text::parse_text(path, kind, false)?,
        SourceKind::Markdown => parse::text::parse_text(path, kind, true)?,
        SourceKind::Pdf => parse::pdf::parse_pdf(path)?,
        SourceKind::Docx => parse::docx::parse_docx(path)?,
    };
    parsed.path = path.to_path_buf();
    parsed.file_name = file_name;
    for unit in &mut parsed.units {
        unit.text = normalize_text(&unit.text);
    }
    parsed.units.retain(|unit| !unit.text.trim().is_empty());
    if parsed.units.is_empty() {
        bail!(
            "In {} wurde kein Text gefunden. Bei gescannten PDFs fehlt die Textebene; OCR ist nicht Teil von lernbau.",
            parsed.file_name
        );
    }
    Ok(parsed)
}

pub fn slugify(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut last_dash = true;
    for ch in input.chars() {
        let mapped = match ch {
            'ä' | 'Ä' => 'a',
            'ö' | 'Ö' => 'o',
            'ü' | 'Ü' => 'u',
            'ß' => 's',
            other => other,
        };
        if mapped.is_ascii_alphanumeric() {
            out.push(mapped.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "lernbau".to_string()
    } else {
        trimmed.to_string()
    }
}
