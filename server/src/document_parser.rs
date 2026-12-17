//! Bounded Office XML and PDF passages, informed by VectorDash's retrieval recipe.
//! This module runs in a short-lived parser child, never on the capture/UI thread.
#[path = "text_encoding.rs"]
mod text_encoding;
use anyhow::{bail, ensure, Result};
use quick_xml::{events::Event, Reader};
use serde::{Deserialize, Serialize};
use std::{io::Read, path::Path};
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Part {
    pub location: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub filename_only: bool,
}
/// Retry only structural xref failures. Repoint a temporary byte buffer at an
/// existing traditional xref table; never rewrite objects or the source file.
fn pdf_text(path: &Path) -> Result<Vec<String>> {
    let original = match pdf_extract::extract_text_by_pages(path) {
        Ok(pages) => return Ok(pages),
        Err(error) => error,
    };
    let message = original.to_string();
    if !message.contains("cross reference") && !message.contains("xref") {
        return Err(original.into());
    }
    let bytes = std::fs::read(path)?;
    let Some(marker) = bytes.windows(9).rposition(|w| w == b"startxref") else {
        return Err(original.into());
    };
    let mut start = marker + 9;
    while bytes.get(start).is_some_and(u8::is_ascii_whitespace) {
        start += 1;
    }
    let mut end = start;
    while bytes.get(end).is_some_and(u8::is_ascii_digit) {
        end += 1;
    }
    if start == end {
        return Err(original.into());
    }
    // Never roll back an incremental update to an older revision's table. A
    // traditional final xref must follow all objects; xref streams need a real
    // PDF repair tool or the independent renderer, not a guessed older offset.
    let last_object=bytes[..marker].windows(6).rposition(|w|w==b"endobj").unwrap_or(0);
    let mut candidates = std::collections::VecDeque::new();
    for (offset, word) in bytes[..marker].windows(4).enumerate() {
        if word == b"xref"
            && offset>last_object
            && (offset == 0 || bytes[offset - 1].is_ascii_whitespace())
            && bytes.get(offset + 4).is_some_and(u8::is_ascii_whitespace)
        {
            candidates.push_back(offset);
            if candidates.len() > 16 {
                candidates.pop_front();
            }
        }
    }
    for offset in candidates.into_iter().rev().take(1) {
        let mut repaired = Vec::with_capacity(bytes.len() + 24);
        repaired.extend_from_slice(&bytes[..start]);
        repaired.extend_from_slice(offset.to_string().as_bytes());
        repaired.extend_from_slice(&bytes[end..]);
        if let Ok(pages) = pdf_extract::extract_text_from_mem_by_pages(&repaired) {
            if !pages.is_empty() && pages.len() <= 5000 {
                return Ok(pages);
            }
        }
    }
    Err(anyhow::anyhow!("{message}. Cross-reference recovery failed. Try saving a new PDF copy or repairing it with qpdf."))
}
const MAX_TEXT: usize = 16 * 1024 * 1024;
fn passages(parts: Vec<Part>) -> Result<Vec<Part>> {
    let mut total = 0;
    let mut out = Vec::new();
    for part in parts {
        total += part.text.len();
        ensure!(total <= MAX_TEXT, "Extracted text exceeds 16 MB");
        let chars: Vec<char> = part.text.trim().chars().collect();
        let mut offset = 0;
        while offset < chars.len() {
            let end = (offset + 1800).min(chars.len());
            out.push(Part {
                location: part.location.clone(),
                text: chars[offset..end].iter().collect(),
                filename_only: part.filename_only,
            });
            ensure!(out.len() <= 20000, "Too many document passages");
            if end == chars.len() {
                break;
            }
            offset = end - 180;
        }
    }
    Ok(out)
}
fn xml_events(
    text: &str,
) -> Result<Vec<(String, String, std::collections::HashMap<String, String>)>> {
    ensure!(
        !text.to_uppercase().contains("<!DOCTYPE") && !text.to_uppercase().contains("<!ENTITY"),
        "XML entities are not supported"
    );
    let mut reader = Reader::from_str(text);
    let mut out = Vec::new();
    let mut tag = String::new();
    loop {
        match reader.read_event()? {
            Event::Start(e) | Event::Empty(e) => {
                tag = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
                let mut attrs = std::collections::HashMap::new();
                for a in e.attributes() {
                    let a = a?;
                    attrs.insert(
                        String::from_utf8_lossy(a.key.as_ref()).into_owned(),
                        a.decode_and_unescape_value(reader.decoder())?.into_owned(),
                    );
                }
                out.push((tag.clone(), String::new(), attrs));
            }
            Event::Text(t) => {
                let value = t.xml_content()?;
                out.push((
                    tag.clone(),
                    quick_xml::escape::unescape(&value)?.into_owned(),
                    Default::default(),
                ));
            }
            Event::GeneralRef(r) => {
                let value = r.decode()?;
                let entity = format!("&{value};");
                out.push((
                    tag.clone(),
                    quick_xml::escape::unescape(&entity)?.into_owned(),
                    Default::default(),
                ));
            }
            Event::End(e) => {
                out.push((
                    format!("/{}", String::from_utf8_lossy(e.local_name().as_ref())),
                    String::new(),
                    Default::default(),
                ));
                tag.clear();
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(out)
}
fn xml_text(text: &str) -> Result<String> {
    Ok(xml_events(text)?
        .into_iter()
        .filter(|(t, _, _)| t == "t")
        .map(|(_, v, _)| v)
        .collect::<Vec<_>>()
        .join(" "))
}
pub fn safe_filename(name: &Path) -> String {
    let raw = name.to_string_lossy();
    let base = raw.rsplit(['/', '\\']).next().unwrap_or("");
    let clean: String = base.chars().filter(|c| !c.is_control()).collect();
    let trimmed = clean.trim();
    if trimmed.is_empty() {
        "unnamed".into()
    } else {
        trimmed.to_string()
    }
}
fn is_docx_zip(path: &Path) -> bool {
    let Ok(file) = std::fs::File::open(path) else {
        return false;
    };
    let Ok(mut zip) = zip::ZipArchive::new(file) else {
        return false;
    };
    zip.len() <= 10000 && zip.by_name("word/document.xml").is_ok()
}
#[cfg(test)]
pub fn extract(path: &Path) -> Result<Vec<Part>> {
    ensure!(
        std::fs::metadata(path)?.len() <= 64 * 1024 * 1024,
        "Documents are limited to 64 MB for extraction"
    );
    extract_named(path,path)
}
pub fn extract_named(path:&Path,name:&Path)->Result<Vec<Part>>{
    ensure!(std::fs::metadata(path)?.len()<=64*1024*1024,"Documents are limited to 64 MB");
    let ext = name
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    let ext = match ext.as_str() {
        "docm" => "docx",
        "xlsm" => "xlsx",
        "pptm" => "pptx",
        other => other,
    };
    if ext == "pdf" {
        let pages = pdf_text(path)?;
        ensure!(pages.len() <= 5000, "PDF exceeds 5,000 pages");
        let parts = pages
            .into_iter()
            .enumerate()
            .map(|(i, text)| Part {
                location: format!("Page {}", i + 1),
                text,
                filename_only: false,
            })
            .collect();
        return passages(parts);
    }
    if [
        "txt", "md", "csv", "tsv", "log", "json", "html", "htm", "xml",
    ]
    .contains(&ext)
    {
        let bytes = std::fs::read(path)?;
        let text = text_encoding::decode(&bytes).map_err(anyhow::Error::msg)?;
        return passages(vec![Part {
            location: "Text".into(),
            text,
            filename_only: false,
        }]);
    }
    let ext = if ext == "doc" && is_docx_zip(path) {
        "docx"
    } else {
        ext
    };
    if !["docx", "pptx", "xlsx"].contains(&ext) {
        return Ok(vec![Part {
            location: "Filename only (unsupported format)".into(),
            text: safe_filename(name),
            filename_only: true,
        }]);
    }
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path)?)?;
    ensure!(zip.len() <= 10000, "Office archive has too many entries");
    let names: Vec<String> = zip.file_names().map(str::to_owned).collect();
    let mut total = 0u64;
    let mut read = |name: &str| -> Result<String> {
        let mut entry = zip.by_name(name)?;
        let size = entry.size();
        total += size;
        ensure!(
            size <= 8 * 1024 * 1024
                && total <= 64 * 1024 * 1024
                && size / entry.compressed_size().max(1) <= 250,
            "Office decompression limit exceeded"
        );
        let mut bytes = Vec::new();
        entry
            .by_ref()
            .take(8 * 1024 * 1024 + 1)
            .read_to_end(&mut bytes)?;
        Ok(String::from_utf8(bytes)?)
    };
    let mut parts = Vec::new();
    match ext {
        "docx" => {
            for name in names.iter().filter(|n| {
                n.as_str() == "word/document.xml"
                    || ((n.starts_with("word/header") || n.starts_with("word/footer"))
                        && n.ends_with(".xml"))
            }) {
                parts.push(Part {
                    location: name.clone(),
                    text: xml_text(&read(name)?)?,
                    filename_only: false,
                });
            }
        }
        "pptx" => {
            let mut slides: Vec<_> = names
                .iter()
                .filter_map(|n| {
                    n.strip_prefix("ppt/slides/slide")?
                        .strip_suffix(".xml")?
                        .parse::<usize>()
                        .ok()
                        .map(|num| (num, n))
                })
                .collect();
            slides.sort_by_key(|v| v.0);
            for (num, name) in slides {
                parts.push(Part {
                    location: format!("Slide {num}"),
                    text: xml_text(&read(name)?)?,
                    filename_only: false,
                });
            }
        }
        "xlsx" => {
            let mut shared = Vec::new();
            if names.iter().any(|n| n == "xl/sharedStrings.xml") {
                let mut value = String::new();
                for (tag, text, _) in xml_events(&read("xl/sharedStrings.xml")?)? {
                    if tag == "si" {
                        value.clear();
                    }
                    if tag == "t" {
                        value.push_str(&text);
                    }
                    if tag == "/si" {
                        shared.push(value.clone());
                    }
                }
            }
            let relations = xml_events(&read("xl/_rels/workbook.xml.rels")?)?;
            let workbook = xml_events(&read("xl/workbook.xml")?)?;
            for (tag, _, attrs) in workbook {
                if tag != "sheet" {
                    continue;
                }
                let label = attrs.get("name").cloned().unwrap_or_default();
                let id = attrs.get("r:id");
                let Some(target) = relations.iter().find_map(|(tag, _, a)| {
                    if tag == "Relationship"
                        && a.get("Id") == id
                        && a.get("TargetMode").map(String::as_str) != Some("External")
                    {
                        a.get("Target").cloned()
                    } else {
                        None
                    }
                }) else {
                    continue;
                };
                let name = if target.starts_with('/') {
                    target.trim_start_matches('/').to_string()
                } else {
                    format!("xl/{target}")
                };
                ensure!(!name.contains(".."), "Invalid worksheet relationship");
                let mut lines = Vec::new();
                let (mut cell, mut kind, mut value) = (String::new(), String::new(), String::new());
                for (tag, text, a) in xml_events(&read(&name)?)? {
                    if tag == "c" {
                        cell = a.get("r").cloned().unwrap_or_default();
                        kind = a.get("t").cloned().unwrap_or_default();
                        value.clear();
                    }
                    if tag == "v" || tag == "t" {
                        value.push_str(&text);
                    }
                    if tag == "/c" {
                        let text = if kind == "s" {
                            value
                                .parse::<usize>()
                                .ok()
                                .and_then(|n| shared.get(n))
                                .cloned()
                                .unwrap_or_default()
                        } else {
                            value.clone()
                        };
                        if !text.is_empty() {
                            lines.push(format!("{cell}: {text}"));
                        }
                    }
                }
                parts.push(Part {
                    location: format!("Worksheet {label}"),
                    text: lines.join("\n"),
                    filename_only: false,
                });
            }
        }
        _ => bail!("Unsupported document"),
    }
    passages(parts)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_text_passages_keep_tail() {
        let text = "x".repeat(5000) + " tail-marker";
        let parts = passages(vec![Part {
            location: "Page 8".into(),
            text,
            filename_only: false,
        }])
        .unwrap();
        assert!(parts.last().unwrap().text.ends_with("tail-marker"));
        assert!(parts
            .iter()
            .all(|p| p.text.chars().count() <= 1800 && p.location == "Page 8"));
    }
    #[test]
    fn entity_declarations_are_rejected() {
        assert!(xml_text("<!DOCTYPE x><a:t>bad</a:t>").is_err());
    }
    #[test]
    fn unsupported_fallback_uses_original_name_not_uuid_storage_path() {
        let dir = tempfile::tempdir().unwrap();
        let uuid_path = dir.path().join("550e8400-e29b-41d4-a716-446655440000");
        std::fs::write(&uuid_path, b"\xd0\xcf\x11\xe0synthetic-legacy-doc").unwrap();
        let parts = extract_named(&uuid_path, Path::new("original.doc")).unwrap();
        assert_eq!(parts.len(), 1);
        assert!(parts[0].filename_only);
        assert_eq!(parts[0].text, "original.doc");
        assert!(!parts[0].text.contains("550e8400"));
    }
    #[test]
    fn mislabeled_docx_zip_with_doc_extension_extracts_xml_passages() {
        let dir = tempfile::tempdir().unwrap();
        let uuid_path = dir.path().join("660e8400-e29b-41d4-a716-446655440000");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&uuid_path).unwrap());
        zip.start_file("word/document.xml", zip::write::SimpleFileOptions::default())
            .unwrap();
        use std::io::Write;
        zip.write_all(b"<w:document xmlns:w='w'><w:p><w:t>Mislabeled DOCX body</w:t></w:p></w:document>")
            .unwrap();
        zip.finish().unwrap();
        let parts = extract_named(&uuid_path, Path::new("mislabeled.doc")).unwrap();
        assert_eq!(parts.len(), 1);
        assert!(!parts[0].filename_only);
        assert!(parts[0].text.contains("Mislabeled DOCX body"));
    }
}

#[cfg(test)]
mod office_tests {
    use super::*;
    use std::io::Write;
    fn office(ext: &str, entries: &[(&str, &str)]) -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(format!("fixture.{ext}"));
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        for (name, text) in entries {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        (dir, path)
    }
    #[test]
    fn docx_body_header_footer_and_entities() {
        let(_dir,path)=office("docx",&[("word/document.xml","<w:document xmlns:w='w'><w:p><w:t>Budget &amp; decision</w:t></w:p></w:document>"),("word/header1.xml","<w:p xmlns:w='w'><w:t>Header marker</w:t></w:p>"),("word/footer1.xml","<w:p xmlns:w='w'><w:t>Footer marker</w:t></w:p>")]);
        let parts = extract(&path).unwrap();
        assert_eq!(parts.len(), 3);
        assert!(parts.iter().any(|p| p.text.contains('&')));
        assert!(parts.iter().any(|p| p.text.contains("Header marker")));
        assert!(parts.iter().any(|p| p.text.contains("Footer marker")));
    }
    #[test]
    fn pptx_slide_numbers_sort_numerically() {
        let (_dir, path) = office(
            "pptx",
            &[
                (
                    "ppt/slides/slide10.xml",
                    "<a:t xmlns:a='a'>Last slide</a:t>",
                ),
                (
                    "ppt/slides/slide2.xml",
                    "<a:t xmlns:a='a'>Earlier slide</a:t>",
                ),
            ],
        );
        let parts = extract(&path).unwrap();
        assert_eq!(parts[0].location, "Slide 2");
        assert_eq!(parts[1].location, "Slide 10");
    }
    #[test]
    fn xlsx_relationships_shared_strings_and_cached_formula_values() {
        let(_dir,path)=office("xlsx",&[("xl/workbook.xml","<workbook xmlns:r='r'><sheets><sheet name='Budget' r:id='rId1'/></sheets></workbook>"),("xl/_rels/workbook.xml.rels","<Relationships><Relationship Id='rId1' Target='worksheets/sheet2.xml'/></Relationships>"),("xl/sharedStrings.xml","<sst><si><t>Revenue</t></si></sst>"),("xl/worksheets/sheet2.xml","<worksheet><sheetData><row><c r='A1' t='s'><v>0</v></c><c r='B1'><f>SUM(X1:X2)</f><v>42</v></c></row></sheetData></worksheet>")]);
        let parts = extract(&path).unwrap();
        assert_eq!(parts[0].location, "Worksheet Budget");
        assert!(parts[0].text.contains("A1: Revenue"));
        assert!(parts[0].text.contains("B1: 42"));
        assert!(!parts[0].text.contains("SUM("));
    }
    #[test]
    fn pdf_page_locations_and_text() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fixture.pdf");
        let objects=vec!["<< /Type /Catalog /Pages 2 0 R >>".to_string(),"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>".into(),"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),{let content="BT /F1 12 Tf 40 740 Td (Attachment clause marker) Tj ET";format!("<< /Length {} >>\nstream\n{}\nendstream",content.len(),content)}];
        let mut pdf = b"%PDF-1.4\n".to_vec();
        let mut offsets = vec![0];
        for (i, obj) in objects.iter().enumerate() {
            offsets.push(pdf.len());
            pdf.extend_from_slice(format!("{} 0 obj\n{}\nendobj\n", i + 1, obj).as_bytes());
        }
        let xref = pdf.len();
        pdf.extend_from_slice(
            format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
        );
        for off in offsets.iter().skip(1) {
            pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        pdf.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF",
                objects.len() + 1
            )
            .as_bytes(),
        );
        std::fs::write(&path, pdf).unwrap();
        let parts = extract(&path).unwrap();
        assert_eq!(parts[0].location, "Page 1");
        assert!(parts[0].text.contains("Attachment clause marker"));
    }
}
