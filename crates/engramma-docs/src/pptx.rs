// SPDX-License-Identifier: Apache-2.0

//! PowerPoint (`.pptx`) reader using `zip` and `quick-xml`.
//!
//! Each slide becomes one [`BlockKind::Slide`] block containing its text
//! (headings, body paragraphs, tables) plus its speaker notes, anchored by
//! `locator: Some("slide N")`.

use std::collections::HashMap;
use std::fs::File;
use std::path::Path;

use quick_xml::Reader;
use quick_xml::events::Event;
use zip::ZipArchive;

use crate::ooxml::{
    attr_by_local, open_zip, push_general_ref, read_core_title, read_entry_optional,
    resolve_rel_target,
};
use crate::{Anchor, Block, BlockKind, ReadDocument, ReadError, format_markdown_table};

const READER_ID: &str = "pptx@1";

pub(crate) fn read(path: &Path, max_pages: u32) -> Result<ReadDocument, ReadError> {
    let mut archive = open_zip(path)?;
    let mut title = read_core_title(&mut archive)?;

    let slide_paths = collect_slide_paths(&mut archive)?;
    let total_slides = u32::try_from(slide_paths.len()).unwrap_or(u32::MAX);
    if total_slides > max_pages {
        return Err(ReadError::TooManyPages {
            pages: total_slides,
            max: max_pages,
        });
    }

    let mut blocks = Vec::new();
    let mut order: u32 = 0;

    for (idx, slide_path) in slide_paths.iter().enumerate() {
        let slide_num = idx as u32 + 1;
        let Some(slide_xml) = read_entry_optional(&mut archive, slide_path)? else {
            continue;
        };
        let (slide_title, body) = parse_slide_xml(&slide_xml)?;
        let notes = read_speaker_notes(&mut archive, slide_path, slide_num)?;

        let mut text = String::new();
        if let Some(ref st) = slide_title {
            if title.is_none() && slide_num == 1 {
                title = Some(st.clone());
            }
            text.push_str("# ");
            text.push_str(st);
        }
        if !body.is_empty() {
            if !text.is_empty() {
                text.push_str("\n\n");
            }
            text.push_str(&body);
        }
        if let Some(ref notes_text) = notes {
            if !text.is_empty() {
                text.push_str("\n\n");
            }
            text.push_str("Notes:\n");
            text.push_str(notes_text);
        }

        let trimmed = text.trim();
        if !trimmed.is_empty() {
            blocks.push(Block {
                kind: BlockKind::Slide,
                text: trimmed.to_string(),
                anchor: Anchor {
                    page: None,
                    bbox: None,
                    locator: Some(format!("slide {slide_num}")),
                    order,
                },
                section: slide_title,
            });
            order = order.saturating_add(1);
        }
    }

    Ok(ReadDocument {
        title,
        lang: None,
        pages: Some(total_slides),
        blocks,
        pages_without_text: Vec::new(),
        page_kinds: Vec::new(),
        reader: READER_ID.to_string(),
    })
}

/// Determine slide entry paths in presentation order via `ppt/presentation.xml`
/// and `ppt/_rels/presentation.xml.rels`, falling back to numerically sorted
/// `ppt/slides/slideN.xml` entries.
fn collect_slide_paths(archive: &mut ZipArchive<File>) -> Result<Vec<String>, ReadError> {
    let pres_xml = read_entry_optional(archive, "ppt/presentation.xml")?;
    let rels_xml = read_entry_optional(archive, "ppt/_rels/presentation.xml.rels")?;

    if let (Some(pres), Some(rels)) = (pres_xml, rels_xml) {
        let rel_map = parse_rels(&rels, "ppt")?;
        let slide_ids = parse_slide_id_list(&pres)?;
        let mut paths = Vec::new();
        for rid in slide_ids {
            if let Some((target, _)) = rel_map.get(&rid) {
                paths.push(target.clone());
            }
        }
        if !paths.is_empty() {
            return Ok(paths);
        }
    }

    // Fallback: enumerate `ppt/slides/slide<N>.xml` sorted by numeric index.
    let mut numbered: Vec<(u32, String)> = archive
        .file_names()
        .flatten()
        .filter_map(|name| {
            let stem = name
                .strip_prefix("ppt/slides/slide")?
                .strip_suffix(".xml")?;
            let n = stem.parse::<u32>().ok()?;
            Some((n, name.into_owned()))
        })
        .collect();
    numbered.sort_by_key(|(n, _)| *n);
    Ok(numbered.into_iter().map(|(_, p)| p).collect())
}

/// Parse `<Relationship Id="..." Target="..." Type="..."/>` into `Id -> (resolved_path, type)`.
fn parse_rels(xml: &str, base_dir: &str) -> Result<HashMap<String, (String, String)>, ReadError> {
    let mut reader = Reader::from_str(xml);
    let mut map = HashMap::new();
    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e) | Event::Empty(ref e))
                if e.local_name().as_ref() == "Relationship" =>
            {
                if let (Some(id), Some(target)) =
                    (attr_by_local(e, "Id"), attr_by_local(e, "Target"))
                {
                    let rel_type = attr_by_local(e, "Type").unwrap_or_default();
                    let resolved = resolve_rel_target(base_dir, &target);
                    map.insert(id, (resolved, rel_type));
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(ReadError::Malformed(format!("pptx rels: {e}"))),
            _ => {}
        }
    }
    Ok(map)
}

/// Read the ordered `r:id` attributes from `<p:sldIdLst>/<p:sldId>`.
fn parse_slide_id_list(xml: &str) -> Result<Vec<String>, ReadError> {
    let mut reader = Reader::from_str(xml);
    let mut ids = Vec::new();
    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e) | Event::Empty(ref e)) if e.local_name().as_ref() == "sldId" => {
                // Prefer the namespaced `r:id` attribute over the numeric `id` attribute.
                let rid = e
                    .attributes()
                    .flatten()
                    .find_map(|a| {
                        let key: &str = a.key.as_ref();
                        if key.ends_with(":id") {
                            Some(
                                quick_xml::escape::unescape(a.value.as_ref())
                                    .map(|v| v.into_owned())
                                    .unwrap_or_else(|_| a.value.into_owned()),
                            )
                        } else {
                            None
                        }
                    })
                    .or_else(|| attr_by_local(e, "id").filter(|v| v.starts_with("rId")));
                if let Some(rid) = rid {
                    ids.push(rid);
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(ReadError::Malformed(format!("ppt/presentation.xml: {e}"))),
            _ => {}
        }
    }
    Ok(ids)
}

/// Extract `(slide_title, body_markdown)` from one `ppt/slides/slideN.xml`.
fn parse_slide_xml(xml: &str) -> Result<(Option<String>, String), ReadError> {
    let mut reader = Reader::from_str(xml);

    let mut slide_title: Option<String> = None;
    let mut parts: Vec<String> = Vec::new();

    let mut in_shape = false;
    let mut is_title_shape = false;
    let mut is_sld_num_shape = false;
    let mut shape_paras: Vec<String> = Vec::new();

    let mut in_table = false;
    let mut table_rows: Vec<Vec<String>> = Vec::new();
    let mut cur_row: Vec<String> = Vec::new();
    let mut cur_cell = String::new();
    let mut in_cell = false;

    let mut in_para = false;
    let mut cur_para = String::new();
    let mut in_text = false;

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => match e.local_name().as_ref() {
                "sp" => {
                    in_shape = true;
                    is_title_shape = false;
                    is_sld_num_shape = false;
                    shape_paras.clear();
                }
                "ph" if in_shape => {
                    if let Some(ph_type) = attr_by_local(e, "type") {
                        match ph_type.as_str() {
                            "title" | "ctrTitle" => is_title_shape = true,
                            "sldNum" => is_sld_num_shape = true,
                            _ => {}
                        }
                    }
                }
                "tbl" => {
                    in_table = true;
                    table_rows.clear();
                }
                "tr" if in_table => cur_row.clear(),
                "tc" if in_table => {
                    in_cell = true;
                    cur_cell.clear();
                }
                "p" if in_shape || in_cell => {
                    in_para = true;
                    cur_para.clear();
                }
                "t" if in_para => in_text = true,
                "br" if in_para => cur_para.push('\n'),
                _ => {}
            },
            Ok(Event::Empty(ref e)) => match e.local_name().as_ref() {
                "ph" if in_shape => {
                    if let Some(ph_type) = attr_by_local(e, "type") {
                        match ph_type.as_str() {
                            "title" | "ctrTitle" => is_title_shape = true,
                            "sldNum" => is_sld_num_shape = true,
                            _ => {}
                        }
                    }
                }
                "br" if in_para => cur_para.push('\n'),
                _ => {}
            },
            Ok(Event::Text(ref e)) if in_text => {
                cur_para.push_str(e.as_ref());
            }
            Ok(Event::GeneralRef(ref e)) if in_text => {
                push_general_ref(e, &mut cur_para);
            }
            Ok(Event::CData(ref e)) if in_text => {
                cur_para.push_str(e.as_ref());
            }
            Ok(Event::End(ref e)) => match e.local_name().as_ref() {
                "t" => in_text = false,
                "p" if in_para => {
                    in_para = false;
                    in_text = false;
                    let cleaned = cur_para.trim();
                    if !cleaned.is_empty() {
                        if in_cell {
                            if !cur_cell.is_empty() {
                                cur_cell.push(' ');
                            }
                            cur_cell.push_str(cleaned);
                        } else if in_shape && !is_sld_num_shape {
                            shape_paras.push(cleaned.to_string());
                        }
                    }
                }
                "sp" if in_shape => {
                    in_shape = false;
                    if !is_sld_num_shape && !shape_paras.is_empty() {
                        if is_title_shape && slide_title.is_none() {
                            slide_title = Some(shape_paras.join(" "));
                        } else {
                            parts.push(shape_paras.join("\n"));
                        }
                    }
                    shape_paras.clear();
                }
                "tc" if in_table => {
                    in_cell = false;
                    cur_row.push(cur_cell.trim().to_string());
                    cur_cell.clear();
                }
                "tr" if in_table && !cur_row.is_empty() => {
                    table_rows.push(std::mem::take(&mut cur_row));
                }
                "tbl" if in_table => {
                    in_table = false;
                    let md = format_markdown_table(&table_rows);
                    if !md.is_empty() {
                        parts.push(md);
                    }
                    table_rows.clear();
                }
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(e) => return Err(ReadError::Malformed(format!("pptx slide: {e}"))),
            _ => {}
        }
    }

    Ok((slide_title, parts.join("\n\n")))
}

/// Find and parse the speaker notes for `slide_path` (via slide `_rels` first,
/// falling back to `ppt/notesSlides/notesSlide<N>.xml`).
fn read_speaker_notes(
    archive: &mut ZipArchive<File>,
    slide_path: &str,
    slide_num: u32,
) -> Result<Option<String>, ReadError> {
    let mut notes_path: Option<String> = None;

    if let Some((dir, file)) = slide_path.rsplit_once('/') {
        let rels_path = format!("{dir}/_rels/{file}.rels");
        if let Some(rels_xml) = read_entry_optional(archive, &rels_path)? {
            let rels = parse_rels(&rels_xml, dir)?;
            notes_path = rels
                .into_values()
                .find(|(_, rel_type)| rel_type.ends_with("/notesSlide"))
                .map(|(target, _)| target);
        }
    }

    let candidate =
        notes_path.unwrap_or_else(|| format!("ppt/notesSlides/notesSlide{slide_num}.xml"));
    let Some(notes_xml) = read_entry_optional(archive, &candidate)? else {
        return Ok(None);
    };
    let (_, body) = parse_slide_xml(&notes_xml)?;
    let trimmed = body.trim();
    Ok((!trimmed.is_empty()).then(|| trimmed.to_string()))
}
