// SPDX-License-Identifier: Apache-2.0

//! Document ingestion, listing, inspection, and forgetting (stage 3.2).
//!
//! Shared between the CLI (`engramma docs`) and `engramma serve` (stage 4) so
//! both surfaces run the exact same pipeline: size check, content-addressed
//! blob storage, isolated child reading (`read_isolated` — never parsing user
//! files in-process), passage chunking, atomic single `put_notes`, and full
//! purge + cross-cell blob GC on forget.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;

use engramma_core::blobs::{self, BlobError, blob_path, hash_file, put_blob};
use engramma_core::docs::{
    AnchorMeta, is_corrected, normalize_title_spaces, parse_added_from, parse_anchor_meta,
    parse_blob_meta, parse_full_title, parse_pages_without_text, parse_reader, parse_section,
    round_coord, sanitize_passage_body, sanitize_relation_target, short_mime_label, shorten_title,
    strip_relations_section,
};
use engramma_core::embed::Embedder;
use engramma_core::format::yaml::YamlValue;
use engramma_core::format::{At, Lang, Note, NoteType};
use engramma_core::{Cell, CellKind, Confidence, RootCells, Status};
use engramma_docs::{
    Anchor, DEFAULT_MAX_TOKENS, MIME_CSV, MIME_DOCX, MIME_HTML, MIME_MD, MIME_PDF, MIME_PPTX,
    MIME_TXT, MIME_XLSX, PassageDraft, ReadDocument, ReadError, chunk_with, file_mime,
};
use serde::Serialize;
use time::OffsetDateTime;
use ulid::Ulid;

use crate::docs::{ReadLimits, read_isolated};
use crate::embedding;
use crate::grantscli;
use crate::output::CliError;

/// Default name of the documents cell.
pub const DEFAULT_DOCS_CELL: &str = "docs";
/// Maximum response body size accepted when downloading a URL (50 MiB).
pub const MAX_URL_BYTES: u64 = 50 * 1024 * 1024;
/// Global timeout for downloading one web page URL.
pub const URL_TIMEOUT: Duration = Duration::from_secs(60);

/// Whether a user-provided target string is an HTTP(S) URL.
#[must_use]
pub fn is_url(input: &str) -> bool {
    input.starts_with("http://") || input.starts_with("https://")
}

/// RAII temporary file used while downloading a URL snapshot (or receiving an
/// upload) before `put_blob`.
///
/// Created by `tempfile` directly in the system temp dir: an unpredictable
/// name opened with `O_EXCL` and mode 0600. No shared fixed subdirectory, so
/// another local user cannot pre-create the directory and swap the file
/// between our write and the child's read (the sticky temp dir forbids
/// renaming or removing a file someone else owns). Removed on drop.
pub struct DownloadGuard {
    path: tempfile::TempPath,
}

impl DownloadGuard {
    pub(crate) fn create_unique() -> Result<(Self, File), CliError> {
        let (file, path) = tempfile::Builder::new()
            .prefix("engramma-download-")
            .suffix(".tmp")
            .tempfile()?
            .into_parts();
        Ok((Self { path }, file))
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// Download `url` into a temporary file using `ureq` (same rustls + ring TLS
/// stack as model downloads), enforcing a strict byte ceiling (`max_bytes`).
/// Returns the temp-file guard and the response's base `Content-Type`, if any.
pub fn download_url(
    url: &str,
    max_bytes: u64,
    timeout: Duration,
) -> Result<(DownloadGuard, Option<String>), CliError> {
    if !is_url(url) {
        return Err(CliError::usage(format!(
            "unsupported URL scheme `{url}` (only http:// and https:// are supported)"
        )));
    }
    let response = ureq::get(url)
        .config()
        .timeout_global(Some(timeout))
        .user_agent(format!("engramma/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .call()
        .map_err(|e| CliError::internal(format!("fetch {url}: {e}")))?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(CliError::internal(format!("fetch {url}: HTTP {status}")));
    }
    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .map(|s| {
            s.split(';')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase()
        })
        .filter(|s| !s.is_empty());
    if let Some(len) = response
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u64>().ok())
        && len > max_bytes
    {
        return Err(CliError::usage(format!(
            "URL response too large: {len} bytes exceeds limit of {max_bytes} bytes (50 MiB)"
        )));
    }

    let (guard, mut file) = DownloadGuard::create_unique()?;
    let mut reader = response.into_body().into_reader();
    let mut buf = [0_u8; 64 * 1024];
    let mut total: u64 = 0;
    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| CliError::internal(format!("read {url}: {e}")))?;
        if n == 0 {
            break;
        }
        total = total.saturating_add(n as u64);
        if total > max_bytes {
            return Err(CliError::usage(format!(
                "URL response too large: exceeds limit of {max_bytes} bytes (50 MiB)"
            )));
        }
        file.write_all(&buf[..n])?;
    }
    file.flush()?;
    Ok((guard, content_type))
}

/// Validate a cell name for documents commands.
pub fn validate_docs_cell_name(name: &str) -> Result<(), CliError> {
    if !engramma_core::grants::is_cell_name(name) {
        return Err(CliError::usage(format!(
            "cell name `{name}` is invalid (use lowercase letters, digits, - and _)"
        )));
    }
    if engramma_core::snapshot_of(&format!("{name}.sqlite")).is_some() {
        return Err(CliError::usage(format!(
            "cell name `{name}` is reserved (the `-snap-<digits>` shape belongs to compact snapshots)"
        )));
    }
    Ok(())
}

/// Open an existing documents cell or create it as `CellKind::Documents` if
/// absent. Returns `(cell, created)`.
pub fn open_or_create_docs_cell(
    root: &Path,
    cell_name: &str,
    actor: &str,
) -> Result<(Cell, bool), CliError> {
    validate_docs_cell_name(cell_name)?;
    let path = root.join("cells").join(format!("{cell_name}.sqlite"));
    if path.exists() {
        let cell = crate::open_cell_armed(&path)?;
        ensure_documents_kind(&cell, cell_name)?;
        return Ok((cell, false));
    }

    // the root is the owner's folder before anything is born in it; `cells`
    // inherits
    engramma_core::private::prepare_root(root)?;
    fs::create_dir_all(root.join("cells"))?;
    let key = engramma_sync::device::DeviceKey::load_or_create(root)
        .map_err(|e| CliError::internal(e.to_string()))?;
    let grants = grantscli::open_root_grants(root, &key)?;
    let cells = RootCells::new(root, grants.handle.as_judge());
    let created = cells.create_documents(&path, cell_name, actor)?;
    if let Some(spec) = crate::embedding::local_spec(root) {
        crate::embedding::align(&created, &spec)?;
    }
    drop(created);
    let cell = crate::open_cell_armed(&path)?;
    Ok((cell, true))
}

/// Open an existing documents cell (fails if missing or if it is a memory cell).
pub fn open_existing_docs_cell(root: &Path, cell_name: &str) -> Result<Cell, CliError> {
    validate_docs_cell_name(cell_name)?;
    let path = root.join("cells").join(format!("{cell_name}.sqlite"));
    if !path.exists() {
        return Err(CliError::not_found(format!(
            "documents cell `{cell_name}` does not exist"
        )));
    }
    let cell = crate::open_cell_armed(&path)?;
    ensure_documents_kind(&cell, cell_name)?;
    Ok(cell)
}

pub(crate) fn ensure_documents_kind(cell: &Cell, cell_name: &str) -> Result<(), CliError> {
    if cell.kind()? != CellKind::Documents {
        return Err(CliError::usage(format!(
            "cell `{cell_name}` is a memory cell, not a documents cell \
             (use `--cell docs` or create one with `engramma cell create {cell_name} --documents`)"
        )));
    }
    Ok(())
}

/// Load the downloaded builtin tokenizer for accurate passage chunking without
/// loading ONNX weights. Returns `None` if no builtin model is downloaded.
#[must_use]
pub(crate) fn load_standalone_tokenizer(root: &Path) -> Option<engramma_embed::TokenizerCounter> {
    let configured_model = engramma_embed::config::load_config(root)
        .ok()
        .flatten()
        .filter(|c| c.kind == "builtin")
        .map(|c| c.model);
    engramma_embed::TokenizerCounter::load_downloaded(
        &engramma_embed::spec::model_root(),
        configured_model.as_deref(),
    )
}

/// Result of adding one document (file or URL) into a documents cell.
#[derive(Debug, Clone, Serialize)]
pub struct AddOutcome {
    pub id: String,
    pub title: String,
    pub full_title: Option<String>,
    pub source: String,
    pub mime: String,
    pub hash: String,
    pub size: u64,
    pub pages: Option<u32>,
    pub passages: usize,
    pub pages_without_text: Vec<u32>,
    pub page_kinds: Vec<engramma_docs::PageKind>,
    pub reader: String,
    pub added_from: String,
    pub duplicate: bool,
}

/// Ingest a local file into `cell` under `root`.
///
/// Always reads the file inside an isolated child process (`read_isolated`),
/// never in-process. If a living document with the same blake3 hash already
/// exists in `cell`, returns `AddOutcome { duplicate: true, .. }` without
/// creating duplicate notes.
#[allow(clippy::too_many_arguments)]
pub fn add_local_file(
    root: &Path,
    cell: &Cell,
    file_path: &Path,
    display_name: Option<&str>,
    limits: ReadLimits,
    count_tokens: &dyn Fn(&str) -> usize,
    actor: &str,
) -> Result<AddOutcome, CliError> {
    let meta = fs::metadata(file_path)
        .map_err(|e| CliError::usage(format!("{}: {e}", file_path.display())))?;
    if !meta.is_file() {
        return Err(CliError::usage(format!(
            "{} is not a regular file",
            file_path.display()
        )));
    }
    if meta.len() > limits.max_file_bytes {
        return Err(read_error_to_cli(ReadError::FileTooLarge {
            size: meta.len(),
            max: limits.max_file_bytes,
        }));
    }

    let filename = display_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            file_path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| "document".to_string());
    let source = format!("file:{filename}");
    let is_html_ext = Path::new(&filename)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "html" | "htm" | "xhtml"));

    ingest_from_disk(
        root,
        cell,
        file_path,
        &source,
        &filename,
        "file",
        file_mime(Path::new(&filename))
            .filter(|m| matches!(*m, MIME_TXT | MIME_MD | MIME_CSV))
            .unwrap_or("auto"),
        is_html_ext,
        limits,
        count_tokens,
        actor,
    )
}

/// Download `url` (HTML snapshot, capped at [`MAX_URL_BYTES`]) and ingest it
/// into `cell` under `root`.
pub fn add_url(
    root: &Path,
    cell: &Cell,
    url: &str,
    limits: ReadLimits,
    count_tokens: &dyn Fn(&str) -> usize,
    actor: &str,
) -> Result<AddOutcome, CliError> {
    let (guard, content_type) = download_url(url, MAX_URL_BYTES, URL_TIMEOUT)?;
    let (mime_hint, allow_html_fallback) = match content_type.as_deref() {
        Some(MIME_HTML | "application/xhtml+xml") => (MIME_HTML, true),
        Some(other) if is_supported_mime(other) => (other, false),
        _ => ("auto", true),
    };
    let fallback_title = url_fallback_title(url);
    ingest_from_disk(
        root,
        cell,
        guard.path(),
        url,
        &fallback_title,
        "url",
        mime_hint,
        allow_html_fallback,
        limits,
        count_tokens,
        actor,
    )
}

#[allow(clippy::too_many_arguments)]
fn ingest_from_disk(
    root: &Path,
    cell: &Cell,
    bytes_path: &Path,
    source: &str,
    fallback_title: &str,
    added_from: &str,
    mime_hint: &str,
    allow_html_fallback: bool,
    limits: ReadLimits,
    count_tokens: &dyn Fn(&str) -> usize,
    actor: &str,
) -> Result<AddOutcome, CliError> {
    let _reservation = reserve_blobs(root)?;
    // 1. Fast duplicate check by blake3 hash in this cell before writing blobs
    //    or spawning the isolated reader child.
    let (initial_hash, _) = hash_file(bytes_path).map_err(blob_error_to_cli)?;
    if let Some(existing) = cell.find_document_by_blob_hash(&initial_hash)? {
        return Ok(duplicate_outcome(cell, &existing, &initial_hash));
    }

    // 2. Store the original content-addressed blob atomically (read-only).
    let existed_before = blob_path(root, &initial_hash).exists();
    let blob = put_blob(root, bytes_path).map_err(blob_error_to_cli)?;
    // Re-check duplicate if the source file changed between hash and put_blob.
    if blob.hash != initial_hash
        && let Some(existing) = cell.find_document_by_blob_hash(&blob.hash)?
    {
        return Ok(duplicate_outcome(cell, &existing, &blob.hash));
    }
    let stored_path = blob_path(root, &blob.hash);

    // 3. Read strictly via the isolated child process (`read_isolated`).
    let read_res = match read_isolated(&stored_path, mime_hint, limits) {
        Ok(doc) => Ok(doc),
        Err(ReadError::Unsupported(_)) if allow_html_fallback && mime_hint != MIME_HTML => {
            read_isolated(&stored_path, MIME_HTML, limits)
        }
        Err(e) => Err(e),
    };
    let read_doc = match read_res {
        Ok(doc) => doc,
        Err(err) => {
            if !existed_before {
                cleanup_unreferenced_blobs(root);
            }
            return Err(read_error_to_cli(err));
        }
    };

    // 4. Chunk into passages using the provided token counter (model tokenizer
    //    if downloaded, otherwise chars / 4).
    let drafts = chunk_with(&read_doc, DEFAULT_MAX_TOKENS, count_tokens);
    let mime = mime_for_reader(&read_doc.reader);
    let (title, full_title) = prepare_title(read_doc.title.as_deref(), fallback_title);

    // 5. Build `document` + all `passage` notes and commit in ONE `put_notes`.
    let notes = build_document_and_passages(
        engramma_core::id::new_ulid().map_err(CliError::from)?,
        &title,
        full_title.as_deref(),
        source,
        added_from,
        mime,
        &blob,
        &read_doc,
        &drafts,
    )?;
    let doc_id = notes[0].id;
    let passage_count = drafts.len();

    if let Err(err) = cell.put_notes(&notes, actor) {
        if !existed_before {
            cleanup_unreferenced_blobs(root);
        }
        return Err(CliError::from(err));
    }

    Ok(AddOutcome {
        id: doc_id.to_string(),
        title,
        full_title,
        source: source.to_string(),
        mime: mime.to_string(),
        hash: blob.hash,
        size: blob.size,
        pages: read_doc.pages,
        passages: passage_count,
        pages_without_text: read_doc.pages_without_text,
        page_kinds: read_doc.page_kinds,
        reader: read_doc.reader,
        added_from: added_from.to_string(),
        duplicate: false,
    })
}

fn page_kinds(note: &Note) -> Vec<engramma_docs::PageKind> {
    engramma_core::docs::extension(note, "x-pdf-page-kinds")
        .and_then(YamlValue::as_str)
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_default()
}

fn duplicate_outcome(cell: &Cell, existing: &Note, hash: &str) -> AddOutcome {
    let blob = parse_blob_meta(existing);
    let passages = cell
        .passages_of_document(existing)
        .map(|p| p.len())
        .unwrap_or(0);
    AddOutcome {
        id: existing.id.to_string(),
        title: existing.display_title().to_string(),
        full_title: parse_full_title(existing),
        source: existing.source.clone(),
        mime: blob
            .as_ref()
            .map(|b| b.mime.clone())
            .unwrap_or_else(|| "application/octet-stream".to_string()),
        hash: blob
            .as_ref()
            .map(|b| b.hash.clone())
            .unwrap_or_else(|| hash.to_string()),
        size: blob.as_ref().map(|b| b.size).unwrap_or(0),
        pages: blob.and_then(|b| b.pages),
        passages,
        pages_without_text: parse_pages_without_text(existing),
        page_kinds: page_kinds(existing),
        reader: parse_reader(existing).unwrap_or_default(),
        added_from: parse_added_from(existing).unwrap_or_else(|| "file".to_string()),
        duplicate: true,
    }
}

/// Register the configured embedder's model on `cell` when the cell has no
/// target model yet, then run one `embed_pending` pass (matching `import`).
pub fn embed_docs_cell(
    cell: &Cell,
    embedder: Option<&dyn Embedder>,
) -> Result<Option<(usize, usize)>, CliError> {
    let Some(embedder) = embedder else {
        return Ok(None);
    };
    if cell.models()?.is_empty() {
        cell.add_model(embedder.model_id(), embedder.dim())?;
    }
    let report =
        embedding::embed_pending_if_target(cell, Some(embedder), embedding::WRITE_EMBED_BATCH)?;
    Ok(report.map(|r| (r.done, r.remaining)))
}

/// Reread only the stored bytes. Keep unchanged passage IDs and retire stale
/// passages in the same transaction that publishes the replacement index.
pub(crate) fn reprocess(
    root: &Path,
    cell: &Cell,
    id: Ulid,
    actor: &str,
) -> Result<DocumentSummary, CliError> {
    let doc = cell.get(&id)?;
    if doc.note_type != NoteType::Document || doc.status != Status::Active {
        return Err(CliError::usage("expected an active document"));
    }
    let old = cell.passages_of_document(&doc)?;
    if old.iter().any(|p| ocr_page(p).is_some()) {
        return Err(CliError::usage("document has reviewed OCR passages"));
    }
    if old.iter().any(is_corrected) {
        return Err(CliError::usage("document has manual corrections"));
    }
    let meta = document_summary(root, &doc, old.len());
    if !meta.original_present {
        return Err(CliError::usage("original unavailable"));
    }
    let path = blob_path(root, &meta.hash);
    let (hash, size) = hash_file(&path).map_err(blob_error_to_cli)?;
    if hash != meta.hash || size != meta.size {
        return Err(CliError::usage("original integrity check failed"));
    }
    let read =
        read_isolated(&path, &meta.mime, ReadLimits::default()).map_err(read_error_to_cli)?;
    let tok = load_standalone_tokenizer(root);
    let drafts = chunk_with(&read, DEFAULT_MAX_TOKENS, |s: &str| {
        tok.as_ref()
            .map_or_else(|| engramma_docs::estimate_tokens(s), |t| t.count(s))
    });
    if drafts.is_empty() && !old.is_empty() {
        return Err(CliError::usage(
            "no text extracted; existing passages retained",
        ));
    }
    let mut fresh = build_document_and_passages(
        id,
        &meta.title,
        meta.full_title.as_deref(),
        &meta.source,
        &meta.added_from,
        &meta.mime,
        &blobs::BlobRef { hash, size },
        &read,
        &drafts,
    )?
    .into_iter();
    let generated = fresh
        .next()
        .ok_or_else(|| CliError::internal("missing document"))?;
    let mut revised = doc.clone();
    revised.body = generated.body;
    revised.lang = generated.lang;
    let derived = |k: &str| {
        matches!(
            k,
            "x-pdf-page-kinds" | "x-reader" | "x-pages-without-text" | "x-blob"
        )
    };
    revised.extensions.retain(|(k, _)| !derived(k));
    revised
        .extensions
        .extend(generated.extensions.into_iter().filter(|(k, _)| derived(k)));
    let mut batch = Vec::new();
    for (i, p) in fresh.enumerate() {
        if old.get(i).is_some_and(|o| {
            parse_anchor_meta(o) == parse_anchor_meta(&p)
                && parse_section(o) == parse_section(&p)
                && strip_relations_section(&o.body) == strip_relations_section(&p.body)
        }) {
            continue;
        }
        batch.push(p);
        if let Some(o) = old.get(i) {
            batch.push(o.clone());
        }
    }
    batch.extend(old.iter().skip(drafts.len()).cloned());
    let previous: HashSet<_> = old.iter().map(|o| o.id).collect();
    for note in &mut batch {
        if previous.contains(&note.id) {
            note.status = Status::Deleted;
            note.updated_at = generated.updated_at;
        }
    }
    if !batch.is_empty() || revised.to_json() != doc.to_json() {
        revised.updated_at = generated.updated_at;
        batch.push(revised.clone());
        cell.put_document_revision(&doc, &old, &batch, actor)?;
    }
    Ok(document_summary(root, &revised, drafts.len()))
}

#[allow(clippy::too_many_arguments)]
fn build_document_and_passages(
    doc_id: Ulid,
    title: &str,
    full_title: Option<&str>,
    source: &str,
    added_from: &str,
    mime: &str,
    blob: &blobs::BlobRef,
    read_doc: &ReadDocument,
    drafts: &[PassageDraft],
) -> Result<Vec<Note>, CliError> {
    let now_dt = OffsetDateTime::now_utc();
    let now = At(now_dt.replace_nanosecond(0).unwrap_or(now_dt));

    let lang = read_doc.lang.as_deref().and_then(|l| Lang::parse(l).ok());

    let mut blob_fields = vec![
        ("hash".to_string(), YamlValue::Str(blob.hash.clone())),
        ("mime".to_string(), YamlValue::Str(mime.to_string())),
        ("size".to_string(), YamlValue::Int(blob.size as i64)),
    ];
    if let Some(pages) = read_doc.pages {
        blob_fields.push(("pages".to_string(), YamlValue::Int(i64::from(pages))));
    }

    let mut doc_ext = vec![
        ("x-blob".to_string(), YamlValue::Map(blob_fields)),
        (
            "x-reader".to_string(),
            YamlValue::Str(read_doc.reader.clone()),
        ),
        (
            "x-added-from".to_string(),
            YamlValue::Str(added_from.to_string()),
        ),
    ];
    if let Some(ft) = full_title {
        doc_ext.push(("x-full-title".to_string(), YamlValue::Str(ft.to_string())));
    }
    if !read_doc.pages_without_text.is_empty() {
        doc_ext.push((
            "x-pages-without-text".to_string(),
            YamlValue::Seq(
                read_doc
                    .pages_without_text
                    .iter()
                    .map(|&p| YamlValue::Int(i64::from(p)))
                    .collect(),
            ),
        ));
    }

    if !read_doc.page_kinds.is_empty() {
        let kinds = serde_json::to_string(&read_doc.page_kinds)
            .map_err(|e| CliError::internal(e.to_string()))?;
        doc_ext.push(("x-pdf-page-kinds".into(), YamlValue::Str(kinds)));
    }
    let summary_body = build_document_summary(read_doc, drafts);
    let doc_note = Note {
        id: doc_id,
        note_type: NoteType::Document,
        title: Some(title.to_string()),
        body: summary_body,
        tags: Vec::new(),
        scope: None,
        lang,
        source: source.to_string(),
        confidence: Confidence::External,
        status: Status::Active,
        valid_from: None,
        valid_to: None,
        supersedes: Vec::new(),
        created_at: now,
        updated_at: now,
        extensions: doc_ext,
    };

    let mut notes = vec![doc_note];
    notes.extend(passage_notes(doc_id, title, source, lang, now, drafts)?);
    Ok(notes)
}

fn passage_notes(
    doc_id: Ulid,
    title: &str,
    source: &str,
    lang: Option<Lang>,
    now: At,
    drafts: &[PassageDraft],
) -> Result<Vec<Note>, CliError> {
    let rel_target = {
        let s = sanitize_relation_target(title);
        if s.is_empty() { doc_id.to_string() } else { s }
    };

    let mut notes = Vec::with_capacity(drafts.len());
    for draft in drafts {
        let passage_id = engramma_core::id::new_ulid().map_err(CliError::from)?;
        let safe_text = sanitize_passage_body(&draft.text);
        let body = format!("{safe_text}\n\n## Relations\n- part_of:: [[{rel_target}]]\n");

        let mut ext = vec![
            ("x-document".to_string(), YamlValue::Str(doc_id.to_string())),
            (
                "x-anchor".to_string(),
                anchor_to_yaml(&draft.anchor, &draft.anchors[1..]),
            ),
        ];
        if let Some(ref sec) = draft.section {
            let clean_sec = sec.replace(['\r', '\n'], " ");
            let clean_sec = clean_sec.trim();
            if !clean_sec.is_empty() {
                ext.push((
                    "x-section".to_string(),
                    YamlValue::Str(clean_sec.to_string()),
                ));
            }
        }

        notes.push(Note {
            id: passage_id,
            note_type: NoteType::Passage,
            title: None,
            body,
            tags: Vec::new(),
            scope: None,
            lang,
            source: source.to_string(),
            confidence: Confidence::External,
            status: Status::Active,
            valid_from: None,
            valid_to: None,
            supersedes: Vec::new(),
            created_at: now,
            updated_at: now,
            extensions: ext,
        });
    }

    Ok(notes)
}

fn ocr_page(p: &Note) -> Option<u32> {
    let a = parse_anchor_meta(p)?.primary;
    a.locator.as_deref()?.starts_with("ocr:").then_some(a.page?)
}

pub(crate) struct OcrSource {
    pub region: Option<[f64; 4]>,
    doc: Note,
    passages: Vec<Note>,
    pub path: std::path::PathBuf,
    page: u32,
}

pub(crate) fn ocr_source(
    root: &Path,
    cell: &Cell,
    id: Ulid,
    page: u32,
    expected: &str,
    region: Option<[f64; 4]>,
) -> Result<OcrSource, CliError> {
    let doc = cell.get(&id)?;
    let meta = document_summary(root, &doc, 0);
    if doc.note_type != NoteType::Document
        || doc.status != Status::Active
        || meta.mime != MIME_PDF
        || !meta.original_present
        || meta.hash != expected
        || page == 0
        || page > meta.pages.unwrap_or(0)
        || region.is_none()
            && !meta
                .page_kinds
                .get((page - 1) as usize)
                .is_some_and(|k| k.suggests_ocr())
    {
        return Err(CliError::usage(
            "Expected a scan or marginal page of the saved PDF",
        ));
    }
    let passages = cell.passages_of_document(&doc)?;
    let region = region.map(super::ocr::validate_region).transpose()?;
    if passages.iter().any(|p| {
        ocr_page(p) == Some(page) && parse_anchor_meta(p).is_some_and(|a| a.primary.bbox == region)
    }) {
        return Err(CliError::usage("OCR already saved for this page or region"));
    }
    let path = blob_path(root, &meta.hash);
    if hash_file(&path).map_err(blob_error_to_cli)? != (meta.hash, meta.size) {
        return Err(CliError::usage("original integrity check failed"));
    }
    Ok(OcrSource {
        region,
        doc,
        passages,
        path,
        page,
    })
}

impl OcrSource {
    /// Append only. The transaction verifies the complete document snapshot.
    pub(crate) fn accept(
        self,
        cell: &Cell,
        text: &str,
        actor: &str,
        latin: bool,
    ) -> Result<(), CliError> {
        let (locator, section) = if latin {
            ("ocr:latin", "OCR · PP-OCRv5 Latin")
        } else {
            ("ocr:fast", "OCR · Tesseract Fast")
        };
        let text = text.trim();
        if text.is_empty() || text.len() > super::ocr::MAX_TEXT || text.contains('\0') {
            return Err(CliError::usage("Invalid OCR page text"));
        }
        let Self {
            doc,
            passages,
            page,
            ..
        } = self;
        let anchor = Anchor {
            page: Some(page),
            bbox: self.region,
            locator: Some(locator.into()),
            order: 0,
        };
        let read = ReadDocument {
            title: None,
            lang: None,
            pages: Some(1),
            blocks: vec![engramma_docs::Block {
                kind: engramma_docs::BlockKind::Paragraph,
                text: text.into(),
                anchor,
                section: Some(section.into()),
            }],
            pages_without_text: vec![],
            page_kinds: vec![],
            reader: locator.into(),
        };
        let mut drafts = chunk_with(&read, DEFAULT_MAX_TOKENS, engramma_docs::estimate_tokens);
        let mut order = passages
            .iter()
            .filter_map(parse_anchor_meta)
            .map(|a| a.primary.order)
            .max();
        for draft in &mut drafts {
            let next = match order {
                None => 0,
                Some(n) => n
                    .checked_add(1)
                    .ok_or_else(|| CliError::usage("Too many passages"))?,
            };
            draft.anchor.order = next;
            draft.anchors[0].order = next;
            order = Some(next);
        }
        let now = OffsetDateTime::now_utc();
        let notes = passage_notes(
            doc.id,
            doc.display_title(),
            &doc.source,
            doc.lang,
            At(now.replace_nanosecond(0).unwrap_or(now)),
            &drafts,
        )?;
        if notes.is_empty() {
            return Err(CliError::usage("Empty OCR page"));
        }
        cell.put_document_revision(&doc, &passages, &notes, actor)?;
        Ok(())
    }
}

fn build_document_summary(read_doc: &ReadDocument, drafts: &[PassageDraft]) -> String {
    let mut lines = Vec::new();
    if let Some(pages) = read_doc.pages {
        lines.push(format!("Pages: {pages}"));
    }
    if let Some(ref lang) = read_doc.lang {
        lines.push(format!("Language: {lang}"));
    }
    lines.push(format!("Passages: {}", drafts.len()));

    let mut sections: Vec<String> = Vec::new();
    for d in drafts {
        if let Some(ref sec) = d.section {
            let trimmed = sec.trim();
            if !trimmed.is_empty() && !sections.iter().any(|s| s == trimmed) {
                sections.push(trimmed.to_string());
                if sections.len() >= 12 {
                    break;
                }
            }
        }
    }
    if !sections.is_empty() {
        lines.push(format!("Sections: {}", sections.join(", ")));
    }
    let nums: Vec<_> = read_doc
        .page_kinds
        .iter()
        .enumerate()
        .filter(|(_, kind)| kind.suggests_ocr())
        .map(|(i, _)| (i + 1).to_string())
        .collect();
    if !nums.is_empty() {
        lines.push(format!("OCR candidates: {}", nums.join(", ")));
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

fn anchor_fields(a: &Anchor) -> Vec<(String, YamlValue)> {
    let page = match a.page {
        Some(p) => YamlValue::Int(i64::from(p)),
        None => YamlValue::Null,
    };
    let bbox = match a.bbox {
        Some([x0, y0, x1, y1]) => YamlValue::Seq(vec![
            YamlValue::Float(round_coord(x0)),
            YamlValue::Float(round_coord(y0)),
            YamlValue::Float(round_coord(x1)),
            YamlValue::Float(round_coord(y1)),
        ]),
        None => YamlValue::Null,
    };
    let locator = match &a.locator {
        Some(l) => YamlValue::Str(l.clone()),
        None => YamlValue::Null,
    };
    vec![
        ("page".to_string(), page),
        ("bbox".to_string(), bbox),
        ("locator".to_string(), locator),
        ("order".to_string(), YamlValue::Int(i64::from(a.order))),
    ]
}

fn anchor_to_yaml(primary: &Anchor, extra: &[Anchor]) -> YamlValue {
    let mut fields = anchor_fields(primary);
    if !extra.is_empty() {
        let seq = extra
            .iter()
            .map(|a| YamlValue::Map(anchor_fields(a)))
            .collect();
        fields.push(("extra".to_string(), YamlValue::Seq(seq)));
    }
    YamlValue::Map(fields)
}

fn prepare_title(extracted: Option<&str>, fallback: &str) -> (String, Option<String>) {
    if let Some(t) = extracted {
        let c = normalize_title_spaces(t);
        if !c.is_empty() {
            return shorten_title(&c);
        }
    }
    let fb = normalize_title_spaces(fallback);
    if fb.is_empty() {
        ("Untitled document".to_string(), None)
    } else {
        shorten_title(&fb)
    }
}

fn url_fallback_title(url: &str) -> String {
    let without_scheme = url.split_once("://").map(|(_, rest)| rest).unwrap_or(url);
    let without_query = without_scheme
        .split(['?', '#'])
        .next()
        .unwrap_or(without_scheme)
        .trim_end_matches('/');
    if without_query.is_empty() {
        url.to_string()
    } else {
        without_query.to_string()
    }
}

fn mime_for_reader(reader: &str) -> &'static str {
    let base = reader.split('@').next().unwrap_or(reader);
    match base {
        "pdf-text" => MIME_PDF,
        "docx" => MIME_DOCX,
        "pptx" => MIME_PPTX,
        "xlsx" => MIME_XLSX,
        "txt" => MIME_TXT,
        "markdown" => MIME_MD,
        "csv" => MIME_CSV,
        "html-reader" => MIME_HTML,
        _ => "application/octet-stream",
    }
}

fn is_supported_mime(mime: &str) -> bool {
    matches!(
        mime,
        MIME_PDF | MIME_DOCX | MIME_PPTX | MIME_XLSX | MIME_HTML | "application/xhtml+xml"
    )
}

fn read_error_to_cli(err: ReadError) -> CliError {
    match err {
        ReadError::Unsupported(_)
        | ReadError::FileTooLarge { .. }
        | ReadError::TooManyPages { .. } => CliError::usage(err.to_string()),
        other => CliError::internal(other.to_string()),
    }
}

fn blob_error_to_cli(err: BlobError) -> CliError {
    CliError::internal(err.to_string())
}

/// Serialize publication of a blob and its reference with cross-cell GC.
pub(crate) fn reserve_blobs(root: &Path) -> Result<File, CliError> {
    let file = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(root.join(".blobs.lock"))?;
    file.lock()?;
    Ok(file)
}

/// Prepare an isolated snapshot without making its bytes visible in the store.
/// The import from a folder is Unix's alone, and so is the one caller of
/// this: elsewhere nothing reads it.
#[cfg(unix)]
pub(crate) fn prepare_local_document(
    path: &Path,
    name: &str,
    blob: &blobs::BlobRef,
    limits: ReadLimits,
) -> Result<Vec<Note>, CliError> {
    let mime = file_mime(Path::new(name)).ok_or_else(|| CliError::usage("unsupported"))?;
    let hint = match mime {
        MIME_TXT | MIME_MD | MIME_CSV | MIME_HTML | MIME_PDF => mime,
        _ => "auto",
    };
    let doc = read_isolated(path, hint, limits).map_err(read_error_to_cli)?;
    if mime_for_reader(&doc.reader) != mime {
        return Err(CliError::usage("unsupported"));
    }
    let drafts = chunk_with(
        &doc,
        DEFAULT_MAX_TOKENS,
        engramma_core::embed::default_token_estimate,
    );
    let (title, full) = prepare_title(doc.title.as_deref(), name);
    let mut notes = build_document_and_passages(
        engramma_core::id::new_ulid()?,
        &title,
        full.as_deref(),
        &format!("file:{name}"),
        "file",
        mime,
        blob,
        &doc,
        &drafts,
    )?;
    for note in &mut notes {
        note.status = Status::Quarantined;
    }
    Ok(notes)
}

fn cleanup_unreferenced_blobs(root: &Path) {
    if let Ok(referenced) = referenced_blobs_across_root(root) {
        let _ = blobs::collect_unreferenced(root, &referenced);
    }
}

/// Collect referenced blake3 hashes across every `Documents` cell in `root`
/// without creating a device key or grants registry.
pub fn referenced_blobs_across_root(root: &Path) -> Result<HashSet<String>, CliError> {
    let dir = root.join("cells");
    let entries = match fs::read_dir(&dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(HashSet::new()),
        Err(e) => return Err(CliError::from(e)),
    };
    let mut hashes = HashSet::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if p.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| engramma_core::snapshot_of(n).is_some())
        {
            continue;
        }
        if p.extension().is_some_and(|e| e == "sqlite") {
            let cell = Cell::open_as_is(&p)?;
            if cell.kind()? == CellKind::Documents {
                hashes.extend(cell.referenced_blob_hashes()?);
            }
        }
    }
    Ok(hashes)
}

// ---------------------------------------------------------------------------
// Listing, inspecting, and forgetting documents
// ---------------------------------------------------------------------------

/// One row of `engramma docs list` (and `GET /api/v1/cells/{cell}/documents`).
#[derive(Debug, Clone, Serialize)]
pub struct DocumentSummary {
    pub id: String,
    pub title: String,
    pub full_title: Option<String>,
    pub source: String,
    pub mime: String,
    pub kind: &'static str,
    pub hash: String,
    pub size: u64,
    pub pages: Option<u32>,
    pub passages: usize,
    pub created_at: String,
    pub reader: String,
    pub added_from: String,
    pub pages_without_text: Vec<u32>,
    pub page_kinds: Vec<engramma_docs::PageKind>,
    pub original_present: bool,
}

/// One passage entry in `engramma docs show`.
#[derive(Debug, Clone, Serialize)]
pub struct PassageView {
    pub id: String,
    pub order: u32,
    pub section: Option<String>,
    pub anchor: Option<AnchorMeta>,
    pub text: String,
    pub corrected: bool,
    pub has_history: bool,
}

/// Full document + ordered passages returned by `engramma docs show`.
#[derive(Debug, Clone, Serialize)]
pub struct DocumentDetail {
    pub document: DocumentSummary,
    pub summary: String,
    pub passages: Vec<PassageView>,
}

/// List all living documents in `cell`, newest first.
pub fn list_documents(root: &Path, cell: &Cell) -> Result<Vec<DocumentSummary>, CliError> {
    let docs = cell.documents()?;
    let counts = cell.passage_counts_by_document()?;
    let mut out = Vec::with_capacity(docs.len());
    for doc in &docs {
        let passages = counts.get(&doc.id).copied().unwrap_or(0);
        out.push(document_summary(root, doc, passages));
    }
    Ok(out)
}

/// Build a [`PassageView`] for a single `passage` note.
#[must_use]
pub fn passage_view_of(p: &Note, has_history: bool) -> PassageView {
    let anchor = parse_anchor_meta(p);
    let order = anchor.as_ref().map(|a| a.primary.order).unwrap_or(0);
    PassageView {
        id: p.id.to_string(),
        order,
        section: parse_section(p),
        anchor,
        text: strip_relations_section(&p.body),
        corrected: is_corrected(p),
        has_history,
    }
}

/// Build a [`DocumentSummary`] for one `document` note using its current living
/// passage count in `cell`.
pub fn document_summary_of(
    root: &Path,
    cell: &Cell,
    doc: &Note,
) -> Result<DocumentSummary, CliError> {
    let passages = cell.passages_of_document(doc)?.len();
    Ok(document_summary(root, doc, passages))
}

/// Resolve one document by id/prefix and return it with its ordered passages.
pub fn show_document(root: &Path, cell: &Cell, id_input: &str) -> Result<DocumentDetail, CliError> {
    let doc_id = cell.resolve_note_id(id_input)?;
    let doc = cell.get(&doc_id)?;
    if doc.note_type != NoteType::Document {
        return Err(CliError::usage(format!(
            "note {} is a `{}`, not a `document`",
            doc.id,
            doc.note_type.as_str()
        )));
    }
    let passages = cell.passages_of_document(&doc)?;
    let with_history = cell.notes_with_history()?;
    let summary = document_summary(root, &doc, passages.len());
    let mut views: Vec<PassageView> = passages
        .iter()
        .map(|p| passage_view_of(p, with_history.contains(&p.id)))
        .collect();
    if passages.iter().any(|p| ocr_page(p).is_some()) {
        views.sort_by_key(|p| p.anchor.as_ref().and_then(|a| a.primary.page));
    }
    Ok(DocumentDetail {
        document: summary,
        summary: doc.body.trim_end().to_string(),
        passages: views,
    })
}

fn document_summary(root: &Path, doc: &Note, passages: usize) -> DocumentSummary {
    let blob = parse_blob_meta(doc);
    let hash = blob.as_ref().map(|b| b.hash.clone()).unwrap_or_default();
    let mime = blob
        .as_ref()
        .map(|b| b.mime.clone())
        .unwrap_or_else(|| "application/octet-stream".to_string());
    let original_present = !hash.is_empty() && blob_path(root, &hash).is_file();
    DocumentSummary {
        id: doc.id.to_string(),
        title: doc.display_title().to_string(),
        full_title: parse_full_title(doc),
        source: doc.source.clone(),
        kind: short_mime_label(&mime),
        mime,
        hash,
        size: blob.as_ref().map(|b| b.size).unwrap_or(0),
        pages: blob.and_then(|b| b.pages),
        passages,
        created_at: doc.created_at.to_db_string(),
        reader: parse_reader(doc).unwrap_or_default(),
        added_from: parse_added_from(doc).unwrap_or_else(|| "file".to_string()),
        pages_without_text: parse_pages_without_text(doc),
        page_kinds: page_kinds(doc),
        original_present,
    }
}

/// Preview of what `engramma docs forget <id>` will remove.
#[derive(Debug, Clone)]
pub struct ForgetPreview {
    pub doc_id: Ulid,
    pub title: String,
    pub passage_ids: Vec<Ulid>,
    pub blob_hash: Option<String>,
    pub blob_size: u64,
    pub blob_present: bool,
    pub blob_shared_elsewhere: bool,
}

/// Result of executing `engramma docs forget <id>`.
#[derive(Debug, Clone, Serialize)]
pub struct ForgetOutcome {
    pub forgotten: String,
    pub title: String,
    pub passages_forgotten: usize,
    pub blob_hash: Option<String>,
    pub blob_removed: bool,
    pub removed_blobs: Vec<String>,
    pub scrubbed: bool,
    pub pending: Vec<String>,
}

/// Compute the preview for forgetting `id_input` in `cell` (does not write).
pub fn forget_preview(
    root: &Path,
    cell: &Cell,
    cell_name: &str,
    id_input: &str,
) -> Result<ForgetPreview, CliError> {
    let doc_id = cell.resolve_note_id(id_input)?;
    let doc = cell.get(&doc_id)?;
    if doc.note_type != NoteType::Document {
        return Err(CliError::usage(format!(
            "note {} is a `{}`, not a `document`",
            doc.id,
            doc.note_type.as_str()
        )));
    }
    let passages = cell.all_passages_of_document(&doc)?;
    let passage_ids: Vec<Ulid> = passages.into_iter().map(|p| p.id).collect();
    let blob = parse_blob_meta(&doc);
    let blob_hash = blob.as_ref().map(|b| b.hash.clone());
    let blob_size = blob.as_ref().map(|b| b.size).unwrap_or(0);
    let blob_present = blob_hash
        .as_deref()
        .is_some_and(|h| blob_path(root, h).is_file());
    let blob_shared_elsewhere = match blob_hash.as_deref() {
        Some(h) => is_blob_referenced_elsewhere(root, cell, cell_name, &doc_id, h)?,
        None => false,
    };
    Ok(ForgetPreview {
        doc_id,
        title: doc.display_title().to_string(),
        passage_ids,
        blob_hash,
        blob_size,
        blob_present,
        blob_shared_elsewhere,
    })
}

pub(crate) fn is_blob_referenced_elsewhere(
    root: &Path,
    this_cell: &Cell,
    this_cell_name: &str,
    excluding_doc_id: &Ulid,
    hash: &str,
) -> Result<bool, CliError> {
    // Check other documents in the same cell.
    for other in this_cell.documents()? {
        if other.id != *excluding_doc_id && parse_blob_meta(&other).is_some_and(|b| b.hash == hash)
        {
            return Ok(true);
        }
    }
    // Check all other documents cells under `root`.
    let dir = root.join("cells");
    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| engramma_core::snapshot_of(n).is_some())
            {
                continue;
            }
            if p.extension().is_some_and(|e| e == "sqlite")
                && let Some(stem) = p.file_stem().and_then(|s| s.to_str())
                && stem != this_cell_name
            {
                let other_cell = Cell::open_as_is(&p)?;
                if other_cell.kind()? == CellKind::Documents
                    && other_cell.referenced_blob_hashes()?.contains(hash)
                {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}

/// Purge all passages of `preview.doc_id`, purge the document note itself, and
/// run `collect_unreferenced` across every documents cell in `root`.
pub fn forget_document(
    root: &Path,
    cell: &Cell,
    preview: &ForgetPreview,
    reason: &str,
    actor: &str,
) -> Result<ForgetOutcome, CliError> {
    let mut pending: Vec<String> = Vec::new();
    for pid in &preview.passage_ids {
        let (report, problems) = engramma_vault::purge_everywhere(cell, pid, reason, actor)
            .map_err(|e| match e {
                engramma_vault::VaultError::Cell(c) => CliError::from(c),
                other => CliError::internal(format!("purge passage {pid}: {other}")),
            })?;
        for problem in problems {
            eprintln!("engramma: {}", problem.reason);
        }
        for item in report.pending {
            if !pending.contains(&item) {
                pending.push(item);
            }
        }
    }

    let (doc_report, doc_problems) =
        engramma_vault::purge_everywhere(cell, &preview.doc_id, reason, actor).map_err(
            |e| match e {
                engramma_vault::VaultError::Cell(c) => CliError::from(c),
                other => CliError::internal(format!("purge document {}: {other}", preview.doc_id)),
            },
        )?;
    for problem in doc_problems {
        eprintln!("engramma: {}", problem.reason);
    }
    for item in doc_report.pending {
        if !pending.contains(&item) {
            pending.push(item);
        }
    }

    let _reservation = reserve_blobs(root)?;
    // Cross-cell blob GC: only delete blobs no living document in any cell cites.
    let referenced = referenced_blobs_across_root(root)?;
    let removed_blobs =
        blobs::collect_unreferenced(root, &referenced).map_err(blob_error_to_cli)?;
    let blob_removed = preview
        .blob_hash
        .as_ref()
        .is_some_and(|h| removed_blobs.contains(h));

    Ok(ForgetOutcome {
        forgotten: preview.doc_id.to_string(),
        title: preview.title.clone(),
        passages_forgotten: preview.passage_ids.len(),
        blob_hash: preview.blob_hash.clone(),
        blob_removed,
        removed_blobs,
        scrubbed: pending.is_empty(),
        pending,
    })
}

/// Format a byte count for human output (`512 B`, `12.4 KB`, `3.2 MB`).
#[must_use]
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

// Test binary only. Seed synthetic copies without exposing an import bypass
// in the CLI or changing the PDF reader. See scripts/ocr-lab.sh.
#[cfg(test)]
#[test]
#[ignore = "requires the isolated OCR lab manifest"]
fn seed_ocr_lab() {
    let home = std::env::current_dir().unwrap();
    assert!(
        home.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("lab.")
    );
    assert_eq!(home, Path::new(&std::env::var_os("HOME").unwrap()));
    let root = home.join("root");
    let cell = open_existing_docs_cell(&root, DEFAULT_DOCS_CELL).unwrap();
    type Pages = std::collections::BTreeMap<u32, Vec<(String, [f64; 4])>>;
    let manifest: std::collections::BTreeMap<String, Pages> =
        serde_json::from_slice(&fs::read("drafts.json").unwrap()).unwrap();
    for (title, pages) in manifest {
        assert!(title.starts_with("TSV-") && !title.contains('/'));
        let path = Path::new(&title);
        let doc = engramma_docs::read(path, MIME_PDF).unwrap();
        let blob = put_blob(&root, path).unwrap();
        assert!(
            cell.find_document_by_blob_hash(&blob.hash)
                .unwrap()
                .is_none()
        );
        let mut drafts = vec![];
        for page in 1..=doc.pages.unwrap() {
            let mut append = |text, mut anchor: Anchor, section| {
                anchor.order = drafts.len() as u32;
                drafts.push(PassageDraft {
                    text,
                    anchors: vec![anchor.clone()],
                    anchor,
                    section,
                });
            };
            // Keep native blocks on untouched pages and the partial digital
            // layer. The marginal footer is already in the rendered scan.
            if !pages.contains_key(&page)
                || doc.page_kinds[page as usize - 1] == engramma_docs::PageKind::Digital
            {
                for block in doc.blocks.iter().filter(|b| b.anchor.page == Some(page)) {
                    append(
                        block.text.clone(),
                        block.anchor.clone(),
                        block.section.clone(),
                    );
                }
            }
            if let Some(lines) = pages.get(&page) {
                for (index, (text, bbox)) in lines.iter().enumerate() {
                    append(
                        text.clone(),
                        Anchor {
                            page: Some(page),
                            bbox: Some(*bbox),
                            locator: if text.starts_with("| ") {
                                Some(format!("table:{page}-{index}"))
                            } else if text.contains(": ") {
                                Some(format!("field:{page}-{index}"))
                            } else {
                                None
                            },
                            order: 0,
                        },
                        None,
                    );
                }
            }
        }
        let notes = build_document_and_passages(
            engramma_core::id::new_ulid().unwrap(),
            &title,
            None,
            &title,
            "file",
            MIME_PDF,
            &blob,
            &doc,
            &drafts,
        )
        .unwrap();
        cell.put_notes(&notes, crate::USER_AT_CLI).unwrap();
    }
}
