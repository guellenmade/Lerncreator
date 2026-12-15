use std::io::Write;
use std::path::Path;

use lernbau_core::parse::docx::{extract_paragraphs, parse_docx};
use lernbau_core::parse::pdf::{parse_pdf, PDF_MIN_PAGE_CHARS};
use lernbau_core::parse_file;
use lernbau_core::source::{SourceKind, UnitLabel};

fn write_docx(path: &Path, document_xml: &str) {
    let file = std::fs::File::create(path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("[Content_Types].xml", options).unwrap();
    zip.write_all(br#"<?xml version="1.0"?><Types/>"#).unwrap();
    zip.start_file("word/document.xml", options).unwrap();
    zip.write_all(document_xml.as_bytes()).unwrap();
    zip.finish().unwrap();
}

fn docx_xml(paragraphs: &[&str]) -> String {
    let mut body = String::new();
    for text in paragraphs {
        body.push_str(&format!(
            "<w:p><w:pPr><w:pStyle w:val=\"Normal\"/></w:pPr><w:r><w:t xml:space=\"preserve\">{text}</w:t></w:r></w:p>"
        ));
    }
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}</w:body></w:document>"#
    )
}

#[test]
fn txt_is_split_into_paragraphs_with_references() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notizen.txt");
    std::fs::write(
        &path,
        "Erster Absatz über Photosynthese.\n\nZweiter Absatz über Chlorophyll.\n\nDritter Absatz über Licht.",
    )
    .unwrap();

    let parsed = parse_file(&path).unwrap();
    assert_eq!(parsed.kind, SourceKind::Text);
    assert_eq!(parsed.file_name, "notizen.txt");
    assert_eq!(parsed.units.len(), 3);
    assert_eq!(parsed.units[0].label, UnitLabel::Paragraph(1));
    assert_eq!(parsed.units[1].text, "Zweiter Absatz über Chlorophyll.");
    assert_eq!(
        parsed.source_ref(UnitLabel::Paragraph(2)),
        "notizen.txt#abs.2"
    );
    assert!(parsed.warnings.is_empty());
}

#[test]
fn markdown_marks_headings() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("skript.md");
    std::fs::write(
        &path,
        "# Zellbiologie\n\nDie Zelle ist die kleinste Einheit.\n\n## Zellkern\n\nDer Kern enthält die DNA.",
    )
    .unwrap();
    let parsed = parse_file(&path).unwrap();
    assert_eq!(parsed.kind, SourceKind::Markdown);
    assert_eq!(parsed.units.len(), 4);
    assert!(parsed.units[0].heading);
    assert_eq!(parsed.units[0].text, "# Zellbiologie");
    assert!(!parsed.units[1].heading);
    assert!(parsed.units[2].heading);
}

#[test]
fn docx_text_comes_from_w_t_elements_only() {
    let xml = docx_xml(&[
        "Kapitel eins",
        "Die Mitochondrien liefern Energie.",
        "Die Ribosomen bauen Proteine.",
    ]);
    let paragraphs = extract_paragraphs(&xml).unwrap();
    assert_eq!(paragraphs.len(), 3);
    assert_eq!(paragraphs[0], "Kapitel eins");
    assert_eq!(paragraphs[2], "Die Ribosomen bauen Proteine.");
}

#[test]
fn docx_ignores_runs_outside_w_t_and_keeps_split_runs() {
    let xml: &str = r#"<?xml version="1.0"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>
<w:p><w:r><w:t>Zusammen</w:t></w:r><w:r><w:t>gesetzt</w:t></w:r></w:p>
<w:p><w:r><w:instrText>FELD-CONTENT</w:instrText></w:r><w:r><w:t>Sichtbarer Text</w:t></w:r><w:t>NICHT-SCHLUESSEL</w:t></w:p>
</w:body></w:document>"#;
    let paragraphs = extract_paragraphs(xml).unwrap();
    assert_eq!(paragraphs[0], "Zusammengesetzt");
    assert_eq!(paragraphs[1], "Sichtbarer TextNICHT-SCHLUESSEL");
}

#[test]
fn docx_file_is_parsed_into_units() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("biologie.docx");
    write_docx(
        &path,
        &docx_xml(&[
            "Zellorganellen",
            "Der Zellkern speichert die Erbinformation.",
            "Die Vakuole speichert Wasser.",
        ]),
    );

    let parsed = parse_docx(&path).unwrap();
    assert_eq!(parsed.kind, SourceKind::Docx);
    assert_eq!(parsed.units.len(), 3);
    assert_eq!(parsed.units[1].label, UnitLabel::Paragraph(2));
    assert_eq!(
        parsed.units[1].text,
        "Der Zellkern speichert die Erbinformation."
    );

    let via_dispatch = parse_file(&path).unwrap();
    assert_eq!(via_dispatch.kind, SourceKind::Docx);
    assert_eq!(via_dispatch.units.len(), 3);
    assert_eq!(
        via_dispatch.source_ref(UnitLabel::Paragraph(3)),
        "biologie.docx#abs.3"
    );
}

#[test]
fn docx_without_document_xml_fails_with_german_message() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("kaputt.docx");
    let file = std::fs::File::create(&path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default();
    zip.start_file("word/other.xml", options).unwrap();
    zip.write_all(b"<x/>").unwrap();
    zip.finish().unwrap();

    let err = parse_file(&path).unwrap_err();
    let message = err.to_string();
    assert!(
        message.contains("word/document.xml"),
        "unerwartete Meldung: {message}"
    );
}

#[test]
fn unsupported_extension_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bild.png");
    std::fs::write(&path, b"kein Text").unwrap();
    let err = parse_file(&path).unwrap_err();
    assert!(err.to_string().contains("nicht unterstützt"));
}

#[test]
fn broken_pdf_reports_a_readable_error_instead_of_panicking() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("kaputt.pdf");
    std::fs::write(&path, b"%PDF-1.4 dies ist kein gueltiges PDF").unwrap();
    let result = parse_pdf(&path);
    assert!(result.is_err(), "kaputtes PDF muss einen Fehler liefern");
    let message = result.unwrap_err().to_string();
    assert!(
        message.contains("nicht lesbar"),
        "unerwartete Meldung: {message}"
    );
}

fn build_pdf(pages: &[&str]) -> Vec<u8> {
    let mut objects: Vec<String> = Vec::new();
    let page_count = pages.len();
    let kid_ids: Vec<usize> = (0..page_count).map(|index| 4 + index * 2).collect();
    objects.push("<< /Type /Catalog /Pages 2 0 R >>".to_string());
    let kids = kid_ids
        .iter()
        .map(|id| format!("{id} 0 R"))
        .collect::<Vec<_>>()
        .join(" ");
    objects.push(format!(
        "<< /Type /Pages /Kids [{kids}] /Count {page_count} >>"
    ));
    objects.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string());
    for (index, text) in pages.iter().enumerate() {
        let content_id = kid_ids[index] + 1;
        let stream = format!("BT /F1 11 Tf 40 780 Td ({text}) Tj ET");
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 3 0 R >> >> /Contents {content_id} 0 R >>"
        ));
        objects.push(format!(
            "<< /Length {} >>\nstream\n{stream}\nendstream",
            stream.len()
        ));
    }
    let mut out = String::from("%PDF-1.4\n");
    let mut offsets: Vec<usize> = Vec::new();
    for (index, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.push_str(&format!("{} 0 obj\n{body}\nendobj\n", index + 1));
    }
    let xref_offset = out.len();
    out.push_str(&format!("xref\n0 {}\n", objects.len() + 1));
    out.push_str("0000000000 65535 f \n");
    for offset in &offsets {
        out.push_str(&format!("{offset:010} 00000 n \n"));
    }
    out.push_str(&format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n",
        objects.len() + 1
    ));
    out.into_bytes()
}

#[test]
fn pdf_pages_become_units_and_thin_pages_are_reported() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("skript.pdf");
    let long_line =
        "Die Photosynthese wandelt Lichtenergie in chemische Energie um und ".to_string();
    let mut long_page = String::new();
    while long_page.chars().count() < PDF_MIN_PAGE_CHARS + 40 {
        long_page.push_str(&long_line);
    }
    let long_page = long_page.replace(['(', ')'], "");
    std::fs::write(&path, build_pdf(&[&long_page, "kurz"])).unwrap();

    let parsed = parse_pdf(&path).unwrap();
    assert!(
        !parsed.units.is_empty(),
        "aus dem PDF wurde kein Text gewonnen"
    );
    assert!(
        parsed
            .units
            .iter()
            .any(|unit| matches!(unit.label, UnitLabel::Page(1))),
        "Seite 1 fehlt"
    );
    assert!(
        !parsed.warnings.is_empty(),
        "Hinweis auf die dünne Seite fehlt"
    );
    assert!(parsed.warnings[0].contains("ohne Textebene"));
}
