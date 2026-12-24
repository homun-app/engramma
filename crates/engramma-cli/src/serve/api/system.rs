// SPDX-License-Identifier: Apache-2.0

//! v0.7.1: the other sections of the app over the API — the devices, the
//! assistants, the settings (the policy of the cell, the reviewers), the
//! models and the updates.
//!
//! Every route is the person's ([`Person`]) and only reads, with one
//! exception. The readings are the CLI's own — `devices list` and `sync
//! status`, `connect --status`, `policy show`, `model list`, the update
//! check — through the functions the two share, so the app and the
//! terminal cannot drift; they go through [`blocking`], for the root and
//! this computer, or [`engine`], for the cell. **No route writes in a
//! client's files**: `GET /assistants` is `connect --status`, which
//! reads. And a root with no device list gets none from being looked at:
//! the list is looked for before the registry that would make it.
//!
//! The exception is the policy — `PUT /cells/{cell}/policy`, on THE cell
//! ([`TheCell`]), signed `user@app`: each field of the body on top of the
//! document, as `policy set` does, `null` taking a field away; with the
//! CLI's own warning when `write: auto` names a reviewer `reviewers.yaml`
//! has not.
//!
//! v0.7.1: what was a bare object in the document is typed, with the
//! structs the CLI prints its own JSON through ([`crate::DeviceOut`],
//! [`crate::SyncOut`], [`crate::PolicyDoc`], [`crate::ModelOut`]): the app
//! and the terminal read the same shapes, and cannot drift. The one place
//! the document is typed and the route is not is the body of the policy:
//! [`PolicyPutBody`] says what the body holds, and the route keeps
//! reading it by hand (`merged`), so that its refusals stay the CLI's.
//!
//! What is deliberately not shown: `GET /reviewers` lists the name and
//! the kind of each reviewer and nothing else of the file — never the
//! name of the variable that holds a key, never the arguments of a
//! command, never an address (the app lists the reviewers; it does not
//! edit them).
//!
//! v0.7.1: every handler carries its `#[utoipa::path]` and its class as
//! the tag of its operation — the policy is written by the person alone
//! ([`Class::Person`]); everything else is a read.

use std::path::Path;
use std::sync::Arc;

use axum::extract::State as AxumState;
use axum::response::Response;
use engramma_core::cell::policy::Policy;
use engramma_core::format::yaml::{self, YamlValue};
use engramma_core::review::{ReviewerKind, Reviewers};
use engramma_sync::serve::cell_name;
use engramma_sync::sharedcell::{SharedCell, unsent_events};
use serde_json::{Map, Value};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::update::{self, State as Update, Status, VERSION};
use crate::{
    AllowSupersedeOut, DeviceOut, ModelOut, POLICY_FIELDS, PolicyDoc, SyncOut, WriteOut,
    device_rows, held, model_rows, policy_doc, policy_json, policy_warning, sync_cell_row,
};

use super::session::{APP_ACTOR, Person};
use super::{
    A_WRITE_WITHOUT_GUARDS, ANOTHER_CELL, ApiError, ApiErrorOut, Class, FOREIGN_HOST, INTERNAL,
    Json, NO_SESSION, State, THE_CELL, TheCell, blocking, engine, ok,
};

// ---------------------------------------------------------------------------
// the routes
// ---------------------------------------------------------------------------

/// Routes only, each where its `#[utoipa::path]` says: [`super::v1`]
/// merges them. The policy is one path with two methods.
pub(super) fn routes() -> OpenApiRouter<Arc<State>> {
    OpenApiRouter::new()
        .routes(routes!(devices))
        .routes(routes!(assistants))
        .routes(routes!(reviewers))
        .routes(routes!(models))
        .routes(routes!(indexing))
        .routes(routes!(select_model))
        .routes(routes!(pull_model))
        .routes(routes!(verify_cell))
        .routes(routes!(updates))
        .routes(routes!(policy_show, policy_put))
}

// ---------------------------------------------------------------------------
// the devices
// ---------------------------------------------------------------------------

/// What `GET /devices` answers.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct DevicesOut {
    /// As `devices list --json` lists them: the name, the device, its
    /// transport.
    devices: Vec<DeviceOut>,
    /// The row `sync status --json` gives for the cell this server
    /// serves; `None` when the cell is not shared.
    sync: Option<SyncOut>,
}

/// `GET /devices`: the devices of the root, and how the served cell
/// stands in the sync. Nothing is born of the read: a root without a
/// device list has no devices and nothing shared.
#[utoipa::path(
    get,
    path = "/api/v1/devices",
    operation_id = "devices",
    summary = "The devices of the root, and how the served cell stands in the sync",
    description = "The devices as `devices list --json` lists them: each with its `name`, the short id of the `device` and of its `transport`. `sync` is the row `sync status --json` gives for the cell this server serves, `null` when it is not shared. Nothing is born of the read: a root without a device list has no devices.",
    responses(
        (status = OK, description = "The devices, and the sync.", body = DevicesOut),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = FOREIGN_HOST, body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::PersonOrTool.as_str(),
)]
async fn devices(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
) -> Result<Response, ApiError> {
    let root = state.root.clone();
    let cell = state.cell_name.clone();
    let devices = blocking(move || devices_of(&root, &cell)).await?;
    ok(&devices)
}

/// The reading of `devices list` and of `sync status`, for the served
/// cell — in the CLI's own functions. Opening the registry makes the
/// list: the file is looked for first, and a root without one answers
/// empty. (`SharedCell::all_of` and `unsent_events` open it too, so they
/// wait for the same look.)
fn devices_of(root: &Path, cell: &str) -> Result<DevicesOut, ApiError> {
    if !root.join("devices.db").is_file() {
        return Ok(DevicesOut {
            devices: Vec::new(),
            sync: None,
        });
    }
    let devices = device_rows(root).map_err(ApiError::from)?;
    let shared = SharedCell::all_of(root).map_err(internal)?;
    let unsent = unsent_events(root).map_err(internal)?;
    // each cell's name, read once: it is looked for again below
    let named: Vec<(&SharedCell, String)> = shared
        .iter()
        .map(|one| (one, cell_name(root, one.sync_id()).unwrap_or_default()))
        .collect();
    let mut waiting: Vec<(String, engramma_core::Waiting)> = Vec::new();
    for (one, name) in &named {
        waiting.extend(
            one.cell()
                .waiting()
                .map_err(ApiError::from)?
                .into_iter()
                .map(move |held| (name.clone(), held)),
        );
    }
    let sync = named
        .iter()
        .find(|(_, name)| name == cell)
        .map(|(one, _)| sync_cell_row(root, one, &unsent, &waiting));
    Ok(DevicesOut { devices, sync })
}

/// The words of a failure of the sync layer, as the server's.
fn internal(error: impl std::fmt::Display) -> ApiError {
    ApiError::engine(error.to_string())
}

// ---------------------------------------------------------------------------
// the assistants
// ---------------------------------------------------------------------------

/// What `GET /assistants` answers.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct AssistantsOut {
    /// One row per client on this computer, as `connect --status --json`
    /// writes it: who is connected, with which identity, who is found and
    /// not connected, and the command to copy — and `root`, which this
    /// route alone adds: whether the entry points at the root this server
    /// serves.
    clients: Vec<crate::connect::StatusRow>,
}

/// `GET /assistants`: this computer as `connect --status` reads it, for
/// the cell this server serves. It reads: no file of a client is written,
/// no CLI of theirs runs. v0.7.1: a row that holds an entry says whether
/// that entry points at the root this server serves — `root` is `served`
/// or `another` — for every entry of a computer can point at another
/// memory: the app counts, as connected to THIS memory, the clients whose
/// `root` is `served`.
#[utoipa::path(
    get,
    path = "/api/v1/assistants",
    operation_id = "assistants",
    summary = "The assistants on this computer, as `connect --status` reads them",
    description = "One row per client: who is connected, with which identity, who is found and not connected, and the command to copy. A client that holds an entry carries `root` too: `served` when the entry points at the root this server serves, `another` when it points elsewhere — an entry points at the root its `--root` names, else at the default one. It reads: no file of a client is written, no CLI of theirs runs.",
    responses(
        (status = OK, description = "The clients.", body = AssistantsOut),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = FOREIGN_HOST, body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::PersonOrTool.as_str(),
)]
async fn assistants(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
) -> Result<Response, ApiError> {
    let root = state.root.clone();
    let cells = vec![state.cell_name.clone()];
    let clients = blocking(move || {
        crate::connect::status_rows(&crate::connect::Machine::from_env(), &root, &cells)
    })
    .await?;
    ok(&AssistantsOut { clients })
}

// ---------------------------------------------------------------------------
// the policy
// ---------------------------------------------------------------------------

/// `GET /cells/{cell}/policy`: as `policy show --json` — whether a
/// document is set, and the six fields as the engine reads them.
#[utoipa::path(
    get,
    path = "/api/v1/cells/{cell}/policy",
    operation_id = "policy_show",
    summary = "The policy of the cell, as `policy show --json`",
    description = "Whether a document is set, and the six fields as the engine reads them — the defaults when nothing was ever set.",
    params(("cell" = String, Path, description = THE_CELL)),
    responses(
        (status = OK, description = "The policy.", body = PolicyShowOut),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = FOREIGN_HOST, body = ApiErrorOut),
        (status = NOT_FOUND, description = ANOTHER_CELL, body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::PersonOrTool.as_str(),
)]
async fn policy_show(_person: Person, the_cell: TheCell) -> Result<Response, ApiError> {
    let cell_name = the_cell.name;
    let (set, policy) = engine(&the_cell.cell, |cell| {
        let set = cell.policy()?.is_some();
        Ok::<_, ApiError>((set, cell.policy_of()?))
    })
    .await?;
    ok(&PolicyShowOut {
        cell: cell_name,
        set,
        policy: policy_json(&policy),
    })
}

/// What `GET /cells/{cell}/policy` answers.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct PolicyShowOut {
    /// The cell this document is for: the one the server serves.
    cell: String,
    /// Whether a document was ever written: `false` until then, and the
    /// fields are the defaults.
    set: bool,
    /// The six fields as the engine reads them: `write`, `reviewer`,
    /// `min_confidence`, `kinds`, `allow_supersede`, `max_auto_per_hour`.
    /// All of them are there, and `reviewer` is `null` when there is none.
    policy: PolicyDoc,
}

/// What `PUT /cells/{cell}/policy` answers.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct PolicyPutOut {
    /// The document as it stands now: the fields it holds, and only
    /// those — `policy set --json` prints the same.
    policy: PolicyDoc,
    /// Empty, or the CLI's sentence on a reviewer `reviewers.yaml` has not.
    warnings: Vec<String>,
}

// The document's type, and not the handler's: the route reads the body by
// hand (`merged`), so that an unknown field and an empty body are refused
// with the CLI's own words — never with the rejection a typed extractor
// answers. The tests of `openapi` tie the fields here to `POLICY_FIELDS`,
// the list `merged` refuses by. So nothing reads these fields at run time:
// the type is read by the tests, and written by the document.

/// The body of `PUT /cells/{cell}/policy`: the six fields of the policy.
/// Each is optional, and each may be `null`: `null` takes the field away.
#[allow(dead_code)]
#[derive(serde::Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
struct PolicyPutBody {
    /// Who may propose, and how far the machine may go on its own.
    #[serde(default, deserialize_with = "held")]
    #[schema(value_type = Option<WriteOut>)]
    write: Option<Option<WriteOut>>,
    /// The name of the reviewer `write: auto` decides through.
    #[serde(default, deserialize_with = "held")]
    reviewer: Option<Option<String>>,
    /// The reviewer's declared confidence under which a proposal goes to
    /// the person.
    #[serde(default, deserialize_with = "held")]
    min_confidence: Option<Option<f64>>,
    /// The note kinds the automatic path may accept; every kind when the
    /// list is empty.
    #[serde(default, deserialize_with = "held")]
    kinds: Option<Option<Vec<String>>>,
    /// Which notes an automatic supersede may close.
    #[serde(default, deserialize_with = "held")]
    #[schema(value_type = Option<AllowSupersedeOut>)]
    allow_supersede: Option<Option<AllowSupersedeOut>>,
    /// THE BREAKER: past this many automatic decisions in an hour, every
    /// proposal goes to the person.
    #[serde(default, deserialize_with = "held")]
    max_auto_per_hour: Option<Option<u32>>,
}

/// `PUT /cells/{cell}/policy`: the body is an object of policy fields;
/// each goes on top of the document, `null` takes one away (as `policy
/// set k=v` does, a field at a time). What the engine cannot read is
/// refused, 400 with its words, and nothing moves; what it reads is
/// written as an operation of the cell, signed `user@app`.
#[utoipa::path(
    put,
    path = "/api/v1/cells/{cell}/policy",
    operation_id = "policy_put",
    summary = "Change the policy of the cell",
    description = "The person's act, signed `user@app` — and the only way the policy changes from the app: never from MCP, never from a tool, never from a remote page. Each field of the body goes on top of the document, as `policy set` does; `null` takes a field away. What the engine cannot read is refused, 400 with its words, and nothing moves. The answer is the document as it stands now: the fields it holds, and only those.",
    params(("cell" = String, Path, description = THE_CELL)),
    request_body(
        content = PolicyPutBody,
        description = "An object of policy fields: at least one of `write`, `reviewer`, `min_confidence`, `kinds`, `allow_supersede`, `max_auto_per_hour` — the list `policy set` takes. A field the policy does not have is 400, with the CLI's own words.",
    ),
    responses(
        (status = OK, description = "The document as it stands now, with a warning for a reviewer `reviewers.yaml` has not.", body = PolicyPutOut),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = A_WRITE_WITHOUT_GUARDS, body = ApiErrorOut),
        (status = NOT_FOUND, description = ANOTHER_CELL, body = ApiErrorOut),
        (status = BAD_REQUEST, description = "A body with nothing in it; a field the policy does not have; a value the engine cannot read.", body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::Person.as_str(),
)]
async fn policy_put(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    the_cell: TheCell,
    Json(body): Json<Map<String, Value>>,
) -> Result<Response, ApiError> {
    let root = state.root.clone();
    let written = engine(&the_cell.cell, move |cell| {
        let current = cell.policy()?;
        let doc = merged(current, &body)?;
        // not stored unless the engine can read it back
        let parsed = Policy::parse(&doc).map_err(|e| ApiError::bad_request(e.to_string()))?;
        // the answer is the document typed — the one `policy set --json`
        // prints. The engine read it: this cannot fail on it
        let typed = policy_doc(&doc).map_err(ApiError::from)?;
        let warnings: Vec<String> = policy_warning(&root, &parsed).into_iter().collect();
        cell.set_policy(doc.clone(), APP_ACTOR)?;
        Ok::<_, ApiError>(PolicyPutOut {
            policy: typed,
            warnings,
        })
    })
    .await?;
    ok(&written)
}

// ---------------------------------------------------------------------------
// the reviewers
// ---------------------------------------------------------------------------

/// One reviewer, as the app lists it: a name and a kind — and nothing
/// else of its definition.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct ReviewerOut {
    name: String,
    /// `command` or `openai`.
    kind: &'static str,
}

/// What `GET /reviewers` answers.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct ReviewersOut {
    /// Whether `reviewers.yaml` is there.
    file: bool,
    reviewers: Vec<ReviewerOut>,
}

/// `GET /reviewers`: the reviewers the root configures, by name and kind.
/// A file the engine cannot read is refused, 400 with its words (they
/// name the file and the problem).
#[utoipa::path(
    get,
    path = "/api/v1/reviewers",
    operation_id = "reviewers",
    summary = "The reviewers the root configures, by name and kind",
    description = "Only the name and the kind of each reviewer (`command` or `openai`) — never the rest of the definition: no variable that holds a key, no arguments, no address.",
    responses(
        (status = OK, description = "The reviewers.", body = ReviewersOut),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = FOREIGN_HOST, body = ApiErrorOut),
        (status = BAD_REQUEST, description = "A `reviewers.yaml` the engine cannot read: its words.", body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::PersonOrTool.as_str(),
)]
async fn reviewers(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
) -> Result<Response, ApiError> {
    let root = state.root.clone();
    let listed = blocking(move || reviewers_of(&root)).await?;
    ok(&listed)
}

/// The reading of `reviewers.yaml`, for the app. The engine's
/// [`Reviewers`] answers a reviewer by name but lists none, and the
/// engine is not this task's to touch: so the engine reads the text
/// first — its word on the file is the law — and the names are then read
/// out of the SAME text with the engine's own parser of it. Nothing can
/// differ between the two readings. The clean road is an accessor of the
/// engine that lists its reviewers: the day it has one, this reads it.
fn reviewers_of(root: &Path) -> Result<ReviewersOut, ApiError> {
    let file = root.join("reviewers.yaml");
    let text = match std::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            // there is no file: there simply are no reviewers
            return Ok(ReviewersOut {
                file: false,
                reviewers: Vec::new(),
            });
        }
        Err(e) => return Err(internal(format!("{} cannot be read: {e}", file.display()))),
    };
    let read = Reviewers::from_yaml_str(&text).map_err(|e| ApiError::bad_request(e.to_string()))?;
    let top = yaml::parse_mapping(&text).map_err(|e| ApiError::bad_request(e.to_string()))?;
    let mut reviewers = Vec::new();
    for (key, value) in top {
        if key != "reviewers" {
            continue;
        }
        let YamlValue::Map(defs) = value else {
            continue;
        };
        for (name, _) in defs {
            let Some(def) = read.get(&name) else {
                continue;
            };
            reviewers.push(ReviewerOut {
                name: def.name.clone(),
                kind: match def.kind {
                    ReviewerKind::Command { .. } => "command",
                    ReviewerKind::Openai { .. } => "openai",
                },
            });
        }
    }
    Ok(ReviewersOut {
        file: true,
        reviewers,
    })
}

// ---------------------------------------------------------------------------
// the models
// ---------------------------------------------------------------------------

#[derive(serde::Serialize, utoipa::ToSchema)]
struct WaitingContent {
    title: String,
    modified: bool,
}
#[derive(serde::Serialize, utoipa::ToSchema)]
struct CellIndex {
    name: String,
    total: usize,
    missing: usize,
    pending: Vec<WaitingContent>,
    active: bool,
    failed: bool,
}
#[derive(serde::Serialize, utoipa::ToSchema)]
struct IndexingOut {
    model: Option<String>,
    cells: Vec<CellIndex>,
}

/// Only the person's served cells. Never expose a different memory or a
/// quarantined title. The summary and search share the same freshness check.
#[utoipa::path(get,path="/api/v1/indexing",operation_id="indexing",
    summary="Local model and current search coverage of the served cells",
    responses((status=OK,body=IndexingOut,description="Availability by cell"),
    (status=UNAUTHORIZED,description=NO_SESSION,body=ApiErrorOut),
    (status=FORBIDDEN,description=FOREIGN_HOST,body=ApiErrorOut),
    (status=BAD_REQUEST,description="Unreadable model configuration",body=ApiErrorOut),
    (status=INTERNAL_SERVER_ERROR,description=INTERNAL,body=ApiErrorOut)),tag=Class::Person.as_str())]
async fn indexing(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
) -> Result<Response, ApiError> {
    let out = blocking(move || {
        let model = state.embed.configured()?;
        let mut cells = Vec::new();
        if let Some(id) = &model {
            let mut names = state.documents_cells();
            names.retain(|n| n != &state.cell_name);
            names.insert(0, state.cell_name.clone());
            for name in names {
                let cell = state.open_served_cell(&name)?;
                let progress = cell.index_progress(id)?;
                let (active, failed) = state.embed.status(&name);
                let pending = progress
                    .pending
                    .iter()
                    .map(|(title, modified)| WaitingContent {
                        title: title.chars().take(180).collect(),
                        modified: *modified,
                    })
                    .collect();
                cells.push(CellIndex {
                    name,
                    total: progress.total,
                    missing: progress.pending.len(),
                    pending,
                    active,
                    failed,
                });
            }
        }
        Ok::<_, ApiError>(IndexingOut { model, cells })
    })
    .await?;
    ok(&out)
}

/// What `GET /models` answers.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct ModelsOut {
    builtin: Vec<String>,
    /// Where the models are kept on this computer.
    model_root: String,
    /// As `model list --json`: the models this binary knows, each with
    /// the state the served cell gives it — `null` when the cell knows
    /// nothing of the model.
    models: Vec<ModelOut>,
    /// A folder of the model root that cannot be read, one sentence each:
    /// the line `model list` prints on stderr (`engramma: <name>: <why>`).
    /// Empty when all is well. A read says its problems; it does not print.
    warnings: Vec<String>,
}

/// `GET /models`: the embedding models and the state the served cell
/// gives each — `model list --json` — and, in `warnings`, the folders of
/// the model root that cannot be read: the line the CLI prints on
/// stderr, said in the answer instead. Reading makes no folder: the
/// model root is looked at, never born.
///
/// Not answered, for the engine offers no road to it from outside: how
/// many notes carry each model's vector. The engine counts it in a
/// transaction of its own and says it only in the report of `verify()` —
/// a whole audit, a replay of the cell. There is no `Cell::coverage()` to
/// ask; the day there is, it belongs here.
#[utoipa::path(
    get,
    path = "/api/v1/models",
    operation_id = "models",
    summary = "The embedding models and the state the served cell gives each",
    description = "As `model list --json`, with the folders of the model root that cannot be read named in `warnings` instead of printed.",
    responses(
        (status = OK, description = "The models.", body = ModelsOut),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = FOREIGN_HOST, body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::PersonOrTool.as_str(),
)]
async fn models(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
) -> Result<Response, ApiError> {
    let listed = engine(&state.cell, |cell| {
        let states = cell.models().map_err(ApiError::from)?;
        // the rows read the folders of the model root: a read that may
        // block belongs on this thread, not on the runtime
        let model_root = engramma_embed::spec::model_root();
        let (models, warnings) = model_rows(&model_root, &states);
        Ok::<_, ApiError>(ModelsOut {
            builtin: engramma_embed::spec::ModelSpec::builtin_models()
                .into_iter()
                .map(|m| m.id)
                .collect(),
            model_root: model_root.display().to_string(),
            models,
            warnings,
        })
    })
    .await?;
    ok(&listed)
}

// ---------------------------------------------------------------------------
#[derive(serde::Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
struct VerifyCell {
    cell: String,
}

#[derive(serde::Serialize, utoipa::ToSchema)]
struct CoverageOut {
    model: String,
    state: String,
    covered: usize,
    living: usize,
}

#[derive(serde::Serialize, utoipa::ToSchema)]
struct AuditOut {
    ok: bool,
    ops: usize,
    replay: String,
    hash_chain_ok: bool,
    replay_ok: bool,
    fts_ok: bool,
    snapshot_ok: bool,
    awaits_catch_up: bool,
    coverage: Vec<CoverageOut>,
}

#[utoipa::path(post,path="/api/v1/verify",operation_id="verify_cell",
    summary="Audit a served cell without repair",request_body=VerifyCell,
    responses((status=OK,body=AuditOut,description="Integrity and separate vector coverage"),
    (status=UNAUTHORIZED,description=NO_SESSION,body=ApiErrorOut),
    (status=FORBIDDEN,description=A_WRITE_WITHOUT_GUARDS,body=ApiErrorOut),
    (status=BAD_REQUEST,description="Invalid cell request",body=ApiErrorOut),
    (status=NOT_FOUND,description=ANOTHER_CELL,body=ApiErrorOut),
    (status=INTERNAL_SERVER_ERROR,description=INTERNAL,body=ApiErrorOut)),tag=Class::Person.as_str())]
async fn verify_cell(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    Json(body): Json<VerifyCell>,
) -> Result<Response, ApiError> {
    let report = blocking(move || {
        use engramma_core::{Cell, CellKind, cell::Replay};
        let name = body.cell;
        if !engramma_core::grants::is_cell_name(&name)
            || engramma_core::snapshot_of(&format!("{name}.sqlite")).is_some()
        {
            return Err(ApiError::no_such("cell"));
        }
        let path = state.root.join("cells").join(format!("{name}.sqlite"));
        if !path.is_file() {
            return Err(ApiError::no_such("cell"));
        }
        let cell = Cell::open_as_is(&path).map_err(|_| ApiError::no_such("cell"))?;
        if name != state.cell_name && cell.kind()? != CellKind::Documents {
            return Err(ApiError::no_such("cell"));
        }
        let r = cell.verify()?;
        Ok(AuditOut {
            ok: r.ok(),
            ops: r.ops,
            hash_chain_ok: r.hash_chain_ok,
            replay_ok: r.replay_ok,
            fts_ok: r.fts_ok,
            snapshot_ok: r.snapshot_ok,
            awaits_catch_up: r.awaits_catch_up(),
            replay: match r.replay {
                Replay::Full => "full",
                Replay::FromSnapshot { .. } => "snapshot",
                Replay::ChainOnly { .. } => "chain",
            }
            .into(),
            coverage: r
                .coverage
                .into_iter()
                .map(|c| CoverageOut {
                    model: c.model,
                    state: c.state.as_str().into(),
                    covered: c.covered,
                    living: c.living,
                })
                .collect(),
        })
    })
    .await?;
    ok(&report)
}

#[derive(serde::Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
struct ModelChoice {
    id: String,
}

#[derive(serde::Serialize, utoipa::ToSchema)]
struct ModelResult {
    model: String,
}

static MODEL_ACTION: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn builtin(id: &str) -> Result<engramma_embed::spec::ModelSpec, ApiError> {
    engramma_embed::spec::ModelSpec::builtin_models()
        .into_iter()
        .find(|m| m.id == id)
        .ok_or_else(|| ApiError::bad_request("Unknown built-in model"))
}

#[utoipa::path(post,path="/api/v1/models/pull",operation_id="pull_model",
    summary="Download and verify a pinned model without selecting it",request_body=ModelChoice,
    responses((status=OK,body=ModelResult,description="Verified local model"),
    (status=UNAUTHORIZED,description=NO_SESSION,body=ApiErrorOut),
    (status=FORBIDDEN,description=A_WRITE_WITHOUT_GUARDS,body=ApiErrorOut),
    (status=BAD_REQUEST,description="Unknown model or busy",body=ApiErrorOut),
    (status=INTERNAL_SERVER_ERROR,description=INTERNAL,body=ApiErrorOut)),tag=Class::Person.as_str())]
async fn pull_model(_person: Person, Json(body): Json<ModelChoice>) -> Result<Response, ApiError> {
    let spec = builtin(&body.id)?;
    let result = blocking(move || {
        let _guard = MODEL_ACTION
            .try_lock()
            .map_err(|_| ApiError::bad_request("Model operation in progress"))?;
        engramma_embed::pull::pull(
            &engramma_embed::spec::model_root(),
            &spec,
            crate::model_base().as_deref(),
            std::time::Duration::from_secs(600),
        )
        .map_err(|_| {
            ApiError::from(crate::output::CliError::internal(
                "Download or verification failed",
            ))
        })?;
        Ok::<_, ApiError>(ModelResult {
            model: spec.model_id(),
        })
    })
    .await?;
    ok(&result)
}

#[utoipa::path(post,path="/api/v1/models/use",operation_id="select_model",
    summary="Select a verified model and schedule vector indexing",request_body=ModelChoice,
    responses((status=OK,body=ModelResult,description="Verified local model"),
    (status=UNAUTHORIZED,description=NO_SESSION,body=ApiErrorOut),
    (status=FORBIDDEN,description=A_WRITE_WITHOUT_GUARDS,body=ApiErrorOut),
    (status=BAD_REQUEST,description="Unknown model or busy",body=ApiErrorOut),
    (status=INTERNAL_SERVER_ERROR,description=INTERNAL,body=ApiErrorOut)),tag=Class::Person.as_str())]
async fn select_model(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    Json(body): Json<ModelChoice>,
) -> Result<Response, ApiError> {
    let spec = builtin(&body.id)?;
    let result = blocking(move || {
        let _guard = MODEL_ACTION
            .try_lock()
            .map_err(|_| ApiError::bad_request("Model operation in progress"))?;
        let loaded = engramma_embed::Builtin::load(&engramma_embed::model_root(), &spec)
            .map_err(|_| ApiError::bad_request("Missing or unusable model files"))?;
        crate::use_model_at(&state.root, &state.cell, &spec.id).map_err(ApiError::from)?;
        state.embed.select(Arc::new(loaded));
        Ok::<_, ApiError>(ModelResult {
            model: spec.model_id(),
        })
    })
    .await?;
    ok(&result)
}

// the updates
// ---------------------------------------------------------------------------

/// The changelog of this repository, as the release ships it: what the
/// app shows of the version installed.
const CHANGELOG: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../CHANGELOG.md"));

/// What is installed.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct Installed {
    version: &'static str,
    changelog: &'static str,
}

/// What is out.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct Latest {
    version: String,
    /// The notes of the release, as its author wrote them.
    notes: Option<String>,
    /// The move changes the sync rules: every device updates.
    sync_rules_changed: bool,
}

/// What `GET /updates` answers.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct UpdatesOut {
    installed: Installed,
    /// `None`: nothing is out — or nothing was learned, or the check is off.
    latest: Option<Latest>,
    /// `outdated`, `current`, `off` or `failed`, as `connect --status`
    /// spells them.
    state: &'static str,
    /// Why there is no `latest` to show, when there is none: the check is
    /// off — by the environment, by the root's config — or nothing was
    /// learned. The words `connect --status --json` carries; `None` when
    /// something was learned.
    reason: Option<String>,
    /// When the answer was learned: seconds of the Unix epoch.
    checked_at: Option<u64>,
    /// What the person runs to move.
    command: &'static str,
}

/// `GET /updates`: both changelogs — the one installed (the file of this
/// repository) and the notes of the release that is out — learned as
/// every command learns it (`update::status`: the file of the root when a
/// check completed within the day, asked now otherwise, never when
/// `ENGRAMMA_NO_UPDATE_CHECK` or the root's config says off).
#[utoipa::path(
    get,
    path = "/api/v1/updates",
    operation_id = "updates",
    summary = "What is installed, and the release that is out",
    description = "The changelog of the version installed, and the notes of the release that is out — learned as every command learns it, so this read may ask the releases API of GitHub, at most once a day; never when the check is off. `state` says which: `outdated`, `current`, `off` or `failed`.",
    responses(
        (status = OK, description = "Both changelogs.", body = UpdatesOut),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = FOREIGN_HOST, body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::PersonOrTool.as_str(),
)]
async fn updates(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
) -> Result<Response, ApiError> {
    let root = state.root.clone();
    let status =
        blocking(move || -> Result<Status, ApiError> { Ok(update::status(&root)) }).await?;
    let latest = status.words.as_ref().map(|words| Latest {
        version: words.latest.version.clone(),
        notes: words.latest.notes.clone(),
        sync_rules_changed: words.sync_rules.is_some(),
    });
    let (state, reason) = match status.state {
        Update::Outdated => ("outdated", None),
        Update::Current => ("current", None),
        Update::Off(off) => ("off", Some(off.said())),
        Update::Failed(why) => ("failed", Some(why)),
    };
    ok(&UpdatesOut {
        installed: Installed {
            version: VERSION,
            changelog: CHANGELOG,
        },
        latest,
        state,
        reason,
        checked_at: status.checked_at,
        command: "engramma self update",
    })
}

// ---------------------------------------------------------------------------
// the merge of the policy
// ---------------------------------------------------------------------------

/// The document a `PUT` writes over `current`: each field of `body` on
/// top of it — as `policy set k=v` does, a field at a time — and `null`,
/// which takes a field away. A field the policy does not have, and a body
/// that holds nothing, are refused with the CLI's own words (the list is
/// [`POLICY_FIELDS`], the one `policy set` names). A stored document that
/// is no object is not the request's fault.
fn merged(current: Option<Value>, body: &Map<String, Value>) -> Result<Value, ApiError> {
    if body.is_empty() {
        return Err(ApiError::bad_request(format!(
            "the policy takes at least one field ({})",
            POLICY_FIELDS.join(", ")
        )));
    }
    for field in body.keys() {
        if !POLICY_FIELDS.contains(&field.as_str()) {
            return Err(ApiError::bad_request(format!(
                "`{field}` is not a policy field ({})",
                POLICY_FIELDS.join(", ")
            )));
        }
    }
    let mut doc = match current {
        None => Map::new(),
        Some(Value::Object(doc)) => doc,
        Some(_) => return Err(ApiError::engine("the policy must be an object")),
    };
    for (field, value) in body {
        if value.is_null() {
            doc.remove(field);
        } else {
            doc.insert(field.clone(), value.clone());
        }
    }
    Ok(Value::Object(doc))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::StatusCode;

    fn body(text: &str) -> Map<String, Value> {
        serde_json::from_str(text).unwrap(/* t */)
    }

    /// What a refusal is: 400, and the message a person reads.
    fn refused(current: Option<Value>, body: &Map<String, Value>) -> String {
        let refusal = merged(current, body).unwrap_err();
        let (status, _, message) = refusal.parts();
        assert_eq!(status, StatusCode::BAD_REQUEST);
        message.to_string()
    }

    #[test]
    fn a_field_goes_on_top_and_null_takes_one_away() {
        let current = Some(serde_json::json!({
            "write": "auto", "reviewer": "bravo", "min_confidence": 0.9,
        }));
        // on top of the rest: what the body does not name stays
        let doc = merged(
            current.clone(),
            &body(r#"{"write":"propose","max_auto_per_hour":5}"#),
        )
        .unwrap(/* t */);
        assert_eq!(
            doc,
            serde_json::json!({
                "write": "propose", "reviewer": "bravo", "min_confidence": 0.9,
                "max_auto_per_hour": 5,
            })
        );
        // `null` takes a field away
        let doc = merged(current, &body(r#"{"reviewer":null}"#)).unwrap(/* t */);
        assert_eq!(
            doc,
            serde_json::json!({ "write": "auto", "min_confidence": 0.9 })
        );
        // nothing was ever set: the body is the document
        let doc = merged(None, &body(r#"{"write":"propose"}"#)).unwrap(/* t */);
        assert_eq!(doc, serde_json::json!({ "write": "propose" }));
    }

    #[test]
    fn an_unknown_field_and_an_empty_body_are_refused() {
        // a field the policy does not have, with the CLI's own words
        assert_eq!(
            refused(None, &body(r#"{"min_confidnce":1}"#)),
            "`min_confidnce` is not a policy field (write, reviewer, min_confidence, kinds, \
             allow_supersede, max_auto_per_hour)"
        );
        // even to take it away
        assert!(merged(None, &body(r#"{"nope":null}"#)).is_err());
        // a body with nothing in it
        assert_eq!(
            refused(Some(serde_json::json!({"write":"propose"})), &body("{}")),
            "the policy takes at least one field (write, reviewer, min_confidence, kinds, \
             allow_supersede, max_auto_per_hour)"
        );
    }

    /// v0.7.1: the body the document types reads as the document says —
    /// a field absent, a field `null` (which takes it away), a field with
    /// a value — and a key that is not one of the six does not read. The
    /// route never asks it to (`policy_put_refuses_as_before`, on the real
    /// server): the type and the route refuse the same keys.
    #[test]
    fn the_typed_body_reads_what_the_document_says_of_it() {
        let body: PolicyPutBody = serde_json::from_value(serde_json::json!({
            "write": "propose", "reviewer": null, "kinds": ["fact"],
        }))
        .unwrap(/* t */);
        assert_eq!(body.write, Some(Some(WriteOut::Propose)));
        assert_eq!(body.reviewer, Some(None));
        assert_eq!(body.kinds, Some(Some(vec!["fact".to_string()])));
        assert_eq!(body.min_confidence, None, "absent is absent");
        assert_eq!(body.allow_supersede, None);
        assert_eq!(body.max_auto_per_hour, None);
        assert!(
            serde_json::from_value::<PolicyPutBody>(serde_json::json!({ "nope": 1 })).is_err(),
            "a key the policy does not have"
        );
    }

    #[test]
    fn a_stored_document_that_is_no_object_is_the_server_s_fault() {
        // the request is fine; what the cell holds is not
        let refusal = merged(
            Some(serde_json::json!("off")),
            &body(r#"{"write":"propose"}"#),
        )
        .unwrap_err();
        let (status, code, message) = refusal.parts();
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(code, "ENGINE");
        assert_eq!(message, "the policy must be an object");
    }
}
