// SPDX-License-Identifier: Apache-2.0

//! The whole memory in one file, out and in: the «Export» and «Import» of
//! the Settings ([`crate::transfer`] does the work).
//!
//! Out, in two steps: `POST …/export` writes the file in a private folder
//! of the root and says how big it is; `GET …/file` hands it over, once, and
//! it is gone from this computer's folder when the download ends. In, in two
//! steps too: `POST …/import` takes the file, checks every part of it and
//! says what it holds and what stands in the way, touching nothing; `POST
//! …/apply`, the person's word, puts it in its place.
//!
//! Every route is the person's ([`Class::Person`]): a tool never takes the
//! whole memory away, nor brings another in.

use std::io::{Read, Write};
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use axum::body::{Body, Bytes, HttpBody};
use axum::extract::{DefaultBodyLimit, State as AxumState};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use engramma_core::{Cell, CellKind};
use tokio::sync::mpsc;
use utoipa_axum::router::{OpenApiRouter, UtoipaMethodRouterExt};
use utoipa_axum::routes;

use crate::output::CliError;
use crate::transfer::{self, CellInfo, Export, Import, Place};

use super::session::{Person, PersonUpload};
use super::{
    A_WRITE_WITHOUT_GUARDS, ApiError, ApiErrorOut, Class, FOREIGN_HOST, INTERNAL, Json, NO_SESSION,
    State, blocking, ok,
};

/// What is waiting: a memory to download, a memory to put in its place. A
/// new one takes the place of the one before, whose files go away with it.
#[derive(Default)]
pub(in crate::serve) struct Desk {
    leaving: Option<(Export, String)>,
    arriving: Option<Import>,
}

pub(super) fn routes() -> OpenApiRouter<Arc<State>> {
    OpenApiRouter::new()
        .routes(routes!(transfer_export))
        .routes(routes!(transfer_file))
        // no ceiling of its own: a memory is as big as it is, and the free
        // space of the disk is asked as it arrives
        .routes(routes!(transfer_import).layer(DefaultBodyLimit::disable()))
        .routes(routes!(transfer_apply))
}

/// One memory of the file.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct TransferCellOut {
    name: String,
    /// `memory` or `documents`.
    #[schema(example = "memory")]
    kind: String,
    /// Its notes, or its documents.
    count: u64,
    /// On an import: `free` — it goes in —, `same` — already here —, or
    /// `taken`: this Engramma holds something else there. `null` otherwise.
    place: Option<&'static str>,
}

impl TransferCellOut {
    fn new(info: &CellInfo, place: Option<Place>) -> Self {
        Self {
            name: info.name.clone(),
            kind: info.kind.clone(),
            count: info.count,
            place: place.map(|place| match place {
                Place::Free => "free",
                Place::Same => "same",
                Place::Taken => "taken",
            }),
        }
    }
}

/// The empty object the two acts take.
#[derive(serde::Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
struct TransferBody {}

/// What `POST /transfer/export` answers.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct TransferExportOut {
    /// The name the download will have.
    #[schema(example = "engramma-2027-01-01.engramma")]
    file: String,
    bytes: u64,
    cells: Vec<TransferCellOut>,
    /// Original files the documents name and this computer does not have:
    /// they could not go in.
    missing_originals: usize,
}

/// What `POST /transfer/import` answers.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct TransferImportOut {
    /// When the file was made (RFC 3339).
    made_at: String,
    /// The computer it comes from.
    device: String,
    cells: Vec<TransferCellOut>,
    /// Whether `POST /transfer/apply` has something to do, and nothing in
    /// its way.
    ready: bool,
}

/// What `POST /transfer/apply` answers.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct TransferAppliedOut {
    /// The memories that went in.
    cells: Vec<TransferCellOut>,
}

/// A cell of this root, opened as this server has it — or `None`.
fn cell_here(state: &State, name: &str) -> Result<Option<Cell>, CliError> {
    if name == state.cell_name {
        return Ok(Some(state.cell.clone()));
    }
    let path = state.root.join("cells").join(format!("{name}.sqlite"));
    if !path.try_exists()? {
        return Ok(None);
    }
    // the handle the other routes hold, when they hold one
    if let Ok(cell) = state.open_served_cell(name) {
        return Ok(Some(cell));
    }
    crate::open_cell_armed(&path).map(Some)
}

/// The desk, or 409 while another transfer is at work on it.
fn desk(state: &State) -> Result<std::sync::MutexGuard<'_, Desk>, ApiError> {
    match state.transfer.try_lock() {
        Ok(desk) => Ok(desk),
        // what a thread that died left is files on their way out: no harm
        Err(std::sync::TryLockError::Poisoned(e)) => Ok(e.into_inner()),
        Err(std::sync::TryLockError::WouldBlock) => Err(ApiError::conflict(
            "another export or import is running: wait for it to end",
        )),
    }
}

#[utoipa::path(
    post,
    path = "/api/v1/transfer/export",
    operation_id = "transfer_export",
    summary = "Write the whole memory in one file",
    description = "Every cell of this root — notes, versions, queue, decisions — with the original files of its documents, in one file that `GET /transfer/file` hands over. The file is not encrypted. The key of this device, the permissions of the assistants, the shared devices and the configuration are not in it.",
    request_body = TransferBody,
    responses(
        (status = OK, description = "The file is ready.", body = TransferExportOut),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = A_WRITE_WITHOUT_GUARDS, body = ApiErrorOut),
        (status = BAD_REQUEST, description = "Not enough free space, or a memory that does not pass its integrity check.", body = ApiErrorOut),
        (status = CONFLICT, description = "Another export or import is running.", body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::Person.as_str(),
)]
async fn transfer_export(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    Json(_body): Json<TransferBody>,
) -> Result<Response, ApiError> {
    let out = blocking(move || {
        let mut desk = desk(&state)?;
        // the one before goes away first: its room may be needed
        desk.leaving = None;
        let now = time::OffsetDateTime::now_utc();
        let made_at = now
            .format(&time::format_description::well_known::Rfc3339)
            .map_err(|e| ApiError::engine(e.to_string()))?;
        let export = transfer::export(
            &state.root,
            (&state.cell_name, &state.cell),
            &state.label,
            made_at,
        )?;
        let file = format!("engramma-{}.engramma", now.date());
        let out = TransferExportOut {
            file: file.clone(),
            bytes: export.bytes,
            cells: export
                .cells
                .iter()
                .map(|cell| TransferCellOut::new(cell, None))
                .collect(),
            missing_originals: export.missing_originals,
        };
        desk.leaving = Some((export, file));
        Ok::<_, ApiError>(out)
    })
    .await?;
    ok(&out)
}

/// The bytes of a file, read on a thread of their own as the client takes
/// them: a memory is not held in RAM to be downloaded.
struct FileBody {
    chunks: mpsc::Receiver<std::io::Result<Bytes>>,
}

impl HttpBody for FileBody {
    type Data = Bytes;
    type Error = std::io::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<http_body::Frame<Bytes>, Self::Error>>> {
        self.chunks
            .poll_recv(cx)
            .map(|chunk| chunk.map(|chunk| chunk.map(http_body::Frame::data)))
    }
}

#[utoipa::path(
    get,
    path = "/api/v1/transfer/file",
    operation_id = "transfer_file",
    summary = "Download the file `POST /transfer/export` wrote, once",
    responses(
        (status = OK, description = "The file, as an attachment. It is taken away from this computer's folder when the download ends.", body = Vec<u8>, content_type = "application/octet-stream"),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = FOREIGN_HOST, body = ApiErrorOut),
        (status = NOT_FOUND, description = "No file is waiting: it was never made, or already downloaded.", body = ApiErrorOut),
        (status = CONFLICT, description = "Another export or import is running.", body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::Person.as_str(),
)]
async fn transfer_file(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
) -> Result<Response, ApiError> {
    let (export, name) = desk(&state)?
        .leaving
        .take()
        .ok_or_else(|| ApiError::not_found_with("no file is waiting: export the memory again"))?;
    let bytes = export.bytes;
    let (mut file, path) = export
        .into_parts()
        .map_err(|e| ApiError::engine(format!("read the exported file: {e}")))?;
    let (tx, chunks) = mpsc::channel(4);
    tokio::task::spawn_blocking(move || {
        // the file goes away with its name, at the end or when nobody reads
        let _path = path;
        loop {
            let mut buf = vec![0_u8; 256 * 1024];
            let chunk = match file.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    buf.truncate(n);
                    Ok(Bytes::from(buf))
                }
                Err(e) => Err(e),
            };
            let failed = chunk.is_err();
            if tx.blocking_send(chunk).is_err() || failed {
                break;
            }
        }
    });
    let mut response = (StatusCode::OK, Body::new(FileBody { chunks })).into_response();
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/octet-stream"),
    );
    headers.insert(header::CONTENT_LENGTH, HeaderValue::from(bytes));
    if let Ok(value) = HeaderValue::from_str(&format!("attachment; filename=\"{name}\"")) {
        headers.insert(header::CONTENT_DISPOSITION, value);
    }
    Ok(response)
}

/// The body of an upload in a private file of the root's own drive, where
/// the memory will have to fit anyway.
async fn received(state: &Arc<State>, mut body: Body) -> Result<tempfile::NamedTempFile, ApiError> {
    let (tx, mut rx) = mpsc::channel::<Bytes>(4);
    let root = state.root.clone();
    let writer = tokio::task::spawn_blocking(move || -> Result<_, ApiError> {
        let mut file = tempfile::Builder::new()
            .prefix("upload-")
            .tempfile_in(transfer::desk(&root)?)
            .map_err(CliError::from)?;
        let mut unchecked = 0;
        transfer::check_room(&root, 0)?;
        while let Some(chunk) = rx.blocking_recv() {
            unchecked += chunk.len();
            if unchecked > 32 * 1024 * 1024 {
                transfer::check_room(&root, 0)?;
                unchecked = 0;
            }
            file.write_all(&chunk).map_err(CliError::from)?;
        }
        file.flush().map_err(CliError::from)?;
        Ok(file)
    });
    while let Some(frame) = std::future::poll_fn(|cx| Pin::new(&mut body).poll_frame(cx)).await {
        let frame = frame.map_err(|e| ApiError::bad_request(format!("read upload body: {e}")))?;
        if let Ok(chunk) = frame.into_data()
            && tx.send(chunk).await.is_err()
        {
            // the writer stopped: its own words say why
            break;
        }
    }
    drop(tx);
    writer
        .await
        .map_err(|_| ApiError::engine("the upload could not be written"))?
}

#[utoipa::path(
    post,
    path = "/api/v1/transfer/import",
    operation_id = "transfer_import",
    summary = "Read and check a file made by the export, touching nothing",
    description = "Takes the file as raw bytes. Every part is checked against its digest and every memory passes its whole audit; the answer says what the file holds and where each memory would go. Nothing changes until `POST /transfer/apply`.",
    request_body(content = Vec<u8>, content_type = "application/octet-stream", description = "The file, as `GET /transfer/file` gave it."),
    responses(
        (status = OK, description = "What the file holds, and whether it can go in.", body = TransferImportOut),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = A_WRITE_WITHOUT_GUARDS, body = ApiErrorOut),
        (status = BAD_REQUEST, description = "Not a file of ours, a damaged one, one of a newer Engramma, or not enough free space.", body = ApiErrorOut),
        (status = CONFLICT, description = "Another export or import is running.", body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::Person.as_str(),
)]
async fn transfer_import(
    AxumState(state): AxumState<Arc<State>>,
    _person: PersonUpload,
    body: Body,
) -> Result<Response, ApiError> {
    let file = received(&state, body).await?;
    let out = blocking(move || {
        let mut desk = desk(&state)?;
        desk.arriving = None;
        let import = transfer::inspect(&state.root, file.path(), &state.cell_name, &|name| {
            cell_here(&state, name)
        })?;
        let out = TransferImportOut {
            made_at: import.made_at.clone(),
            device: import.device.clone(),
            cells: import
                .cells
                .iter()
                .map(|(cell, place)| TransferCellOut::new(cell, Some(*place)))
                .collect(),
            ready: import.ready(),
        };
        // what cannot go in does not stay on the disk
        desk.arriving = import.ready().then_some(import);
        Ok::<_, ApiError>(out)
    })
    .await?;
    ok(&out)
}

#[utoipa::path(
    post,
    path = "/api/v1/transfer/apply",
    operation_id = "transfer_apply",
    summary = "Put the memory `POST /transfer/import` checked in its place",
    description = "Each memory is created, or takes the place of one nobody wrote in. When one of them is not empty any more nothing is imported. The permissions of this Engramma stay as they are.",
    request_body = TransferBody,
    responses(
        (status = OK, description = "The memories that went in.", body = TransferAppliedOut),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = A_WRITE_WITHOUT_GUARDS, body = ApiErrorOut),
        (status = NOT_FOUND, description = "No file is waiting.", body = ApiErrorOut),
        (status = BAD_REQUEST, description = "A memory here is not empty.", body = ApiErrorOut),
        (status = CONFLICT, description = "Another export or import is running.", body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::Person.as_str(),
)]
async fn transfer_apply(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    Json(_body): Json<TransferBody>,
) -> Result<Response, ApiError> {
    let worker = Arc::clone(&state);
    let (out, documents) = blocking(move || {
        let state = worker;
        let mut desk = desk(&state)?;
        let import = desk
            .arriving
            .as_ref()
            .ok_or_else(|| ApiError::not_found_with("no file is waiting: choose it again"))?;
        // a failure leaves it waiting: it can be tried again
        let done = import.apply(&state.root, &|name| cell_here(&state, name))?;
        desk.arriving = None;
        let mut documents = Vec::new();
        for info in done
            .iter()
            .filter(|c| c.name != state.cell_name && c.kind == CellKind::Documents.as_str())
        {
            if let Some(cell) = cell_here(&state, &info.name)? {
                documents.push((info.name.clone(), cell));
            }
        }
        let out = TransferAppliedOut {
            cells: done
                .iter()
                .map(|cell| TransferCellOut::new(cell, None))
                .collect(),
        };
        Ok::<_, ApiError>((out, documents))
    })
    .await?;
    // vectors made by another model than this computer's are made again
    for (name, cell) in documents {
        state.embed.schedule_cell(name, cell);
    }
    state.embed.schedule();
    ok(&out)
}
