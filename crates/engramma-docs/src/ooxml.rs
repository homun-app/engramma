// SPDX-License-Identifier: Apache-2.0

//! Shared helpers for OOXML packages (`.docx`, `.pptx`, `.xlsx`):
//! bounded ZIP reading (zip-bomb protection), package sniffing, XML attribute
//! helpers, and `docProps/core.xml` title extraction.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use quick_xml::Reader;
use quick_xml::events::{BytesRef, BytesStart, Event};
use zip::ZipArchive;

use crate::{MIME_DOCX, MIME_PPTX, MIME_XLSX, ReadError};

/// Maximum uncompressed bytes read from any single XML entry inside an OOXML
/// archive (50 MiB) to guard against hostile zip bombs.
pub(crate) const MAX_XML_ENTRY_BYTES: u64 = 50 * 1024 * 1024;

/// Open a ZIP archive at `path`.
pub(crate) fn open_zip(path: &Path) -> Result<ZipArchive<File>, ReadError> {
    let file = File::open(path)?;
    ZipArchive::new(file).map_err(|e| ReadError::Malformed(format!("invalid zip archive: {e}")))
}

/// Inspect ZIP entry names (without decompressing) to classify an OOXML file.
pub(crate) fn sniff_ooxml_mime(path: &Path) -> Result<Option<&'static str>, ReadError> {
    let Ok(archive) = open_zip(path) else {
        return Ok(None);
    };
    for name in archive.file_names().flatten() {
        match name.as_ref() {
            "word/document.xml" => return Ok(Some(MIME_DOCX)),
            "ppt/presentation.xml" => return Ok(Some(MIME_PPTX)),
            "xl/workbook.xml" => return Ok(Some(MIME_XLSX)),
            _ => {}
        }
    }
    Ok(None)
}

/// Read an XML entry from `archive` as UTF-8, enforcing [`MAX_XML_ENTRY_BYTES`].
/// Returns `Ok(None)` if the entry does not exist.
pub(crate) fn read_entry_optional(
    archive: &mut ZipArchive<File>,
    name: &str,
) -> Result<Option<String>, ReadError> {
    let entry = match archive.by_name(name) {
        Ok(f) => f,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(e) => return Err(ReadError::Malformed(format!("zip entry `{name}`: {e}"))),
    };
    let mut limited = entry.take(MAX_XML_ENTRY_BYTES + 1);
    let mut buf = Vec::new();
    limited.read_to_end(&mut buf)?;
    if buf.len() as u64 > MAX_XML_ENTRY_BYTES {
        return Err(ReadError::Malformed(format!(
            "zip entry `{name}` exceeds uncompressed size limit of {MAX_XML_ENTRY_BYTES} bytes"
        )));
    }
    Ok(Some(String::from_utf8_lossy(&buf).into_owned()))
}

/// Read `<dc:title>` from `docProps/core.xml`, if present and non-empty.
pub(crate) fn read_core_title(archive: &mut ZipArchive<File>) -> Result<Option<String>, ReadError> {
    let Some(xml) = read_entry_optional(archive, "docProps/core.xml")? else {
        return Ok(None);
    };
    let mut reader = Reader::from_str(&xml);
    let mut in_title = false;
    let mut title = String::new();
    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) if e.local_name().as_ref() == "title" => {
                in_title = true;
            }
            Ok(Event::End(ref e)) if e.local_name().as_ref() == "title" => {
                break;
            }
            Ok(Event::Text(ref e)) if in_title => {
                title.push_str(e.as_ref());
            }
            Ok(Event::GeneralRef(ref e)) if in_title => {
                push_general_ref(e, &mut title);
            }
            Ok(Event::CData(ref e)) if in_title => {
                title.push_str(e.as_ref());
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                return Err(ReadError::Malformed(format!("docProps/core.xml: {e}")));
            }
            _ => {}
        }
    }
    let trimmed = title.trim();
    Ok((!trimmed.is_empty()).then(|| trimmed.to_string()))
}

/// Decode an XML general entity reference (e.g. `amp`, `lt`, `#x2014`) into `out`.
pub(crate) fn push_general_ref(e: &BytesRef<'_>, out: &mut String) {
    if let Ok(Some(ch)) = e.resolve_char_ref() {
        out.push(ch);
        return;
    }
    match e.as_ref() {
        "amp" => out.push('&'),
        "lt" => out.push('<'),
        "gt" => out.push('>'),
        "quot" => out.push('"'),
        "apos" => out.push('\''),
        other => {
            out.push('&');
            out.push_str(other);
            out.push(';');
        }
    }
}

/// Read an attribute value by local name (ignoring any XML namespace prefix).
pub(crate) fn attr_by_local(e: &BytesStart<'_>, target: &str) -> Option<String> {
    for attr in e.attributes().flatten() {
        if attr.key.local_name().as_ref() == target {
            if let Ok(v) = quick_xml::escape::unescape(attr.value.as_ref()) {
                return Some(v.into_owned());
            }
            return Some(attr.value.into_owned());
        }
    }
    None
}

/// Resolve an OOXML relationship `Target` relative to a base directory inside the
/// ZIP archive (e.g. `base_dir = "ppt/slides"`, `target = "../notesSlides/notesSlide1.xml"`
/// → `"ppt/notesSlides/notesSlide1.xml"`).
pub(crate) fn resolve_rel_target(base_dir: &str, target: &str) -> String {
    if let Some(abs) = target.strip_prefix('/') {
        return abs.to_string();
    }
    let mut parts: Vec<&str> = base_dir.split('/').filter(|s| !s.is_empty()).collect();
    for seg in target.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}
