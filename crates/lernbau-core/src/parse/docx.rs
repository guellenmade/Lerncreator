use std::fs::File;
use std::io::Read;
use std::path::Path;

use anyhow::{anyhow, Context, Result};
use quick_xml::events::Event as XmlEvent;
use quick_xml::Reader;

use crate::source::{ParsedSource, SourceKind, SourceUnit, UnitLabel};

pub const DOCX_MAIN_PART: &str = "word/document.xml";

pub fn parse_docx(path: &Path) -> Result<ParsedSource> {
    let file =
        File::open(path).with_context(|| format!("Datei {} nicht lesbar", path.display()))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|err| anyhow!("DOCX konnte nicht geöffnet werden ({err})."))?;
    let mut xml = String::new();
    {
        let mut entry = archive.by_name(DOCX_MAIN_PART).map_err(|_| {
            anyhow!(
                "DOCX enthält {DOCX_MAIN_PART} nicht. Ist die Datei wirklich ein Word-Dokument?"
            )
        })?;
        entry
            .read_to_string(&mut xml)
            .with_context(|| format!("{DOCX_MAIN_PART} nicht lesbar"))?;
    }
    let paragraphs = extract_paragraphs(&xml)?;
    let mut units = Vec::new();
    for (offset, text) in paragraphs.iter().enumerate() {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            continue;
        }
        units.push(SourceUnit {
            label: UnitLabel::Paragraph(offset + 1),
            text: trimmed.to_string(),
            heading: false,
        });
    }
    Ok(ParsedSource {
        path: path.to_path_buf(),
        file_name: path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        kind: SourceKind::Docx,
        units,
        warnings: Vec::new(),
    })
}

pub fn extract_paragraphs(xml: &str) -> Result<Vec<String>> {
    let mut reader = Reader::from_str(xml);
    let mut paragraphs: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut in_text = false;
    loop {
        match reader.read_event() {
            Ok(XmlEvent::Start(element)) => {
                let local = element.local_name();
                match local.as_ref() {
                    b"t" => in_text = true,
                    b"p" => current.clear(),
                    _ => {}
                }
            }
            Ok(XmlEvent::Empty(element)) => {
                if element.local_name().as_ref() == b"p" {
                    paragraphs.push(String::new());
                }
            }
            Ok(XmlEvent::End(element)) => match element.local_name().as_ref() {
                b"t" => in_text = false,
                b"p" => {
                    paragraphs.push(std::mem::take(&mut current));
                    in_text = false;
                }
                _ => {}
            },
            Ok(XmlEvent::Text(text)) => {
                if in_text {
                    let decoded = text.unescape().map_err(|err| {
                        anyhow!("Text in {DOCX_MAIN_PART} nicht dekodierbar: {err}")
                    })?;
                    current.push_str(&decoded);
                }
            }
            Ok(XmlEvent::CData(data)) => {
                if in_text {
                    current.push_str(&String::from_utf8_lossy(&data));
                }
            }
            Ok(XmlEvent::Eof) => break,
            Ok(_) => {}
            Err(err) => return Err(anyhow!("{DOCX_MAIN_PART} ist kein gültiges XML: {err}")),
        }
    }
    if !current.trim().is_empty() {
        paragraphs.push(current);
    }
    Ok(paragraphs)
}
