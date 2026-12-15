use std::path::Path;

use anyhow::{Context, Result};

use crate::chunk::normalize_text;
use crate::source::{ParsedSource, SourceKind, SourceUnit, UnitLabel};

pub const PDF_MIN_PAGE_CHARS: usize = 200;

pub fn parse_pdf(path: &Path) -> Result<ParsedSource> {
    let pages = pdf_extract::extract_text_by_pages(path)
        .with_context(|| format!("PDF {} nicht lesbar", path.display()))?;
    let mut units = Vec::new();
    let mut warnings = Vec::new();
    let mut thin_pages = Vec::new();
    for (offset, page_text) in pages.iter().enumerate() {
        let number = offset + 1;
        let text = normalize_text(page_text);
        let chars = text.chars().count();
        if chars < PDF_MIN_PAGE_CHARS {
            thin_pages.push(number);
        }
        if chars == 0 {
            continue;
        }
        units.push(SourceUnit {
            label: UnitLabel::Page(number),
            text,
            heading: false,
        });
    }
    if !thin_pages.is_empty() {
        warnings.push(format!(
            "PDF: {} von {} Seiten haben unter {PDF_MIN_PAGE_CHARS} Zeichen (Seite/n {}). Das deutet auf einen Scan ohne Textebene hin; OCR gibt es in lernbau nicht.",
            thin_pages.len(),
            pages.len(),
            thin_pages
                .iter()
                .take(10)
                .map(|number| number.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    Ok(ParsedSource {
        path: path.to_path_buf(),
        file_name: path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        kind: SourceKind::Pdf,
        units,
        warnings,
    })
}
