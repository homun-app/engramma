// SPDX-License-Identifier: Apache-2.0

//! Word (`.docx`) reader using `zip` and `quick-xml`.
//!
//! Extracts headings, paragraphs, list items, Markdown tables, and footnotes
//! from the OOXML package in reading order.

use std::collections::HashMap;
use std::path::Path;

use quick_xml::Reader;
use quick_xml::events::Event;

use crate::ooxml::{
    attr_by_local, open_zip, push_general_ref, read_core_title, read_entry_optional,
};
use crate::{Anchor, Block, BlockKind, ReadDocument, ReadError, format_markdown_table};

const READER_ID: &str = "docx@1";

pub(crate) fn read(path: &Path) -> Result<ReadDocument, ReadError> {
    let mut archive = open_zip(path)?;
    let title = read_core_title(&mut archive)?;

    let style_headings = match read_entry_optional(&mut archive, "word/styles.xml")? {
        Some(xml) => parse_heading_styles(&xml)?,
        None => HashMap::new(),
    };

    let doc_xml = read_entry_optional(&mut archive, "word/document.xml")?.ok_or_else(|| {
        ReadError::Malformed("missing `word/document.xml` in docx package".to_string())
    })?;

    let mut blocks = Vec::new();
    let mut current_section: Option<String> = None;
    let mut order: u32 = 0;

    parse_document_xml(
        &doc_xml,
        &style_headings,
        &mut blocks,
        &mut current_section,
        &mut order,
    )?;

    // Optional footnotes and endnotes (DESIGN § 4: "titoli, paragrafi, tabelle, note").
    if let Some(fn_xml) = read_entry_optional(&mut archive, "word/footnotes.xml")? {
        parse_notes_xml(
            &fn_xml,
            "footnote",
            &mut blocks,
            &current_section,
            &mut order,
        )?;
    }
    if let Some(en_xml) = read_entry_optional(&mut archive, "word/endnotes.xml")? {
        parse_notes_xml(
            &en_xml,
            "endnote",
            &mut blocks,
            &current_section,
            &mut order,
        )?;
    }

    Ok(ReadDocument {
        title,
        lang: None,
        pages: None,
        blocks,
        pages_without_text: Vec::new(),
        page_kinds: Vec::new(),
        reader: READER_ID.to_string(),
    })
}

/// Map `styleId` → heading level (1..=6) from `word/styles.xml` using
/// `<w:outlineLvl>` or standard heading style names.
fn parse_heading_styles(xml: &str) -> Result<HashMap<String, u8>, ReadError> {
    let mut reader = Reader::from_str(xml);
    let mut map = HashMap::new();

    let mut cur_id: Option<String> = None;
    let mut cur_name: Option<String> = None;
    let mut cur_level: Option<u8> = None;

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => match e.local_name().as_ref() {
                "style" => {
                    cur_id = attr_by_local(e, "styleId");
                    cur_name = None;
                    cur_level = None;
                }
                "name" if cur_id.is_some() => {
                    cur_name = attr_by_local(e, "val");
                }
                "outlineLvl" if cur_id.is_some() => {
                    if let Some(lvl) = attr_by_local(e, "val").and_then(|v| v.parse::<u8>().ok()) {
                        cur_level = Some(lvl.saturating_add(1).clamp(1, 6));
                    }
                }
                _ => {}
            },
            Ok(Event::Empty(ref e)) => match e.local_name().as_ref() {
                "name" if cur_id.is_some() => {
                    cur_name = attr_by_local(e, "val");
                }
                "outlineLvl" if cur_id.is_some() => {
                    if let Some(lvl) = attr_by_local(e, "val").and_then(|v| v.parse::<u8>().ok()) {
                        cur_level = Some(lvl.saturating_add(1).clamp(1, 6));
                    }
                }
                _ => {}
            },
            Ok(Event::End(ref e)) if e.local_name().as_ref() == "style" => {
                if let Some(id) = cur_id.take() {
                    let level = cur_level
                        .or_else(|| cur_name.as_deref().and_then(heading_level_from_name))
                        .or_else(|| heading_level_from_name(&id));
                    if let Some(lvl) = level {
                        map.insert(id, lvl);
                    }
                }
                cur_name = None;
                cur_level = None;
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(ReadError::Malformed(format!("word/styles.xml: {e}"))),
            _ => {}
        }
    }
    Ok(map)
}

fn heading_level_from_name(raw: &str) -> Option<u8> {
    let lower = raw.trim().to_ascii_lowercase();
    if lower == "title" {
        return Some(1);
    }
    if lower == "subtitle" {
        return Some(2);
    }
    for prefix in [
        "heading ",
        "heading",
        "titolo ",
        "titolo",
        "titre ",
        "titre",
        "überschrift ",
    ] {
        if let Some(rest) = lower.strip_prefix(prefix)
            && let Ok(n) = rest.trim().parse::<u8>()
            && (1..=6).contains(&n)
        {
            return Some(n);
        }
    }
    None
}

#[derive(Default)]
struct ParaState {
    text: String,
    style_id: Option<String>,
    outline_lvl: Option<u8>,
    is_list: bool,
}

fn parse_document_xml(
    xml: &str,
    style_headings: &HashMap<String, u8>,
    blocks: &mut Vec<Block>,
    current_section: &mut Option<String>,
    order: &mut u32,
) -> Result<(), ReadError> {
    let mut reader = Reader::from_str(xml);

    let mut in_body = false;
    let mut table_depth: usize = 0;
    let mut table_rows: Vec<Vec<String>> = Vec::new();
    let mut cur_row: Vec<String> = Vec::new();
    let mut cur_cell = String::new();
    let mut in_cell = false;

    let mut in_para = false;
    let mut para = ParaState::default();
    let mut in_text = false;

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => match e.local_name().as_ref() {
                "body" => in_body = true,
                "tbl" if in_body => {
                    table_depth += 1;
                    if table_depth == 1 {
                        table_rows.clear();
                    }
                }
                "tr" if table_depth == 1 => {
                    cur_row.clear();
                }
                "tc" if table_depth == 1 => {
                    in_cell = true;
                    cur_cell.clear();
                }
                "p" if in_body => {
                    in_para = true;
                    para = ParaState::default();
                }
                "pStyle" if in_para && table_depth == 0 => {
                    para.style_id = attr_by_local(e, "val");
                }
                "outlineLvl" if in_para && table_depth == 0 => {
                    if let Some(lvl) = attr_by_local(e, "val").and_then(|v| v.parse::<u8>().ok()) {
                        para.outline_lvl = Some(lvl.saturating_add(1).clamp(1, 6));
                    }
                }
                "numPr" if in_para && table_depth == 0 => {
                    para.is_list = true;
                }
                "t" if in_para => {
                    in_text = true;
                }
                "tab" if in_para => para.text.push(' '),
                "br" | "cr" if in_para => para.text.push('\n'),
                _ => {}
            },
            Ok(Event::Empty(ref e)) => match e.local_name().as_ref() {
                "pStyle" if in_para && table_depth == 0 => {
                    para.style_id = attr_by_local(e, "val");
                }
                "outlineLvl" if in_para && table_depth == 0 => {
                    if let Some(lvl) = attr_by_local(e, "val").and_then(|v| v.parse::<u8>().ok()) {
                        para.outline_lvl = Some(lvl.saturating_add(1).clamp(1, 6));
                    }
                }
                "numPr" if in_para && table_depth == 0 => {
                    para.is_list = true;
                }
                "tab" if in_para => para.text.push(' '),
                "br" | "cr" if in_para => para.text.push('\n'),
                _ => {}
            },
            Ok(Event::Text(ref e)) if in_text => {
                para.text.push_str(e.as_ref());
            }
            Ok(Event::GeneralRef(ref e)) if in_text => {
                push_general_ref(e, &mut para.text);
            }
            Ok(Event::CData(ref e)) if in_text => {
                para.text.push_str(e.as_ref());
            }
            Ok(Event::End(ref e)) => match e.local_name().as_ref() {
                "body" => in_body = false,
                "t" => in_text = false,
                "p" if in_para => {
                    in_para = false;
                    in_text = false;
                    let cleaned = para.text.trim();
                    if table_depth > 0 {
                        if in_cell && !cleaned.is_empty() {
                            if !cur_cell.is_empty() {
                                cur_cell.push(' ');
                            }
                            cur_cell.push_str(cleaned);
                        }
                    } else if !cleaned.is_empty() {
                        let heading = para.outline_lvl.or_else(|| {
                            para.style_id.as_deref().and_then(|sid| {
                                style_headings
                                    .get(sid)
                                    .copied()
                                    .or_else(|| heading_level_from_name(sid))
                            })
                        });
                        let is_list_style = para
                            .style_id
                            .as_deref()
                            .is_some_and(|s| s.to_ascii_lowercase().contains("list"));
                        let (kind, text) = if let Some(level) = heading {
                            *current_section = Some(cleaned.to_string());
                            let hashes = "#".repeat(level as usize);
                            (BlockKind::Heading(level), format!("{hashes} {cleaned}"))
                        } else if para.is_list || is_list_style {
                            (BlockKind::ListItem, format!("- {cleaned}"))
                        } else {
                            (BlockKind::Paragraph, cleaned.to_string())
                        };
                        blocks.push(Block {
                            kind,
                            text,
                            anchor: Anchor {
                                page: None,
                                bbox: None,
                                locator: None,
                                order: *order,
                            },
                            section: current_section.clone(),
                        });
                        *order = order.saturating_add(1);
                    }
                }
                "tc" if table_depth == 1 => {
                    in_cell = false;
                    cur_row.push(cur_cell.trim().to_string());
                    cur_cell.clear();
                }
                "tr" if table_depth == 1 && !cur_row.is_empty() => {
                    table_rows.push(std::mem::take(&mut cur_row));
                }
                "tbl" if table_depth > 0 => {
                    table_depth -= 1;
                    if table_depth == 0 {
                        let md = format_markdown_table(&table_rows);
                        if !md.is_empty() {
                            blocks.push(Block {
                                kind: BlockKind::Table,
                                text: md,
                                anchor: Anchor {
                                    page: None,
                                    bbox: None,
                                    locator: None,
                                    order: *order,
                                },
                                section: current_section.clone(),
                            });
                            *order = order.saturating_add(1);
                        }
                        table_rows.clear();
                    }
                }
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(e) => return Err(ReadError::Malformed(format!("word/document.xml: {e}"))),
            _ => {}
        }
    }
    Ok(())
}

/// Extract non-separator entries from `word/footnotes.xml` or `word/endnotes.xml`.
fn parse_notes_xml(
    xml: &str,
    kind_name: &str,
    blocks: &mut Vec<Block>,
    current_section: &Option<String>,
    order: &mut u32,
) -> Result<(), ReadError> {
    let mut reader = Reader::from_str(xml);

    let mut cur_id: Option<String> = None;
    let mut cur_text = String::new();
    let mut in_text = false;

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => match e.local_name().as_ref() {
                "footnote" | "endnote" => {
                    let note_type = attr_by_local(e, "type");
                    let is_special = note_type.as_deref().is_some_and(|t| t != "normal");
                    let note_id = attr_by_local(e, "id");
                    let is_reserved_id = matches!(note_id.as_deref(), Some("-1" | "0"));
                    if !is_special && !is_reserved_id {
                        cur_id = note_id;
                        cur_text.clear();
                    }
                }
                "t" if cur_id.is_some() => in_text = true,
                "br" | "cr" if cur_id.is_some() => cur_text.push(' '),
                _ => {}
            },
            Ok(Event::Text(ref e)) if in_text => {
                cur_text.push_str(e.as_ref());
            }
            Ok(Event::GeneralRef(ref e)) if in_text => {
                push_general_ref(e, &mut cur_text);
            }
            Ok(Event::End(ref e)) => match e.local_name().as_ref() {
                "t" => in_text = false,
                "p" if cur_id.is_some() && !cur_text.is_empty() && !cur_text.ends_with('\n') => {
                    cur_text.push('\n');
                }
                "footnote" | "endnote" => {
                    if let Some(id) = cur_id.take() {
                        let cleaned = cur_text.trim();
                        if !cleaned.is_empty() {
                            blocks.push(Block {
                                kind: BlockKind::Paragraph,
                                text: cleaned.to_string(),
                                anchor: Anchor {
                                    page: None,
                                    bbox: None,
                                    locator: Some(format!("{kind_name}:{id}")),
                                    order: *order,
                                },
                                section: current_section.clone(),
                            });
                            *order = order.saturating_add(1);
                        }
                    }
                    cur_text.clear();
                    in_text = false;
                }
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(e) => return Err(ReadError::Malformed(format!("word/{kind_name}s.xml: {e}"))),
            _ => {}
        }
    }
    Ok(())
}
