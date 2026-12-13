// SPDX-License-Identifier: Apache-2.0

//! CLI handlers for `engramma docs add|list|show|forget` (stage 3.2).

use std::io::{self, Write};
use std::path::Path;

use engramma_core::docs::AnchorMeta;
use engramma_core::id::id8;
use ulid::Ulid;

use crate::connect::stdin_is_a_terminal;
use crate::docs::ReadLimits;
use crate::docs::ingest::{
    self, AddOutcome, DEFAULT_DOCS_CELL, add_local_file, add_url, embed_docs_cell, forget_document,
    forget_preview, format_bytes, is_url, list_documents, open_existing_docs_cell,
    open_or_create_docs_cell, show_document,
};
use crate::output::{CliError, said_yes};
use crate::{Cli, USER_AT_CLI, load_embedder_or_warn, print_json};

/// `engramma docs add <file|url>... [--cell <name>] [--no-embed]`
pub(crate) fn run_add(cli: &Cli, inputs: &[String], no_embed: bool) -> Result<(), CliError> {
    if inputs.is_empty() {
        return Err(CliError::usage(
            "`engramma docs add` requires at least one file path or URL",
        ));
    }
    let root = crate::root(cli);
    let cell_name = cli.docs_cell_name();
    let (cell, created_cell) = open_or_create_docs_cell(&root, cell_name, USER_AT_CLI)?;

    if created_cell && !cli.json {
        println!("created documents cell: {cell_name}");
    }

    // Load configured embedder once (used both for exact token counting and
    // post-write embedding). If no embedder is loaded, check for a downloaded
    // builtin tokenizer without loading ONNX; otherwise estimate as chars / 4.
    let embedder = if no_embed {
        None
    } else {
        load_embedder_or_warn(cli)?
    };
    let configured_model = engramma_embed::config::load_config(&root)
        .ok()
        .flatten()
        .filter(|c| c.kind == "builtin")
        .map(|c| c.model);
    let standalone_tok = if embedder.is_none() {
        engramma_embed::TokenizerCounter::load_downloaded(
            &engramma_embed::spec::model_root(),
            configured_model.as_deref(),
        )
    } else {
        None
    };

    let count_tokens = |text: &str| -> usize {
        if let Some(ref emb) = embedder {
            emb.approx_tokens(text)
        } else if let Some(ref tok) = standalone_tok {
            tok.count(text)
        } else {
            engramma_docs::estimate_tokens(text)
        }
    };

    let limits = ReadLimits::default();
    let mut outcomes: Vec<AddOutcome> = Vec::with_capacity(inputs.len());
    let mut added_any = false;

    for input in inputs {
        let outcome = if is_url(input) {
            add_url(&root, &cell, input, limits, &count_tokens, USER_AT_CLI)?
        } else {
            add_local_file(
                &root,
                &cell,
                Path::new(input),
                None,
                limits,
                &count_tokens,
                USER_AT_CLI,
            )?
        };
        if !outcome.duplicate {
            added_any = true;
        }
        if !cli.json {
            print_add_outcome(&outcome, cell_name);
        }
        outcomes.push(outcome);
    }

    let embedded = if !no_embed && added_any {
        embed_docs_cell(&cell, embedder.as_deref())?
    } else {
        None
    };

    if cli.json {
        let mut v = serde_json::json!({
            "cell": cell_name,
            "created_cell": created_cell,
            "documents": outcomes,
        });
        if let Some((done, remaining)) = embedded {
            v["embedded"] = done.into();
            v["pending"] = remaining.into();
        }
        print_json(&v);
    } else if let Some((done, remaining)) = embedded {
        println!("embedded: {done} (pending: {remaining})");
    }

    Ok(())
}

fn print_add_outcome(o: &AddOutcome, cell_name: &str) {
    let short = Ulid::from_string(&o.id)
        .map(|u| id8(&u))
        .unwrap_or_else(|_| o.id.clone());
    if o.duplicate {
        println!(
            "already in cell `{cell_name}`: {} ({short}) — skipped duplicate",
            o.title
        );
        return;
    }
    let pages_part = match o.pages {
        Some(1) => "1 page, ".to_string(),
        Some(n) => format!("{n} pages, "),
        None => String::new(),
    };
    let passages_word = if o.passages == 1 {
        "passage"
    } else {
        "passages"
    };
    println!(
        "added: {} ({short}) — {pages_part}{} {passages_word}",
        o.title, o.passages
    );
    let ocr_n = o.pages_without_text.len();
    if ocr_n > 0 {
        let verb = if ocr_n == 1 {
            "page needs"
        } else {
            "pages need"
        };
        println!("  {ocr_n} {verb} OCR: coming in a later release");
    }
}

/// `engramma docs list [--cell <name>]`
pub(crate) fn run_list(cli: &Cli) -> Result<(), CliError> {
    let root = crate::root(cli);
    let cell_name = cli.docs_cell_name();
    let path = root.join("cells").join(format!("{cell_name}.sqlite"));

    if !path.exists() {
        // Default `docs` cell not created yet: report an empty list cleanly.
        if cli.cell.is_none() && cell_name == DEFAULT_DOCS_CELL {
            if cli.json {
                print_json(&serde_json::json!({
                    "cell": cell_name,
                    "documents": [],
                }));
            } else {
                println!("no documents (add one with `engramma docs add <file|url>`)");
            }
            return Ok(());
        }
        return Err(CliError::not_found(format!(
            "documents cell `{cell_name}` does not exist"
        )));
    }

    let cell = open_existing_docs_cell(&root, cell_name)?;
    let docs = list_documents(&root, &cell)?;

    if cli.json {
        print_json(&serde_json::json!({
            "cell": cell_name,
            "documents": docs,
        }));
    } else if docs.is_empty() {
        println!("no documents in `{cell_name}`");
    } else {
        for d in &docs {
            let short = Ulid::from_string(&d.id)
                .map(|u| id8(&u))
                .unwrap_or_else(|_| d.id.clone());
            let date = d.created_at.get(..10).unwrap_or(&d.created_at);
            let pages = match d.pages {
                Some(p) => format!("{p}p"),
                None => "-".to_string(),
            };
            let missing = if d.original_present {
                ""
            } else {
                "  [original not on this device]"
            };
            println!(
                "{short}  {:<4}  {:>4}  {:>3} passages  {date}  {:>8}  {}{missing}",
                d.kind,
                pages,
                d.passages,
                format_bytes(d.size),
                d.title
            );
        }
    }
    Ok(())
}

/// `engramma docs show <id> [--cell <name>]`
pub(crate) fn run_show(cli: &Cli, id: &str) -> Result<(), CliError> {
    let root = crate::root(cli);
    let cell_name = cli.docs_cell_name();
    let cell = open_existing_docs_cell(&root, cell_name)?;
    let detail = show_document(&root, &cell, id)?;

    if cli.json {
        print_json(&serde_json::json!({
            "cell": cell_name,
            "document": detail.document,
            "summary": detail.summary,
            "passages": detail.passages,
        }));
        return Ok(());
    }

    let d = &detail.document;
    println!("{} ({})", d.title, d.id);
    println!("  source: {}", d.source);
    println!(
        "  type: {} ({}) · size: {} · reader: {}",
        d.kind,
        d.mime,
        format_bytes(d.size),
        d.reader
    );
    if let Some(p) = d.pages {
        println!("  pages: {p}");
    }
    println!("  added: {} ({})", d.created_at, d.added_from);
    if !d.original_present {
        println!("  original: original not on this device");
    }
    if !d.pages_without_text.is_empty() {
        let ocr_n = d.pages_without_text.len();
        let verb = if ocr_n == 1 {
            "page needs"
        } else {
            "pages need"
        };
        println!("  {ocr_n} {verb} OCR: coming in a later release");
    }
    if !detail.summary.is_empty() {
        println!();
        println!("{}", detail.summary);
    }

    if detail.passages.is_empty() {
        println!("\n(no passages)");
    } else {
        println!("\nPassages ({}):", detail.passages.len());
        for (idx, p) in detail.passages.iter().enumerate() {
            let short = Ulid::from_string(&p.id)
                .map(|u| id8(&u))
                .unwrap_or_else(|_| p.id.clone());
            let anchor_desc = p
                .anchor
                .as_ref()
                .map(format_anchor_human)
                .unwrap_or_else(|| format!("order {}", p.order));
            let sec = p
                .section
                .as_deref()
                .map(|s| format!(" — {s}"))
                .unwrap_or_default();
            println!("\n[{}] ({short}) {anchor_desc}{sec}", idx + 1);
            println!("{}", p.text);
        }
    }
    Ok(())
}

fn format_anchor_human(meta: &AnchorMeta) -> String {
    let mut parts = Vec::new();
    let p = &meta.primary;
    if let Some(page) = p.page {
        let extra_pages: Vec<u32> = meta.extra.iter().filter_map(|e| e.page).collect();
        let max_p = extra_pages
            .iter()
            .copied()
            .chain(std::iter::once(page))
            .max()
            .unwrap_or(page);
        if max_p > page {
            parts.push(format!("pp. {page}–{max_p}"));
        } else {
            parts.push(format!("p. {page}"));
        }
    }
    if let Some(ref loc) = p.locator {
        parts.push(loc.clone());
    }
    if let Some([x0, y0, x1, y1]) = p.bbox {
        parts.push(format!("[{x0:.2}, {y0:.2}, {x1:.2}, {y1:.2}]"));
    }
    if parts.is_empty() {
        parts.push(format!("order {}", p.order));
    }
    parts.join(" ")
}

/// `engramma docs forget <id> [--cell <name>] [--yes] [--reason <text>]`
pub(crate) fn run_forget(
    cli: &Cli,
    id: &str,
    yes: bool,
    reason: Option<&str>,
) -> Result<(), CliError> {
    let root = crate::root(cli);
    let cell_name = cli.docs_cell_name();
    let cell = open_existing_docs_cell(&root, cell_name)?;
    let preview = forget_preview(&root, &cell, cell_name, id)?;

    if !yes {
        if cli.json || !stdin_is_a_terminal() {
            return Err(CliError::usage(
                "no terminal to confirm: pass `--yes` to forget this document",
            ));
        }
        let passages_word = if preview.passage_ids.len() == 1 {
            "passage"
        } else {
            "passages"
        };
        println!(
            "about to forget \"{}\" ({}) for good:",
            preview.title,
            id8(&preview.doc_id)
        );
        println!(
            "  the document and {} {passages_word} (with their vectors and log payloads) will be purged.",
            preview.passage_ids.len()
        );
        match (
            &preview.blob_hash,
            preview.blob_present,
            preview.blob_shared_elsewhere,
        ) {
            (Some(hash), true, false) => {
                let short_hash = &hash[..hash.len().min(12)];
                println!(
                    "  original blob {short_hash} ({}) will be deleted from disk.",
                    format_bytes(preview.blob_size)
                );
            }
            (Some(hash), true, true) => {
                let short_hash = &hash[..hash.len().min(12)];
                println!(
                    "  original blob {short_hash} is referenced by another document and will be kept."
                );
            }
            (Some(_), false, _) => {
                println!("  original blob is not on this device.");
            }
            (None, _, _) => {}
        }
        print!("proceed? [y/N] ");
        io::stdout().flush().ok();
        let mut answer = String::new();
        io::stdin()
            .read_line(&mut answer)
            .map_err(|e| CliError::internal(format!("stdin: {e}")))?;
        if !said_yes(&answer) {
            println!("aborted");
            return Ok(());
        }
    }

    let reason_text = reason
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("forgotten via docs forget");
    let outcome = forget_document(&root, &cell, &preview, reason_text, USER_AT_CLI)?;

    if cli.json {
        print_json(&serde_json::json!({
            "cell": cell_name,
            "forgotten": outcome.forgotten,
            "title": outcome.title,
            "passages_forgotten": outcome.passages_forgotten,
            "blob_hash": outcome.blob_hash,
            "blob_removed": outcome.blob_removed,
            "removed_blobs": outcome.removed_blobs,
            "scrubbed": outcome.scrubbed,
            "pending": outcome.pending,
        }));
    } else {
        let short = id8(&preview.doc_id);
        let passages_word = if outcome.passages_forgotten == 1 {
            "passage"
        } else {
            "passages"
        };
        let blob_note = if outcome.blob_removed {
            "original blob removed"
        } else if preview.blob_shared_elsewhere {
            "original blob kept (still referenced)"
        } else if preview.blob_present {
            "original blob kept"
        } else {
            "no original blob on this device"
        };
        println!(
            "forgotten: {} ({short}) — {} {passages_word} purged, {blob_note}",
            outcome.title, outcome.passages_forgotten
        );
    }

    if !outcome.pending.is_empty() {
        return Err(CliError::incomplete_forgetting(format!(
            "incomplete forgetting ({})",
            outcome.pending.join(", ")
        )));
    }
    let _ = ingest::DEFAULT_DOCS_CELL;
    Ok(())
}
