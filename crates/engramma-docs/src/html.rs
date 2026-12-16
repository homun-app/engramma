// SPDX-License-Identifier: Apache-2.0

//! HTML reader backed by `dom_smoothie` (Mozilla Readability port, MIT, pure
//! Rust) and its re-exported `dom_query` Markdown serializer.
//!
//! Strips navigation chrome, headers, footers, scripts, and hidden text
//! (`strict_visibility: true`), then walks the cleaned article DOM to produce
//! typed Markdown [`Block`]s with CSS-id or character-offset locators.

use std::path::Path;

use dom_smoothie::dom_query::{Document, NodeRef};
use dom_smoothie::{Config, Readability, ReadabilityError};

use crate::{
    Anchor, Block, BlockKind, ReadDocument, ReadError, format_markdown_table, normalize_lang_tag,
};

const READER_ID: &str = "html-reader@2";
/// Upper bound on parsed DOM nodes to prevent hostile HTML bombs.
const MAX_DOM_ELEMENTS: usize = 50_000;

pub(crate) fn read(path: &Path) -> Result<ReadDocument, ReadError> {
    let raw_bytes = std::fs::read(path)?;
    let html = String::from_utf8_lossy(&raw_bytes);
    parse_html(html.as_ref(), MAX_DOM_ELEMENTS)
}

fn parse_html(html: &str, max_elements: usize) -> Result<ReadDocument, ReadError> {
    let cfg = Config {
        max_elements_to_parse: max_elements,
        strict_visibility: true,
        ..Default::default()
    };

    let mut title: Option<String> = None;
    let mut lang: Option<String> = None;
    let mut blocks = Vec::new();

    match Readability::new(html, None, Some(cfg)) {
        Ok(readability) => match readability.extract() {
            Ok(extracted) => {
                let meta_title = extracted.metadata.title.trim();
                if !meta_title.is_empty() {
                    title = Some(meta_title.to_string());
                }
                lang = extracted
                    .metadata
                    .lang
                    .as_deref()
                    .and_then(normalize_lang_tag);

                let mut collector = DomCollector::default();
                collector.walk_children(&extracted.root());
                blocks = collector.blocks;
            }
            Err(ReadabilityError::TooManyElements(found, limit)) => {
                return Err(ReadError::Malformed(format!(
                    "HTML document has {found} elements, exceeding limit of {limit}"
                )));
            }
            Err(ReadabilityError::GrabFailed) => {}
            Err(other) => {
                return Err(ReadError::Malformed(format!("HTML readability: {other}")));
            }
        },
        Err(other) => {
            return Err(ReadError::Malformed(format!("HTML readability: {other}")));
        }
    }

    // Fallback for minimal HTML fragments that Readability considers too short:
    // strip boilerplate chrome and walk `<article>`, `<main>`, or `<body>`.
    if blocks.is_empty() {
        let doc = Document::from(html);
        if title.is_none() {
            let t = doc.select("title").text();
            let t = t.trim();
            if !t.is_empty() {
                title = Some(t.to_string());
            }
        }
        if lang.is_none() {
            lang = doc
                .select("html")
                .attr("lang")
                .as_deref()
                .and_then(normalize_lang_tag);
        }
        doc.select("script, style, noscript, template, nav, header, footer, aside")
            .remove();
        let target = if doc.select("article").exists() {
            doc.select("article")
        } else if doc.select("main").exists() {
            doc.select("main")
        } else {
            doc.select("body")
        };
        let mut collector = DomCollector::default();
        for node in target.nodes() {
            collector.walk_children(node);
        }
        blocks = collector.blocks;
    }

    Ok(ReadDocument {
        title,
        lang,
        pages: None,
        blocks,
        pages_without_text: Vec::new(),
        page_kinds: Vec::new(),
        reader: READER_ID.to_string(),
    })
}

#[derive(Default)]
struct DomCollector {
    blocks: Vec<Block>,
    current_section: Option<String>,
    order: u32,
    char_offset: usize,
}

impl DomCollector {
    fn walk_children(&mut self, parent: &NodeRef<'_>) {
        let mut inline_buf = String::new();
        for child in parent.children() {
            if child.is_text() {
                let text = child.text();
                push_collapsed_inline(&mut inline_buf, text.as_ref());
                continue;
            }
            if !child.is_element() {
                continue;
            }
            let Some(name_tendril) = child.node_name() else {
                continue;
            };
            let tag = name_tendril.to_ascii_lowercase();
            if is_skipped_tag(&tag) {
                continue;
            }
            if is_inline_tag(&tag) {
                let md = inline_markdown(&child);
                push_collapsed_inline(&mut inline_buf, &md);
                continue;
            }

            // Reaching a block-level element flushes any accumulated loose inline text.
            self.flush_inline(&mut inline_buf, None);
            self.visit_block_element(&child, &tag);
        }
        self.flush_inline(&mut inline_buf, None);
    }

    fn visit_block_element(&mut self, node: &NodeRef<'_>, tag: &str) {
        // Preserve word boundaries when the serializer flattens adjacent
        // visual labels or a line break inside a heading.
        if matches!(
            tag,
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "p" | "figcaption" | "caption"
        ) {
            for part in node.descendants() {
                if part.has_name("span")
                    && part.prev_sibling().is_some_and(|s| {
                        s.is_text() && s.text().ends_with(['.', '!', '?', '。', '！', '？'])
                    })
                {
                    part.before_html(" ");
                }
                if part.has_name("br")
                    || (part.has_name("span")
                        && part.next_sibling().is_some_and(|s| s.has_name("span")))
                {
                    part.after_html(" ");
                }
            }
        }
        match tag {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                let level = tag.as_bytes()[1].saturating_sub(b'0').clamp(1, 6);
                let plain = collapse_ws(node.text().as_ref());
                if !plain.is_empty() {
                    self.current_section = Some(plain.clone());
                    let hashes = "#".repeat(level as usize);
                    self.push_block(
                        BlockKind::Heading(level),
                        format!("{hashes} {plain}"),
                        node_id_locator(node),
                    );
                }
            }
            "p" => {
                let md = node.md(None);
                let trimmed = md.trim();
                if !trimmed.is_empty() {
                    self.push_block(
                        BlockKind::Paragraph,
                        trimmed.to_string(),
                        node_id_locator(node),
                    );
                }
            }
            "blockquote" => {
                let md = node.md(None);
                let trimmed = md.trim();
                if !trimmed.is_empty() {
                    let quoted: String = trimmed
                        .lines()
                        .map(|l| format!("> {l}"))
                        .collect::<Vec<_>>()
                        .join("\n");
                    self.push_block(BlockKind::Paragraph, quoted, node_id_locator(node));
                }
            }
            "pre" => {
                let raw = node.text();
                let trimmed = raw.trim_matches(['\r', '\n']);
                if !trimmed.trim().is_empty() {
                    self.push_block(
                        BlockKind::Paragraph,
                        format!("```\n{trimmed}\n```"),
                        node_id_locator(node),
                    );
                }
            }
            "figcaption" | "caption" => {
                let text = collapse_ws(node.text().as_ref());
                if !text.is_empty() {
                    self.push_block(BlockKind::Caption, text, node_id_locator(node));
                }
            }
            "table" => {
                let md = extract_html_table(node);
                if !md.is_empty() {
                    self.push_block(BlockKind::Table, md, node_id_locator(node));
                }
            }
            "li" => {
                self.visit_list_item(node);
            }
            _ => {
                self.walk_children(node);
            }
        }
    }

    fn visit_list_item(&mut self, li: &NodeRef<'_>) {
        let mut item_text = String::new();
        let mut nested_lists = Vec::new();
        for child in li.children() {
            if child.is_text() {
                push_collapsed_inline(&mut item_text, child.text().as_ref());
            } else if child.is_element() {
                let tag = child
                    .node_name()
                    .map(|s| s.to_ascii_lowercase())
                    .unwrap_or_default();
                if is_skipped_tag(&tag) {
                    continue;
                }
                if tag == "ul" || tag == "ol" {
                    nested_lists.push(child);
                } else {
                    let md = inline_markdown(&child);
                    push_collapsed_inline(&mut item_text, &md);
                }
            }
        }
        let cleaned = item_text.trim();
        if !cleaned.is_empty() {
            self.push_block(
                BlockKind::ListItem,
                format!("- {cleaned}"),
                node_id_locator(li),
            );
        }
        for nested in nested_lists {
            self.walk_children(&nested);
        }
    }

    fn flush_inline(&mut self, buf: &mut String, explicit_locator: Option<String>) {
        let trimmed = buf.trim();
        if !trimmed.is_empty() {
            self.push_block(BlockKind::Paragraph, trimmed.to_string(), explicit_locator);
        }
        buf.clear();
    }

    fn push_block(&mut self, kind: BlockKind, text: String, explicit_locator: Option<String>) {
        let locator = explicit_locator.unwrap_or_else(|| format!("offset:{}", self.char_offset));
        self.char_offset = self.char_offset.saturating_add(text.chars().count() + 1);
        self.blocks.push(Block {
            kind,
            text,
            anchor: Anchor {
                page: None,
                bbox: None,
                locator: Some(locator),
                order: self.order,
            },
            section: self.current_section.clone(),
        });
        self.order = self.order.saturating_add(1);
    }
}

fn node_id_locator(node: &NodeRef<'_>) -> Option<String> {
    let id = node.attr("id")?;
    let trimmed = id.trim();
    if !trimmed.is_empty()
        && trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        Some(format!("#{trimmed}"))
    } else {
        None
    }
}

fn inline_markdown(node: &NodeRef<'_>) -> String {
    // Wrap single element via its outer HTML so `dom_query::Document::md`
    // formats inline tags (`<strong>`, `<em>`, `<a>`, `<code>`) faithfully.
    let outer = node.html();
    let doc = Document::from(outer.as_ref());
    doc.md(None).trim().to_string()
}

fn extract_html_table(table: &NodeRef<'_>) -> String {
    let mut rows: Vec<Vec<String>> = Vec::new();
    collect_table_rows(table, &mut rows);
    format_markdown_table(&rows)
}

fn collect_table_rows(node: &NodeRef<'_>, rows: &mut Vec<Vec<String>>) {
    for child in node.children() {
        if !child.is_element() {
            continue;
        }
        let tag = child
            .node_name()
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        match tag.as_str() {
            "tr" => {
                let mut row = Vec::new();
                for cell in child.children() {
                    if !cell.is_element() {
                        continue;
                    }
                    let ctag = cell
                        .node_name()
                        .map(|s| s.to_ascii_lowercase())
                        .unwrap_or_default();
                    if ctag == "th" || ctag == "td" {
                        let md = cell.md(None);
                        row.push(collapse_ws(md.as_ref()));
                    }
                }
                if !row.is_empty() {
                    rows.push(row);
                }
            }
            "thead" | "tbody" | "tfoot" => collect_table_rows(&child, rows),
            _ => {}
        }
    }
}

fn is_skipped_tag(tag: &str) -> bool {
    matches!(
        tag,
        "script" | "style" | "noscript" | "template" | "svg" | "iframe" | "nav" | "footer"
    )
}

fn is_inline_tag(tag: &str) -> bool {
    matches!(
        tag,
        "a" | "abbr"
            | "b"
            | "bdi"
            | "bdo"
            | "br"
            | "cite"
            | "code"
            | "data"
            | "del"
            | "dfn"
            | "em"
            | "i"
            | "ins"
            | "kbd"
            | "mark"
            | "q"
            | "s"
            | "samp"
            | "small"
            | "span"
            | "strong"
            | "sub"
            | "sup"
            | "time"
            | "u"
            | "var"
            | "wbr"
    )
}

fn collapse_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn push_collapsed_inline(buf: &mut String, part: &str) {
    let collapsed = collapse_ws(part);
    if collapsed.is_empty() {
        return;
    }
    if !buf.is_empty() && !collapsed.starts_with(['.', ',', ';', ':', '!', '?', ')']) {
        buf.push(' ');
    }
    buf.push_str(&collapsed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excessive_dom_elements_are_rejected_without_fallback() {
        let html = "<html><body><div><p>a</p><p>b</p><p>c</p><p>d</p><p>e</p></div></body></html>";
        let err = parse_html(html, 3).unwrap_err();
        assert!(
            matches!(err, ReadError::Malformed(ref m) if m.contains("exceeding limit of 3")),
            "expected Malformed DOM limit error, got {err:?}"
        );
    }
}
