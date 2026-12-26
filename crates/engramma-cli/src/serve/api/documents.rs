// SPDX-License-Identifier: Apache-2.0

//! Stage 4.1: document routes of `engramma serve` — listing, uploading (raw
//! file bytes or URL snapshot), inspecting with ordered passages, serving the
//! sandboxed original bytes, and forgetting (purge + cross-cell blob GC).
//!
//! Every route here is `Class::Person` (no tool access in this stage) and
//! reuses [`crate::docs::ingest`] directly — never parsing user files in the
//! server process (`read_isolated` spawns the isolated reader child).
//!
//! Only `POST /api/v1/cells/{cell}/documents` carries the 200 MiB body limit
//! (matching [`engramma_docs::DEFAULT_MAX_FILE_BYTES`]); every other route of
//! the server keeps Axum's default 2 MiB limit.

use std::io::Write;
use std::path::Path;
use std::pin::Pin;
use std::sync::Arc;

use axum::body::{Body, Bytes, HttpBody};
use axum::extract::{DefaultBodyLimit, State as AxumState};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use engramma_core::blobs::blob_path;
use engramma_core::docs::{
    AnchorMeta, AnchorPoint, correct_passage_with, parse_blob_meta, rename_document, round_bbox,
    short_mime_label,
};
use engramma_core::format::NoteType;
use engramma_core::{Cell, CellError, CellKind, Status};
use engramma_docs::DEFAULT_MAX_FILE_BYTES;
use ulid::Ulid;
use utoipa_axum::router::{OpenApiRouter, UtoipaMethodRouterExt};
use utoipa_axum::routes;

use crate::docs::ReadLimits;
use crate::docs::ingest::{
    self, AddOutcome, DEFAULT_DOCS_CELL, DocumentDetail, DocumentSummary, DownloadGuard,
    ForgetOutcome, PassageView,
};
use crate::folders::{FolderBody, FolderLinkOut, FolderOut, FolderVersionOut};

use super::session::{self, APP_ACTOR, Person, PersonUpload};
use super::{
    A_WRITE_WITHOUT_GUARDS, ANOTHER_CELL, ApiError, ApiErrorOut, Class, FOREIGN_HOST, INTERNAL,
    Json, NO_SESSION, NoteOut, Params, State, THE_CELL, TheCell, blocking, ok,
};

/// Header carrying the original filename on `application/octet-stream` uploads.
const FILENAME_HEADER: &str = "x-engramma-filename";

/// Cap JSON request bodies on document routes (URL payload / forget reason).
const MAX_JSON_BODY_BYTES: usize = 64 * 1024;

/// Default purge reason when `DELETE /documents/{id}` omits one.
const DEFAULT_FORGET_REASON: &str = "forgotten via app";

/// The 200 MiB upload limit as `usize` for Axum's per-route `DefaultBodyLimit`.
const MAX_UPLOAD_BODY_LIMIT: usize = DEFAULT_MAX_FILE_BYTES as usize;

/// Routes only, each where its `#[utoipa::path]` says: [`super::v1`] merges
/// them. Only `/api/v1/cells/{cell}/documents` carries the 200 MiB limit.
pub(super) fn routes() -> OpenApiRouter<Arc<State>> {
    OpenApiRouter::new()
        .routes(
            routes!(documents, document_add).layer(DefaultBodyLimit::max(MAX_UPLOAD_BODY_LIMIT)),
        )
        .routes(routes!(document_folder))
        .routes(routes!(document, document_rename, document_forget))
        .routes(routes!(document_original))
        .routes(routes!(document_reprocess))
        .routes(routes!(ocr_preview, ocr_accept))
        .routes(routes!(ocr_manage))
        .routes(routes!(ocr_asset))
        .routes(routes!(passage_correct))
        .routes(routes!(page_correct).layer(DefaultBodyLimit::max(2 * 1024 * 1024)))
}

// ---------------------------------------------------------------------------
// OpenAPI output and input shapes
// ---------------------------------------------------------------------------

/// One document row in `GET /api/v1/cells/{cell}/documents` and inside
/// `GET /api/v1/cells/{cell}/documents/{id}`.
#[derive(serde::Serialize, utoipa::ToSchema)]
pub(super) struct DocumentSummaryOut {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub match_passage: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub match_excerpt: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub match_page: Option<u32>,
    pub id: String,
    pub title: String,
    /// Full extracted title when the original title exceeded 120 characters and
    /// was shortened on ingest; `null` when unchanged.
    pub full_title: Option<String>,
    pub source: String,
    pub mime: String,
    /// Short format label: `pdf`, `docx`, `pptx`, `xlsx`, `html`, `txt`, `md`, `csv`, or `file`.
    pub kind: &'static str,
    pub hash: String,
    pub size: u64,
    pub pages: Option<u32>,
    pub passages: usize,
    pub created_at: String,
    pub reader: String,
    /// `"file"` or `"url"`.
    pub added_from: String,
    /// 1-based page numbers without a text layer.
    pub pages_without_text: Vec<u32>,
    /// Original PDF pages in order (digital, scan, marginal, blank, graphic). Empty if unavailable.
    #[schema(value_type = Vec<String>)]
    pub page_kinds: Vec<engramma_docs::PageKind>,
    /// Whether the original blob is stored on this device.
    pub original_present: bool,
}

impl From<DocumentSummary> for DocumentSummaryOut {
    fn from(d: DocumentSummary) -> Self {
        Self {
            match_passage: None,
            match_excerpt: None,
            match_page: None,
            id: d.id,
            title: d.title,
            full_title: d.full_title,
            source: d.source,
            mime: d.mime,
            kind: d.kind,
            hash: d.hash,
            size: d.size,
            pages: d.pages,
            passages: d.passages,
            created_at: d.created_at,
            reader: d.reader,
            added_from: d.added_from,
            pages_without_text: d.pages_without_text,
            page_kinds: d.page_kinds,
            original_present: d.original_present,
        }
    }
}

/// What `GET /api/v1/cells/{cell}/documents` answers.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct DocumentsOut {
    cell: String,
    documents: Vec<DocumentSummaryOut>,
    folder_picker: bool,
    folders: Vec<FolderLinkOut>,
    versions: Vec<FolderVersionOut>,
}

/// JSON request body for adding a web page snapshot via
/// `POST /api/v1/cells/{cell}/documents`.
#[derive(serde::Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct AddDocumentUrlBody {
    /// An `http://` or `https://` URL to snapshot and ingest.
    #[schema(example = "https://example.invalid/handbook")]
    pub url: String,
}

/// What `POST /api/v1/cells/{cell}/documents` answers.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct DocumentAddedOut {
    cell: String,
    created_cell: bool,
    id: String,
    title: String,
    /// Full extracted title when shortened on ingest; `null` when unchanged.
    full_title: Option<String>,
    source: String,
    mime: String,
    kind: &'static str,
    hash: String,
    size: u64,
    pages: Option<u32>,
    passages: usize,
    pages_without_text: Vec<u32>,
    /// Original PDF pages in order (digital, scan, marginal, blank, graphic). Empty if unavailable.
    #[schema(value_type = Vec<String>)]
    page_kinds: Vec<engramma_docs::PageKind>,
    reader: String,
    added_from: String,
    duplicate: bool,
}

impl DocumentAddedOut {
    fn from_outcome(cell: String, created_cell: bool, o: AddOutcome) -> Self {
        let kind = short_mime_label(&o.mime);
        Self {
            cell,
            created_cell,
            id: o.id,
            title: o.title,
            full_title: o.full_title,
            source: o.source,
            mime: o.mime,
            kind,
            hash: o.hash,
            size: o.size,
            pages: o.pages,
            passages: o.passages,
            pages_without_text: o.pages_without_text,
            page_kinds: o.page_kinds,
            reader: o.reader,
            added_from: o.added_from,
            duplicate: o.duplicate,
        }
    }
}

/// One anchor location of a passage.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct AnchorPointOut {
    page: Option<u32>,
    bbox: Option<[f64; 4]>,
    locator: Option<String>,
    order: u32,
}

impl From<AnchorPoint> for AnchorPointOut {
    fn from(a: AnchorPoint) -> Self {
        Self {
            page: a.page,
            bbox: a.bbox.map(round_bbox),
            locator: a.locator,
            order: a.order,
        }
    }
}

/// Primary anchor plus any extra anchors (e.g. cross-page paragraph).
#[derive(serde::Serialize, utoipa::ToSchema)]
struct AnchorMetaOut {
    primary: AnchorPointOut,
    extra: Vec<AnchorPointOut>,
}

impl From<AnchorMeta> for AnchorMetaOut {
    fn from(a: AnchorMeta) -> Self {
        Self {
            primary: AnchorPointOut::from(a.primary),
            extra: a.extra.into_iter().map(AnchorPointOut::from).collect(),
        }
    }
}

/// One passage in reading order inside `DocumentDetailOut`.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct PassageOut {
    id: String,
    order: u32,
    section: Option<String>,
    anchor: Option<AnchorMetaOut>,
    text: String,
    /// Whether a person corrected this passage's text (`x-corrected: true`).
    corrected: bool,
    /// Whether the passage has earlier versions a restore can bring back.
    has_history: bool,
}

impl From<PassageView> for PassageOut {
    fn from(p: PassageView) -> Self {
        Self {
            id: p.id,
            order: p.order,
            section: p.section,
            anchor: p.anchor.map(AnchorMetaOut::from),
            text: p.text,
            corrected: p.corrected,
            has_history: p.has_history,
        }
    }
}

/// JSON body of `PUT /api/v1/cells/{cell}/documents/{id}/passages/{pid}`.
#[derive(serde::Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct CorrectPassageBody {
    /// Corrected Markdown text of the passage (without `## Relations`).
    #[schema(example = "The agreement takes effect on 27 April 2018.")]
    pub body: String,
}

/// What `PUT /api/v1/cells/{cell}/documents/{id}/passages/{pid}` answers.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct PassageCorrectedOut {
    /// `true` when the submitted text matched the current passage text (no new version written).
    unchanged: bool,
    /// Updated (or current) passage in viewer shape.
    passage: PassageOut,
    /// Full underlying passage note.
    note: NoteOut,
}

/// JSON body of `PATCH /api/v1/cells/{cell}/documents/{id}`.
#[derive(serde::Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct RenameDocumentBody {
    /// New display title of the document (single line, non-empty).
    #[schema(example = "Orion Charter")]
    pub title: String,
}

/// What `PATCH /api/v1/cells/{cell}/documents/{id}` answers.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct DocumentRenamedOut {
    /// `true` when the submitted title matched the current title (no new version written).
    unchanged: bool,
    /// Updated (or current) document summary.
    document: DocumentSummaryOut,
    /// Full underlying document note.
    note: NoteOut,
}

#[derive(serde::Deserialize)]
struct DocIdPath {
    id: String,
}

#[derive(serde::Deserialize)]
struct PassagePath {
    id: String,
    pid: String,
}

/// What `GET /api/v1/cells/{cell}/documents/{id}` answers.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct DocumentDetailOut {
    cell: String,
    document: DocumentSummaryOut,
    summary: String,
    passages: Vec<PassageOut>,
    /// Whether another living document in any documents cell cites the same
    /// original blob (used by the Forget preview to show whether the file on
    /// disk will be deleted or kept).
    original_shared: bool,
}

impl DocumentDetailOut {
    fn from_detail(cell: String, detail: DocumentDetail, original_shared: bool) -> Self {
        Self {
            cell,
            document: DocumentSummaryOut::from(detail.document),
            summary: detail.summary,
            passages: detail.passages.into_iter().map(PassageOut::from).collect(),
            original_shared,
        }
    }
}

/// Optional JSON body of `DELETE /api/v1/cells/{cell}/documents/{id}`.
#[derive(Default, serde::Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct ForgetDocumentBody {
    /// Optional reason recorded on the purge tombstones.
    #[serde(default)]
    pub reason: Option<String>,
}

/// What `DELETE /api/v1/cells/{cell}/documents/{id}` answers.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct DocumentForgottenOut {
    forgotten: String,
    title: String,
    passages_forgotten: usize,
    blob_hash: Option<String>,
    blob_removed: bool,
    scrubbed: bool,
    pending: Vec<String>,
}

impl From<ForgetOutcome> for DocumentForgottenOut {
    fn from(o: ForgetOutcome) -> Self {
        Self {
            forgotten: o.forgotten,
            title: o.title,
            passages_forgotten: o.passages_forgotten,
            blob_hash: o.blob_hash,
            blob_removed: o.blob_removed,
            scrubbed: o.scrubbed,
            pending: o.pending,
        }
    }
}

#[derive(serde::Deserialize)]
struct CellPath {
    cell: String,
}

#[derive(serde::Deserialize)]
struct DocPath {
    cell: String,
    id: String,
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------

// Owner-only view. A retained copy is still readable directly but is no
// longer a project source unless another selected folder still supplies it.
fn project_sources(
    root: &Path,
    memory: &Cell,
    cell: &Cell,
    project: Option<&String>,
) -> Result<
    (
        Vec<engramma_core::cell::local_import::LocalVersion>,
        Vec<FolderLinkOut>,
    ),
    ApiError,
> {
    let mut versions = cell.local_versions().map_err(ApiError::from)?;
    #[cfg(unix)]
    let mut folders =
        crate::local_source::links(root, cell, Some(memory)).map_err(ApiError::bad_request)?;
    #[cfg(not(unix))]
    let mut folders: Vec<FolderLinkOut> = {
        let _ = root;
        vec![]
    };
    if let Some(project) = project {
        let missing = || ApiError::no_such("project source");
        let id = Ulid::from_string(project).map_err(|_| missing())?;
        let note = memory.get(&id).map_err(|_| missing())?;
        if memory.kind().map_err(ApiError::from)? != CellKind::Memory
            || note.status != Status::Active
            || note.note_type != NoteType::Project
        {
            return Err(missing());
        }
        folders.retain(|f| f.project_ids.contains(project));
        for folder in &mut folders {
            folder.project_ids.retain(|id| id == project);
        }
        let current: std::collections::HashMap<_, _> = folders
            .iter()
            .map(|f| (f.source.as_str(), f.generation.as_str()))
            .collect();
        versions.retain(|v| {
            v.latest
                && current.get(v.source.as_str()).is_some_and(|generation| {
                    engramma_mcp::local::item_key(generation, &v.label) == v.item
                })
        });
    }
    Ok((versions, folders))
}

fn check_project_source(
    root: &Path,
    memory: &Cell,
    cell: &Cell,
    project: Option<&String>,
    doc: &str,
) -> Result<(), ApiError> {
    if project.is_some()
        && !project_sources(root, memory, cell, project)?
            .0
            .iter()
            .any(|v| v.document == doc)
    {
        return Err(ApiError::no_such("project source"));
    }
    Ok(())
}

// Keep one card per copy. Different passages are still available via MCP.
fn project_results(
    cell: &Cell,
    text: &str,
    docs: Vec<DocumentSummary>,
) -> Result<Vec<DocumentSummaryOut>, ApiError> {
    let ids: Vec<_> = docs.iter().map(|d| d.id.as_str()).collect();
    let hits = cell
        .search_project_text(text, &ids)
        .map_err(|e| ApiError::bad_request(e.to_string()))?;
    let mut available: std::collections::HashMap<_, _> =
        docs.into_iter().map(|d| (d.id.clone(), d)).collect();
    let mut results = Vec::new();
    for hit in hits {
        let note = hit.note;
        let id = match note.note_type {
            NoteType::Document => note.id,
            NoteType::Passage => {
                let Some(id) = engramma_core::docs::parse_document_id(&note) else {
                    continue;
                };
                id
            }
            _ => continue,
        };
        let Some(doc) = available.remove(&id.to_string()) else {
            continue;
        };
        let mut row = DocumentSummaryOut::from(doc);
        if note.note_type == NoteType::Passage {
            row.match_passage = Some(note.id.to_string());
            row.match_page =
                engramma_core::docs::parse_anchor_meta(&note).and_then(|a| a.primary.page);
            let text = engramma_core::docs::strip_relations_section(&note.body);
            let mut chars = text.trim().trim_start_matches('#').trim().chars();
            let mut excerpt: String = chars.by_ref().take(220).collect();
            if chars.next().is_some() {
                excerpt.push('…');
            }
            row.match_excerpt = Some(excerpt);
        }
        results.push(row);
    }
    Ok(results)
}

/// `GET /api/v1/cells/{cell}/documents`: list all living documents in a
/// documents cell, newest first.
#[utoipa::path(
    get,
    path = "/api/v1/cells/{cell}/documents",
    operation_id = "documents",
    summary = "List the documents in a documents cell",
    description = "Returns all living documents in the documents cell, newest first, with page count, passage count, OCR-pending pages, and whether the original blob is on this device.",
    params(("cell" = String, Path, description = THE_CELL),
        ("project_id" = Option<String>, Query, description = "Require a current source of this active project in the primary memory."),
        ("q" = Option<String>, Query, description = "Search the current project sources. Requires project_id."),
    ),
    responses(
        (status = OK, description = "The documents in the cell.", body = DocumentsOut),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = FOREIGN_HOST, body = ApiErrorOut),
        (status = NOT_FOUND, description = ANOTHER_CELL, body = ApiErrorOut),
        (status = BAD_REQUEST, description = "The cell is a memory cell, not a documents cell.", body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::Person.as_str(),
)]
async fn documents(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    the_cell: TheCell,
    axum::extract::Query(query): axum::extract::Query<super::query::Args>,
) -> Result<Response, ApiError> {
    let memory = state.cell.clone();
    let root = state.root.clone();
    let cell_name = the_cell.name;
    let cell = the_cell.cell;
    let listed = blocking(move || -> Result<DocumentsOut, ApiError> {
        ingest::ensure_documents_kind(&cell, &cell_name).map_err(ApiError::from)?;
        let mut docs = ingest::list_documents(&root, &cell).map_err(ApiError::from)?;
        let project = query.get("project_id");
        let (versions, folders) = project_sources(&root, &memory, &cell, project)?;
        if project.is_some() {
            let ids: std::collections::HashSet<_> =
                versions.iter().map(|v| v.document.as_str()).collect();
            docs.retain(|d| ids.contains(d.id.as_str()));
        }
        let documents = if let Some(text) = query.get("q") {
            if project.is_none() || text.trim().is_empty() {
                return Err(ApiError::bad_request("project_id and nonempty q required"));
            }
            let results = project_results(&cell, text, docs)?;
            let (after, _) = project_sources(&root, &memory, &cell, project)?;
            if !versions
                .iter()
                .map(|v| (&v.source, &v.item, &v.document))
                .eq(after.iter().map(|v| (&v.source, &v.item, &v.document)))
            {
                return Err(ApiError::no_such("project source"));
            }
            results
        } else {
            docs.into_iter().map(DocumentSummaryOut::from).collect()
        };
        let versions = versions
            .into_iter()
            .map(|v| FolderVersionOut {
                item: v.item,
                folder: v.folder,
                source: v.source,
                label: v.label,
                created: v.created,
                document: v.document,
                latest: v.latest,
            })
            .collect();
        Ok(DocumentsOut {
            folder_picker: cfg!(target_os = "macos"),
            folders,
            versions,
            cell: cell_name,
            documents,
        })
    })
    .await?;
    ok(&listed)
}

/// `POST /api/v1/cells/{cell}/documents`: add a file (`application/octet-stream`
/// with `X-Engramma-Filename`) or a web page snapshot (`{"url": "..."}` in JSON).
///
/// Reuses `docs::ingest` (including `read_isolated` child reading) and schedules
/// background embedding via `serve::embed`. Only this route carries the 200 MiB
/// body limit.
#[utoipa::path(
    post,
    path = "/api/v1/cells/{cell}/documents",
    operation_id = "document_add",
    summary = "Add a document from raw file bytes or a URL",
    description = "Ingests either raw file bytes (`Content-Type: application/octet-stream` with `X-Engramma-Filename`) or a web page snapshot (`Content-Type: application/json` with `{\"url\": \"...\"}`). Parses strictly inside the isolated reader child process, commits document and passages in one atomic write signed `user@app`, and computes passage embeddings in the background. Creates the default `docs` documents cell on first use when absent.",
    params(
        ("cell" = String, Path, description = THE_CELL),
        ("X-Engramma-Filename" = Option<String>, Header, description = "Original filename for `application/octet-stream` uploads."),
    ),
    request_body(
        content(
            (AddDocumentUrlBody = "application/json"),
            (Vec<u8> = "application/octet-stream"),
        ),
        description = "Either `{\"url\": \"https://...\"}` as JSON or raw file bytes (up to 200 MiB) as `application/octet-stream`.",
    ),
    responses(
        (status = OK, description = "The ingested (or already present) document.", body = DocumentAddedOut),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = A_WRITE_WITHOUT_GUARDS, body = ApiErrorOut),
        (status = NOT_FOUND, description = ANOTHER_CELL, body = ApiErrorOut),
        (status = BAD_REQUEST, description = "Malformed body, unknown JSON field, missing filename, unsupported format, page limit exceeded, or a memory cell.", body = ApiErrorOut),
        (status = PAYLOAD_TOO_LARGE, description = "File upload exceeds the 200 MiB limit.", body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::Person.as_str(),
)]
async fn document_add(
    AxumState(state): AxumState<Arc<State>>,
    _person: PersonUpload,
    Params(path): Params<CellPath>,
    headers: HeaderMap,
    body: Body,
) -> Result<Response, ApiError> {
    let is_binary = session::is_octet_stream(session::text(&headers, "content-type"));
    if is_binary {
        add_from_binary(&state, path.cell, &headers, body).await
    } else {
        add_from_json_url(&state, path.cell, body).await
    }
}

async fn add_from_json_url(
    state: &Arc<State>,
    cell_name: String,
    body: Body,
) -> Result<Response, ApiError> {
    let bytes = axum::body::to_bytes(body, MAX_JSON_BODY_BYTES)
        .await
        .map_err(|_| {
            ApiError::payload_too_large(format!(
                "JSON body exceeds limit of {MAX_JSON_BODY_BYTES} bytes"
            ))
        })?;
    let payload: AddDocumentUrlBody =
        serde_json::from_slice(&bytes).map_err(|e| ApiError::bad_request(e.to_string()))?;
    let url = payload.url.trim().to_string();
    if url.is_empty() || !ingest::is_url(&url) {
        return Err(ApiError::bad_request(
            "url must start with http:// or https://",
        ));
    }

    let state_bg = Arc::clone(state);
    let cell_for_embed = cell_name.clone();
    let (added, cell_handle) = blocking(move || -> Result<(DocumentAddedOut, Cell), ApiError> {
        let (cell, created_cell) = resolve_or_create_docs_cell(&state_bg, &cell_name)?;
        let tok = ingest::load_standalone_tokenizer(&state_bg.root);
        let count_tokens = |text: &str| -> usize {
            if let Some(ref t) = tok {
                t.count(text)
            } else {
                engramma_docs::estimate_tokens(text)
            }
        };
        let outcome = ingest::add_url(
            &state_bg.root,
            &cell,
            &url,
            ReadLimits::default(),
            &count_tokens,
            APP_ACTOR,
        )
        .map_err(ApiError::from)?;
        let out = DocumentAddedOut::from_outcome(cell_name, created_cell, outcome);
        Ok((out, cell))
    })
    .await?;

    if !added.duplicate {
        state.embed.schedule_cell(cell_for_embed, cell_handle);
    }
    ok(&added)
}

async fn add_from_binary(
    state: &Arc<State>,
    cell_name: String,
    headers: &HeaderMap,
    body: Body,
) -> Result<Response, ApiError> {
    let raw_name = session::text(headers, FILENAME_HEADER).ok_or_else(|| {
        ApiError::bad_request("X-Engramma-Filename header is required for file uploads")
    })?;
    let filename = sanitize_upload_filename(raw_name)?;

    if let Some(len) =
        session::text(headers, "content-length").and_then(|v| v.trim().parse::<u64>().ok())
        && len > DEFAULT_MAX_FILE_BYTES
    {
        return Err(ApiError::payload_too_large(format!(
            "file too large: {len} bytes exceeds limit of {DEFAULT_MAX_FILE_BYTES} bytes (200 MiB)"
        )));
    }

    // Validate the target cell before streaming potentially large bytes to disk.
    let state_check = Arc::clone(state);
    let name_check = cell_name.clone();
    blocking(move || check_docs_upload_target(&state_check, &name_check)).await?;

    let guard = stream_body_to_temp_file(body, DEFAULT_MAX_FILE_BYTES).await?;

    let state_bg = Arc::clone(state);
    let cell_for_embed = cell_name.clone();
    let (added, cell_handle) = blocking(move || -> Result<(DocumentAddedOut, Cell), ApiError> {
        let _guard = guard;
        let (cell, created_cell) = resolve_or_create_docs_cell(&state_bg, &cell_name)?;
        let tok = ingest::load_standalone_tokenizer(&state_bg.root);
        let count_tokens = |text: &str| -> usize {
            if let Some(ref t) = tok {
                t.count(text)
            } else {
                engramma_docs::estimate_tokens(text)
            }
        };
        let outcome = ingest::add_local_file(
            &state_bg.root,
            &cell,
            _guard.path(),
            Some(&filename),
            ReadLimits::default(),
            &count_tokens,
            APP_ACTOR,
        )
        .map_err(ApiError::from)?;
        let out = DocumentAddedOut::from_outcome(cell_name, created_cell, outcome);
        Ok((out, cell))
    })
    .await?;

    if !added.duplicate {
        state.embed.schedule_cell(cell_for_embed, cell_handle);
    }
    ok(&added)
}

/// Stream an HTTP body into a private temporary file on disk on a blocking
/// thread, aborting as soon as `max_bytes` is exceeded.
async fn stream_body_to_temp_file(
    mut body: Body,
    max_bytes: u64,
) -> Result<DownloadGuard, ApiError> {
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Bytes>(4);
    let writer = tokio::task::spawn_blocking(move || -> Result<DownloadGuard, ApiError> {
        let (guard, mut file) = DownloadGuard::create_unique().map_err(ApiError::from)?;
        while let Some(chunk) = rx.blocking_recv() {
            file.write_all(&chunk)
                .map_err(|e| ApiError::engine(format!("write upload temp file: {e}")))?;
        }
        file.flush()
            .map_err(|e| ApiError::engine(format!("flush upload temp file: {e}")))?;
        Ok(guard)
    });

    let mut total: u64 = 0;
    loop {
        let frame = std::future::poll_fn(|cx| Pin::new(&mut body).poll_frame(cx)).await;
        let Some(frame) = frame else {
            break;
        };
        let frame = frame.map_err(|e| ApiError::bad_request(format!("read upload body: {e}")))?;
        let Ok(chunk) = frame.into_data() else {
            continue;
        };
        if chunk.is_empty() {
            continue;
        }
        total = total.saturating_add(chunk.len() as u64);
        if total > max_bytes {
            drop(tx);
            let _ = writer.await;
            return Err(ApiError::payload_too_large(format!(
                "file too large: {total} bytes exceeds limit of {max_bytes} bytes (200 MiB)"
            )));
        }
        if tx.send(chunk).await.is_err() {
            break;
        }
    }
    drop(tx);
    writer
        .await
        .map_err(|_| ApiError::engine("upload writer task failed"))?
}

/// `GET /api/v1/cells/{cell}/documents/{id}`: a document with its ordered
/// passages and anchors.
#[utoipa::path(
    get,
    path = "/api/v1/cells/{cell}/documents/{id}",
    operation_id = "document",
    summary = "Read a document and its passages in reading order",
    params(
        ("cell" = String, Path, description = THE_CELL),
        ("id" = String, Path, description = "The document's id: whole ULID or a unique prefix/suffix."),
        ("project_id" = Option<String>, Query, description = "Require a current source of this active project in the primary memory."),
    ),
    responses(
        (status = OK, description = "The document and its passages.", body = DocumentDetailOut),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = FOREIGN_HOST, body = ApiErrorOut),
        (status = NOT_FOUND, description = "Another cell, or no such document.", body = ApiErrorOut),
        (status = BAD_REQUEST, description = "A memory cell, or the id is not a `document` note.", body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::Person.as_str(),
)]
async fn document(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    the_cell: TheCell,
    Params(path): Params<DocPath>,
    axum::extract::Query(query): axum::extract::Query<super::query::Args>,
) -> Result<Response, ApiError> {
    let memory = state.cell.clone();
    let root = state.root.clone();
    let cell_name = the_cell.name;
    let cell = the_cell.cell;
    let detail = blocking(move || -> Result<DocumentDetailOut, ApiError> {
        ingest::ensure_documents_kind(&cell, &cell_name).map_err(ApiError::from)?;
        let doc_id = resolve_doc_id(&cell, &path.id)?;
        let doc_id_str = doc_id.to_string();
        let detail = ingest::show_document(&root, &cell, &doc_id_str).map_err(ApiError::from)?;
        let original_shared = if detail.document.hash.is_empty() {
            false
        } else {
            ingest::is_blob_referenced_elsewhere(
                &root,
                &cell,
                &cell_name,
                &doc_id,
                &detail.document.hash,
            )
            .map_err(ApiError::from)?
        };
        check_project_source(&root, &memory, &cell, query.get("project_id"), &doc_id_str)?;
        Ok(DocumentDetailOut::from_detail(
            cell_name,
            detail,
            original_shared,
        ))
    })
    .await?;
    ok(&detail)
}

/// `GET /api/v1/cells/{cell}/documents/{id}/original`: stream the original
/// immutable blob with its canonical `Content-Type`, `X-Content-Type-Options:
/// nosniff`, and `Content-Security-Policy: sandbox`.
#[utoipa::path(
    get,
    path = "/api/v1/cells/{cell}/documents/{id}/original",
    operation_id = "document_original",
    summary = "Read the original file bytes of a document",
    description = "Returns the immutable original bytes stored in `<root>/blobs/<blake3>` with its canonical `Content-Type`, `Content-Security-Policy: sandbox`, and `X-Content-Type-Options: nosniff` so saved HTML can never execute scripts in the app's origin. Returns 404 (`original not on this device`) when the blob is absent locally.",
    params(
        ("cell" = String, Path, description = THE_CELL),
        ("id" = String, Path, description = "The document's id: whole ULID or a unique prefix/suffix."),
        ("project_id" = Option<String>, Query, description = "Require a current source of this active project in the primary memory."),
    ),
    responses(
        (status = OK, description = "The original document bytes.", body = Vec<u8>, content_type = "application/octet-stream"),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = FOREIGN_HOST, body = ApiErrorOut),
        (status = NOT_FOUND, description = "Another cell, no such document, or the original blob is not on this device.", body = ApiErrorOut),
        (status = BAD_REQUEST, description = "A memory cell, or the id is not a `document` note.", body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::Person.as_str(),
)]
async fn document_original(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    the_cell: TheCell,
    Params(path): Params<DocPath>,
    axum::extract::Query(query): axum::extract::Query<super::query::Args>,
) -> Result<Response, ApiError> {
    let memory = state.cell.clone();
    let root = state.root.clone();
    let cell_name = the_cell.name;
    let cell = the_cell.cell;
    let (bytes, mime, filename) =
        blocking(move || -> Result<(Vec<u8>, String, String), ApiError> {
            ingest::ensure_documents_kind(&cell, &cell_name).map_err(ApiError::from)?;
            let doc_id = resolve_doc_id(&cell, &path.id)?;
            let doc = cell.get(&doc_id).map_err(ApiError::from)?;
            if doc.note_type != NoteType::Document {
                return Err(ApiError::bad_request(format!(
                    "note {} is a `{}`, not a `document`",
                    doc.id,
                    doc.note_type.as_str()
                )));
            }
            let blob = parse_blob_meta(&doc)
                .ok_or_else(|| ApiError::not_found_with("original not on this device"))?;
            let path = blob_path(&root, &blob.hash);
            if !path.is_file() {
                return Err(ApiError::not_found_with("original not on this device"));
            }
            let bytes = std::fs::read(&path)
                .map_err(|e| ApiError::engine(format!("read original blob: {e}")))?;
            let download_name = download_filename(&doc.source, doc.display_title(), &blob.mime);
            check_project_source(
                &root,
                &memory,
                &cell,
                query.get("project_id"),
                &doc_id.to_string(),
            )?;
            Ok((bytes, blob.mime, download_name))
        })
        .await?;

    let content_type = HeaderValue::from_str(&mime)
        .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream"));
    let disposition = format!("inline; filename=\"{filename}\"");
    let mut response = (StatusCode::OK, Body::from(bytes)).into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, content_type);
    // Strict sandbox CSP: saved HTML cannot execute scripts or access the app's
    // origin even if opened directly in a tab. `serve::fence` preserves this.
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("sandbox"),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    if let Ok(val) = HeaderValue::from_str(&disposition) {
        headers.insert(header::CONTENT_DISPOSITION, val);
    }
    Ok(response)
}

/// `DELETE /api/v1/cells/{cell}/documents/{id}`: purge the document, all of
/// its passages, and collect the unreferenced blob (matching `engramma docs forget`).
#[utoipa::path(
    delete,
    path = "/api/v1/cells/{cell}/documents/{id}",
    operation_id = "document_forget",
    summary = "Forget a document, its passages, and its unreferenced original",
    description = "Purges the document note and every passage linked to it, then deletes the original blob if no other living document in any documents cell cites it. Signed `user@app`.",
    params(
        ("cell" = String, Path, description = THE_CELL),
        ("id" = String, Path, description = "The document's id: whole ULID or a unique prefix/suffix."),
    ),
    request_body(
        content = Option<ForgetDocumentBody>,
        description = "Optional JSON body with `reason`. Empty body or `{}` uses the default reason.",
    ),
    responses(
        (status = OK, description = "The document and its passages were forgotten.", body = DocumentForgottenOut),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = A_WRITE_WITHOUT_GUARDS, body = ApiErrorOut),
        (status = NOT_FOUND, description = "Another cell, or no such document.", body = ApiErrorOut),
        (status = BAD_REQUEST, description = "Unknown JSON field, malformed body, a memory cell, or the id is not a `document` note.", body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::Person.as_str(),
)]
async fn document_forget(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    Params(path): Params<DocPath>,
    body: Body,
) -> Result<Response, ApiError> {
    let bytes = axum::body::to_bytes(body, MAX_JSON_BODY_BYTES)
        .await
        .map_err(|_| {
            ApiError::payload_too_large(format!(
                "JSON body exceeds limit of {MAX_JSON_BODY_BYTES} bytes"
            ))
        })?;
    let payload: ForgetDocumentBody = if bytes.is_empty() {
        ForgetDocumentBody::default()
    } else {
        serde_json::from_slice(&bytes).map_err(|e| ApiError::bad_request(e.to_string()))?
    };
    let reason = payload
        .reason
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_FORGET_REASON)
        .to_string();

    let state_bg = Arc::clone(&state);
    let outcome = blocking(move || -> Result<DocumentForgottenOut, ApiError> {
        let cell = state_bg.open_served_cell(&path.cell)?;
        ingest::ensure_documents_kind(&cell, &path.cell).map_err(ApiError::from)?;
        let doc_id = resolve_doc_id(&cell, &path.id)?;
        let doc_id_str = doc_id.to_string();
        let preview = ingest::forget_preview(&state_bg.root, &cell, &path.cell, &doc_id_str)
            .map_err(ApiError::from)?;
        let outcome = ingest::forget_document(&state_bg.root, &cell, &preview, &reason, APP_ACTOR)
            .map_err(ApiError::from)?;
        Ok(DocumentForgottenOut::from(outcome))
    })
    .await?;
    ok(&outcome)
}

#[derive(serde::Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct ReprocessBody {}

#[utoipa::path(
    post, path="/api/v1/cells/{cell}/documents/{id}/reprocess", operation_id="document_reprocess",
    summary="Rebuild passages from the saved original without fetching a URL",
    params(("cell"=String,Path,description=THE_CELL),("id"=String,Path,description="Document id")),
    request_body = ReprocessBody,
    responses((status=OK,description="Reprocessed document",body=DocumentSummaryOut),
    (status=UNAUTHORIZED,description=NO_SESSION,body=ApiErrorOut),
    (status=FORBIDDEN,description=A_WRITE_WITHOUT_GUARDS,body=ApiErrorOut),
    (status=BAD_REQUEST,description="Unavailable original, corrected passages or invalid document",body=ApiErrorOut),
    (status=NOT_FOUND,description="Unknown document",body=ApiErrorOut),
    (status=INTERNAL_SERVER_ERROR,description=INTERNAL,body=ApiErrorOut)),tag=Class::Person.as_str()
)]
async fn document_reprocess(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    the_cell: TheCell,
    Params(path): Params<DocIdPath>,
    Json(_body): Json<ReprocessBody>,
) -> Result<Response, ApiError> {
    let root = state.root.clone();
    let cell = the_cell.cell.clone();
    let name = the_cell.name.clone();
    let out = blocking(move || -> Result<DocumentSummaryOut, ApiError> {
        ingest::ensure_documents_kind(&cell, &name).map_err(ApiError::from)?;
        let id = resolve_doc_id(&cell, &path.id)?;
        Ok(ingest::reprocess(&root, &cell, id, APP_ACTOR)
            .map_err(ApiError::from)?
            .into())
    })
    .await?;
    state.embed.schedule_cell(the_cell.name, the_cell.cell);
    ok(&out)
}

#[derive(serde::Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct PageEdit {
    id: String,
    original: String,
    body: String,
}

#[derive(serde::Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct PageCorrection {
    page: u32,
    edits: Vec<PageEdit>,
}

#[utoipa::path(
    put, path="/api/v1/cells/{cell}/documents/{id}/page", operation_id="page_correct",
    summary="Correct multiple passages on one PDF page atomically",
    params(("cell"=String,Path,description=THE_CELL),("id"=String,Path,description="Document id")),
    request_body=PageCorrection,
    responses((status=OK,description="Changed passages",body=[PassageOut]),
    (status=UNAUTHORIZED,description=NO_SESSION,body=ApiErrorOut),
    (status=FORBIDDEN,description=A_WRITE_WITHOUT_GUARDS,body=ApiErrorOut),
    (status=BAD_REQUEST,description="Invalid or stale page edits",body=ApiErrorOut),
    (status=NOT_FOUND,description="Unknown document",body=ApiErrorOut),
    (status=INTERNAL_SERVER_ERROR,description=INTERNAL,body=ApiErrorOut)),tag=Class::Person.as_str()
)]
async fn page_correct(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    the_cell: TheCell,
    Params(path): Params<DocIdPath>,
    Json(body): Json<PageCorrection>,
) -> Result<Response, ApiError> {
    let root = state.root.clone();
    let cell = the_cell.cell.clone();
    let out = blocking(move || -> Result<Vec<PassageOut>, ApiError> {
        let id = resolve_doc_id(&cell, &path.id)?;
        let edits = body
            .edits
            .into_iter()
            .map(|e| {
                Ok((
                    e.id.parse::<Ulid>()
                        .map_err(|_| ApiError::bad_request("invalid passage id"))?,
                    e.original,
                    e.body,
                ))
            })
            .collect::<Result<Vec<_>, ApiError>>()?;
        let tok = ingest::load_standalone_tokenizer(&root);
        let changed =
            engramma_core::docs::correct_page(&cell, id, body.page, &edits, APP_ACTOR, |s| {
                tok.as_ref()
                    .map_or_else(|| engramma_docs::estimate_tokens(s), |t| t.count(s))
            })
            .map_err(docs_write_error)?;
        Ok(changed
            .iter()
            .map(|n| ingest::passage_view_of(n, true).into())
            .collect())
    })
    .await?;
    if !out.is_empty() {
        state.embed.schedule_cell(the_cell.name, the_cell.cell);
    }
    ok(&out)
}

/// `PATCH /api/v1/cells/{cell}/documents/{id}`: rename a document's display
/// title while keeping `full_title` and the original blob intact.
#[utoipa::path(
    patch,
    path = "/api/v1/cells/{cell}/documents/{id}",
    operation_id = "document_rename",
    summary = "Rename a document's display title",
    description = "Writes a new version of the `document` note signed `user@app` with the new title, preserving `full_title` and every other field. Passage citations use the new title immediately. Returns `unchanged: true` without writing a new version when the title did not change.",
    params(
        ("cell" = String, Path, description = THE_CELL),
        ("id" = String, Path, description = "The document's id: whole ULID or a unique prefix/suffix."),
    ),
    request_body = RenameDocumentBody,
    responses(
        (status = OK, description = "The renamed (or unchanged) document.", body = DocumentRenamedOut),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = A_WRITE_WITHOUT_GUARDS, body = ApiErrorOut),
        (status = NOT_FOUND, description = "Another cell, or no such document.", body = ApiErrorOut),
        (status = BAD_REQUEST, description = "Unknown JSON field, empty/oversized title, a memory cell, or the id is not a `document` note.", body = ApiErrorOut),
        (status = CONFLICT, description = "`NOTE_PURGED`: the document was forgotten and cannot be renamed.", body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::Person.as_str(),
)]
async fn document_rename(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    the_cell: TheCell,
    Params(path): Params<DocIdPath>,
    Json(body): Json<RenameDocumentBody>,
) -> Result<Response, ApiError> {
    let root = state.root.clone();
    let cell_name = the_cell.name.clone();
    let cell_for_embed = the_cell.name;
    let cell_handle = the_cell.cell.clone();
    let cell = the_cell.cell;
    let out = blocking(move || -> Result<DocumentRenamedOut, ApiError> {
        ingest::ensure_documents_kind(&cell, &cell_name).map_err(ApiError::from)?;
        let doc_id = resolve_doc_id(&cell, &path.id)?;
        let outcome =
            rename_document(&cell, &doc_id, &body.title, APP_ACTOR).map_err(docs_write_error)?;
        let summary =
            ingest::document_summary_of(&root, &cell, &outcome.note).map_err(ApiError::from)?;
        Ok(DocumentRenamedOut {
            unchanged: outcome.unchanged,
            document: DocumentSummaryOut::from(summary),
            note: NoteOut::from(&outcome.note),
        })
    })
    .await?;
    if !out.unchanged {
        state.embed.schedule_cell(cell_for_embed, cell_handle);
    }
    ok(&out)
}

/// `PUT /api/v1/cells/{cell}/documents/{id}/passages/{pid}`: correct the
/// extracted text of a passage while keeping the original file, anchor,
/// section, and `part_of` relation identical.
#[utoipa::path(
    put,
    path = "/api/v1/cells/{cell}/documents/{id}/passages/{pid}",
    operation_id = "passage_correct",
    summary = "Correct the extracted text of a document passage",
    description = "Writes a new version of the `passage` note signed `user@app` with `x-corrected: true`, preserving its id, anchor (page, bbox, locator, order), section, `x-document`, and `part_of` relation, and schedules re-embedding in the background. The original blob never changes. Returns `unchanged: true` without writing a new version when the body did not change.",
    params(
        ("cell" = String, Path, description = THE_CELL),
        ("id" = String, Path, description = "The parent document's id: whole ULID or a unique prefix/suffix."),
        ("pid" = String, Path, description = "The passage's id: whole ULID or a unique prefix/suffix."),
    ),
    request_body = CorrectPassageBody,
    responses(
        (status = OK, description = "The corrected (or unchanged) passage.", body = PassageCorrectedOut),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = A_WRITE_WITHOUT_GUARDS, body = ApiErrorOut),
        (status = NOT_FOUND, description = "Another cell, no such document, or no such passage belonging to the document.", body = ApiErrorOut),
        (status = BAD_REQUEST, description = "Unknown JSON field, empty or oversized body, a memory cell, or the id is not a `document`/`passage` note.", body = ApiErrorOut),
        (status = CONFLICT, description = "`NOTE_PURGED`: the passage was forgotten and cannot be corrected.", body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::Person.as_str(),
)]
async fn passage_correct(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    the_cell: TheCell,
    Params(path): Params<PassagePath>,
    Json(body): Json<CorrectPassageBody>,
) -> Result<Response, ApiError> {
    let root = state.root.clone();
    let cell_name = the_cell.name.clone();
    let cell_for_embed = the_cell.name;
    let cell_handle = the_cell.cell.clone();
    let cell = the_cell.cell;
    let out = blocking(move || -> Result<PassageCorrectedOut, ApiError> {
        ingest::ensure_documents_kind(&cell, &cell_name).map_err(ApiError::from)?;
        let doc_id = resolve_doc_id(&cell, &path.id)?;
        let doc = cell.get(&doc_id).map_err(ApiError::from)?;
        if doc.note_type != NoteType::Document {
            return Err(ApiError::bad_request(format!(
                "note {} is a `{}`, not a `document`",
                doc.id,
                doc.note_type.as_str()
            )));
        }
        if doc.status == Status::Deleted {
            return Err(ApiError::not_found_with(format!(
                "document {} not found",
                doc.id
            )));
        }
        let passage_id = resolve_doc_id(&cell, &path.pid)?;
        let existing = cell.get(&passage_id).map_err(ApiError::from)?;
        if existing.note_type != NoteType::Passage {
            return Err(ApiError::bad_request(format!(
                "note {} is a `{}`, not a `passage`",
                existing.id,
                existing.note_type.as_str()
            )));
        }
        let parent = cell.parent_document_of(&existing).map_err(ApiError::from)?;
        if parent.as_ref().map(|d| d.id) != Some(doc_id) {
            return Err(ApiError::not_found_with(format!(
                "passage {} does not belong to document {}",
                existing.id, doc_id
            )));
        }

        let tok = ingest::load_standalone_tokenizer(&root);
        let count_tokens = |text: &str| -> usize {
            if let Some(ref t) = tok {
                t.count(text)
            } else {
                engramma_docs::estimate_tokens(text)
            }
        };
        let outcome = correct_passage_with(&cell, &passage_id, &body.body, APP_ACTOR, count_tokens)
            .map_err(docs_write_error)?;
        let has_history = !cell
            .history(&passage_id)
            .map_err(ApiError::from)?
            .is_empty();
        let view = ingest::passage_view_of(&outcome.note, has_history);
        Ok(PassageCorrectedOut {
            unchanged: outcome.unchanged,
            passage: PassageOut::from(view),
            note: NoteOut::from(&outcome.note),
        })
    })
    .await?;
    if !out.unchanged {
        state.embed.schedule_cell(cell_for_embed, cell_handle);
    }
    ok(&out)
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn docs_write_error(err: CellError) -> ApiError {
    match err {
        CellError::Invalid(msg) => ApiError::bad_request(msg),
        other => ApiError::from(other),
    }
}

fn resolve_doc_id(cell: &Cell, input: &str) -> Result<Ulid, ApiError> {
    cell.resolve_note_id(input)
        .map_err(|refusal| match refusal {
            CellError::Invalid(words) | CellError::NoteNotFound(words) => {
                ApiError::not_found_with(words)
            }
            other => ApiError::from(other),
        })
}

/// Pre-flight cell validation before streaming a binary upload to disk.
fn check_docs_upload_target(state: &State, cell_name: &str) -> Result<(), ApiError> {
    match state.open_served_cell(cell_name) {
        Ok(cell) => {
            ingest::ensure_documents_kind(&cell, cell_name).map_err(ApiError::from)?;
            Ok(())
        }
        Err(_) if cell_name == DEFAULT_DOCS_CELL => {
            let path = state.root.join("cells").join(format!("{cell_name}.sqlite"));
            if path.is_file() {
                // File exists on disk but `open_served_cell` refused it (e.g. a
                // memory cell named `docs`): keep it 404 like other memory cells.
                return Err(ApiError::no_such("cell"));
            }
            Ok(())
        }
        Err(e) => Err(e),
    }
}

/// Resolve an existing `Documents` cell or create the default `docs` cell on
/// first upload when absent (matching `engramma docs add`).
fn resolve_or_create_docs_cell(state: &State, cell_name: &str) -> Result<(Cell, bool), ApiError> {
    match state.open_served_cell(cell_name) {
        Ok(cell) => {
            ingest::ensure_documents_kind(&cell, cell_name).map_err(ApiError::from)?;
            Ok((cell, false))
        }
        Err(_) if cell_name == DEFAULT_DOCS_CELL => {
            let path = state.root.join("cells").join(format!("{cell_name}.sqlite"));
            if path.is_file() {
                return Err(ApiError::no_such("cell"));
            }
            let (cell, created) =
                ingest::open_or_create_docs_cell(&state.root, cell_name, APP_ACTOR)
                    .map_err(ApiError::from)?;
            if cell.kind().map_err(ApiError::from)? != CellKind::Documents {
                return Err(ApiError::no_such("cell"));
            }
            state.register_docs_cell(cell_name.to_string(), cell.clone());
            Ok((cell, created))
        }
        Err(e) => Err(e),
    }
}

/// Decode optional percent-encoding in `X-Engramma-Filename` and strip any
/// directory separators or control characters so only a clean basename stays.
fn sanitize_upload_filename(raw: &str) -> Result<String, ApiError> {
    let decoded = percent_decode_utf8(raw.trim());
    let cleaned: String = decoded
        .chars()
        .filter(|&c| !c.is_control() && c != '\0')
        .collect();
    // Strip both Unix and Windows path separators.
    let base = cleaned
        .rsplit(['/', '\\'])
        .next()
        .map(str::trim)
        .unwrap_or("");
    if base.is_empty() || base == "." || base == ".." {
        return Err(ApiError::bad_request(
            "X-Engramma-Filename must be a valid filename",
        ));
    }
    Ok(base.to_string())
}

fn percent_decode_utf8(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| input.to_string())
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Safe ASCII filename for `Content-Disposition: inline; filename="..."`.
fn download_filename(source: &str, title: &str, mime: &str) -> String {
    let raw = source
        .strip_prefix("file:")
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(title);
    let base = Path::new(raw)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("document");
    let mut safe: String = base
        .chars()
        .filter(|&c| !c.is_control())
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = safe.trim().trim_matches('.');
    if trimmed.is_empty() {
        safe = "document".to_string();
    } else {
        safe = trimmed.to_string();
    }
    let ext = match short_mime_label(mime) {
        "txt" => Some(".txt"),
        "md" if safe.to_ascii_lowercase().ends_with(".markdown") => None,
        "md" => Some(".md"),
        "csv" => Some(".csv"),
        "pdf" => Some(".pdf"),
        "docx" => Some(".docx"),
        "pptx" => Some(".pptx"),
        "xlsx" => Some(".xlsx"),
        "html" => Some(".html"),
        _ => None,
    };
    if let Some(ext) = ext
        && !safe.to_ascii_lowercase().ends_with(ext)
    {
        safe.push_str(ext);
    }
    safe
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upload_filename_is_sanitized_and_decoded() {
        assert_eq!(
            sanitize_upload_filename("Contratto Acme.pdf").unwrap(/* t */),
            "Contratto Acme.pdf"
        );
        assert_eq!(
            sanitize_upload_filename("Relazione%20%C3%A8.pdf").unwrap(/* t */),
            "Relazione è.pdf"
        );
        assert_eq!(
            sanitize_upload_filename("../../etc/report.docx").unwrap(/* t */),
            "report.docx"
        );
        assert_eq!(
            sanitize_upload_filename(r"C:\Users\claudio\deck.pptx").unwrap(/* t */),
            "deck.pptx"
        );
        assert!(sanitize_upload_filename("").is_err());
        assert!(sanitize_upload_filename("..").is_err());
        assert!(sanitize_upload_filename("/").is_err());
    }

    #[test]
    fn download_filename_strips_unsafe_header_chars_and_adds_ext() {
        assert_eq!(
            download_filename("file:Contratto \"Acme\"\r\n.pdf", "t", "application/pdf"),
            "Contratto _Acme_.pdf"
        );
        assert_eq!(
            download_filename("https://example.invalid/page", "Orion Guide", "text/html"),
            "Orion Guide.html"
        );
    }
}

#[derive(serde::Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
struct OcrRequest {
    #[serde(default)]
    table: Option<crate::docs::ocr::Structure>,
    /// Visible, rotated PDF page. Top-left origin, normalized x0,y0,x1,y1.
    #[serde(skip_serializing_if = "Option::is_none")]
    region: Option<[f64; 4]>,
    page: u32,
    hash: String,
}

#[derive(serde::Deserialize, serde::Serialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
struct OcrPage {
    #[serde(skip_serializing_if = "Option::is_none")]
    aligned_grid: Option<Vec<Vec<String>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    column_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    open_border: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    grid: Option<Vec<Vec<String>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    grid_source: Option<crate::docs::ocr::GridSource>,
    /// Visible, rotated PDF page. Top-left origin, normalized x0,y0,x1,y1.
    #[serde(skip_serializing_if = "Option::is_none")]
    region: Option<[f64; 4]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    browser: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    latin: Option<bool>,
    page: u32,
    hash: String,
    text: String,
}

#[utoipa::path(
    post, path="/api/v1/cells/{cell}/documents/{id}/ocr", operation_id="ocr_preview",
    summary="Recognize a scanned PDF page or selected PDF region locally without saving",
    params(("cell"=String,Path,description=THE_CELL),("id"=String,Path,description="Document id")),
    request_body = OcrRequest,
    responses((status=OK,description="Recognize a scanned PDF page or selected PDF region locally without saving",body=OcrPage),
    (status=UNAUTHORIZED,description=NO_SESSION,body=ApiErrorOut),
    (status=FORBIDDEN,description=A_WRITE_WITHOUT_GUARDS,body=ApiErrorOut),
    (status=BAD_REQUEST,description="Invalid page, unavailable engine or duplicate OCR",body=ApiErrorOut),
    (status=NOT_FOUND,description="Unknown document",body=ApiErrorOut),
    (status=INTERNAL_SERVER_ERROR,description=INTERNAL,body=ApiErrorOut)),tag=Class::Person.as_str()
)]
async fn ocr_preview(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    the_cell: TheCell,
    Params(path): Params<DocIdPath>,
    Json(body): Json<OcrRequest>,
) -> Result<Response, ApiError> {
    let root = state.root.clone();
    let cell = the_cell.cell.clone();
    let name = the_cell.name.clone();
    // A cancelled request can still be reaping its process group. Hold the
    // permit in the worker until cleanup, and allow a quick restart to wait.
    static SLOT: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let permit = tokio::time::timeout(std::time::Duration::from_secs(5), SLOT.lock())
        .await
        .map_err(|_| ApiError::bad_request("OCR busy"))?;
    let cancel = tokio_util::sync::CancellationToken::new();
    let _guard = cancel.clone().drop_guard();
    let out = blocking(move || -> Result<OcrPage, ApiError> {
        let _permit = permit;
        ingest::ensure_documents_kind(&cell, &name).map_err(ApiError::from)?;
        let id = resolve_doc_id(&cell, &path.id)?;
        let source = ingest::ocr_source(&root, &cell, id, body.page, &body.hash, body.region)?;
        let mode = components::selected(&root)?;
        let browser = mode == "browser";
        let latin = mode == "latin";
        if body.table.is_some() && (!latin || source.region.is_none()) {
            return Err(ApiError::bad_request(
                "Table recognition requires Latin and a selection",
            ));
        }
        if matches!(body.table, Some(crate::docs::ocr::Structure::Slanet))
            && components::structure_model(&components::directory(&root)?).is_none()
        {
            return Err(ApiError::bad_request(
                "Missing or damaged SLANet_plus. Check Settings → Local OCR.",
            ));
        }
        let text = if browser {
            String::new()
        } else {
            crate::docs::ocr::preview(
                &root,
                latin,
                body.table,
                &source.path,
                body.page,
                source.region,
                &cancel,
            )?
        };
        let (text, grid, grid_source, open_border, column_text, aligned_grid) =
            if body.table.is_some() {
                serde_json::from_str(&text)
                    .map_err(|_| ApiError::bad_request("Invalid table response"))?
            } else {
                (text, None, None, false, None, None)
            };
        Ok(OcrPage {
            aligned_grid,
            column_text,
            open_border: open_border.then_some(true),
            grid_source,
            grid,
            region: source.region,
            browser: browser.then_some(true),
            latin: latin.then_some(true),
            page: body.page,
            hash: body.hash,
            text,
        })
    })
    .await?;

    ok(&out)
}

#[utoipa::path(
    put, path="/api/v1/cells/{cell}/documents/{id}/ocr", operation_id="ocr_accept",
    summary="Index one reviewed OCR page without replacing native text",
    params(("cell"=String,Path,description=THE_CELL),("id"=String,Path,description="Document id")),
    request_body = OcrPage,
    responses((status=OK,description="Index one reviewed OCR page without replacing native text",body=DocumentSummaryOut),
    (status=UNAUTHORIZED,description=NO_SESSION,body=ApiErrorOut),
    (status=FORBIDDEN,description=A_WRITE_WITHOUT_GUARDS,body=ApiErrorOut),
    (status=BAD_REQUEST,description="Invalid page, unavailable engine or duplicate OCR",body=ApiErrorOut),
    (status=NOT_FOUND,description="Unknown document",body=ApiErrorOut),
    (status=INTERNAL_SERVER_ERROR,description=INTERNAL,body=ApiErrorOut)),tag=Class::Person.as_str()
)]
async fn ocr_accept(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    the_cell: TheCell,
    Params(path): Params<DocIdPath>,
    Json(body): Json<OcrPage>,
) -> Result<Response, ApiError> {
    if body.aligned_grid.is_some()
        || body.column_text.is_some()
        || body.open_border.is_some()
        || body.grid.is_some()
        || body.grid_source.is_some()
    {
        return Err(ApiError::bad_request(
            "Submit reviewed table text without the preview grid",
        ));
    }
    let root = state.root.clone();
    let cell = the_cell.cell.clone();
    let name = the_cell.name.clone();

    let out = blocking(move || -> Result<DocumentSummaryOut, ApiError> {
        ingest::ensure_documents_kind(&cell, &name).map_err(ApiError::from)?;
        let id = resolve_doc_id(&cell, &path.id)?;
        let source = ingest::ocr_source(&root, &cell, id, body.page, &body.hash, body.region)?;
        source.accept(&cell, &body.text, APP_ACTOR, body.latin.unwrap_or(false))?;
        Ok(ingest::document_summary_of(&root, &cell, &cell.get(&id)?)?.into())
    })
    .await?;
    state.embed.schedule_cell(the_cell.name, the_cell.cell);
    ok(&out)
}

use crate::docs::ocr::components::{self, OcrAction, OcrStatus};

#[derive(serde::Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
struct OcrSetup {
    action: OcrAction,
}

#[utoipa::path(post,path="/api/v1/ocr",operation_id="ocr_manage",
summary="Check or manage optional OCR components",request_body=OcrSetup,
responses((status=OK,description="Check or manage optional OCR components",body=OcrStatus),
(status=UNAUTHORIZED,description=NO_SESSION,body=ApiErrorOut),
(status=FORBIDDEN,description=A_WRITE_WITHOUT_GUARDS,body=ApiErrorOut),
(status=BAD_REQUEST,description="Component unavailable",body=ApiErrorOut),
(status=INTERNAL_SERVER_ERROR,description=INTERNAL,body=ApiErrorOut)),tag=Class::Person.as_str())]
async fn ocr_manage(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    Json(OcrSetup { action }): Json<OcrSetup>,
) -> Result<Response, ApiError> {
    ok(&blocking(move || components::manage(&state.root, action)).await?)
}
#[derive(serde::Deserialize)]
struct AssetPath {
    file: String,
}
#[utoipa::path(get,path="/api/v1/ocr/assets/{file}",operation_id="ocr_asset",
summary="Read a verified local Fast component",params(("file"=String,Path,description="Pinned worker or language file")),
responses((status=OK,description="Read a verified local Fast component",content((Vec<u8>="application/octet-stream"),(String="text/javascript"))),
(status=UNAUTHORIZED,description=NO_SESSION,body=ApiErrorOut),
(status=FORBIDDEN,description=FOREIGN_HOST,body=ApiErrorOut),
(status=BAD_REQUEST,description="Component unavailable",body=ApiErrorOut),
(status=INTERNAL_SERVER_ERROR,description=INTERNAL,body=ApiErrorOut)),tag=Class::Person.as_str())]
async fn ocr_asset(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    Params(path): Params<AssetPath>,
) -> Result<Response, ApiError> {
    let worker = path.file == "core.js";
    let mut data = blocking(move || components::asset(&state.root, &path.file)).await?;
    if worker {
        data.extend_from_slice(include_bytes!("fast-worker.js"));
        const WORKER_CSP: &str = concat!(
            "default-src 'none'; script-src 'wasm-unsafe-eval'; ",
            "frame-ancestors 'none'; base-uri 'none'"
        );
        let headers = [
            (header::CONTENT_TYPE, "text/javascript"),
            (header::CONTENT_SECURITY_POLICY, WORKER_CSP),
        ];
        return Ok((headers, data).into_response());
    }
    Ok(data.into_response())
}

#[utoipa::path(
    post,path="/api/v1/cells/{cell}/documents/folders",operation_id="document_folder",
    summary="Preview, import, refresh or unlink a local document folder",
    params(("cell"=String,Path,description=THE_CELL)),request_body=FolderBody,
    responses(
        (status=OK,description="Local folder result.",body=FolderOut),
        (status=UNAUTHORIZED,description=NO_SESSION,body=ApiErrorOut),
        (status=FORBIDDEN,description=A_WRITE_WITHOUT_GUARDS,body=ApiErrorOut),
        (status=NOT_FOUND,description=ANOTHER_CELL,body=ApiErrorOut),
        (status=BAD_REQUEST,description="Invalid folder or permission.",body=ApiErrorOut),
        (status=INTERNAL_SERVER_ERROR,description=INTERNAL,body=ApiErrorOut)
    ),tag=Class::Person.as_str()
)]
async fn document_folder(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    the_cell: TheCell,
    Json(body): Json<FolderBody>,
) -> Result<Response, ApiError> {
    #[cfg(unix)]
    {
        let root = state.root.clone();
        let name = the_cell.name.clone();
        let cell = the_cell.cell.clone();
        let memory = state.cell.clone();
        let out = blocking(move || {
            ingest::ensure_documents_kind(&cell, &name).map_err(ApiError::from)?;
            crate::local_source::folder(&root, &cell, &name, body, &memory)
                .map_err(ApiError::bad_request)
        })
        .await?;
        if out.stored > 0 {
            state.embed.schedule_cell(the_cell.name, the_cell.cell);
        }
        ok(&out)
    }
    #[cfg(not(unix))]
    {
        let _ = (state, the_cell, body);
        Err(ApiError::bad_request("unsupported".to_string()))
    }
}
