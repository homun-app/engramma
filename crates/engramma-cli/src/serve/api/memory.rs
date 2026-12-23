// SPDX-License-Identifier: Apache-2.0

//! v0.7.1: the memory over the API — the routes under
//! `/api/v1/cells/{cell}` that read the cell (the numbers of the home,
//! the islands, the queue, the notes and one note, the search, the graph,
//! the timeline, the tags) and the writes by the person (creation and restore).
//! The decisions on the queue and on the registry are
//! [`super::decisions`].
//!
//! Every handler is the person's ([`Person`]) on THE cell ([`TheCell`]),
//! reads its query by hand ([`query`]: a wrong parameter is 400, never
//! another shape), asks the engine through [`engine`] — a clone of the
//! cell on a thread that may block — and answers with a shape of its own,
//! built from the engine's types: the engine stays free to change.
//!
//! What this stage does not have, and says so: the search takes the
//! engine's own view of the memory. A superseded note is not among the
//! hits of the present — it is read by id (`GET /notes/{id}`, marked by
//! its `status`, and with `superseded_by`: the note that corrected it),
//! or through `at`, which answers the memory as it stood then. The
//! engine's `include_superseded` was tried, and changes nothing there:
//! its present view sends out a note whose validity ended, and a
//! superseded note always has a `valid_to`.
//!
//! v0.7.1: every handler carries its `#[utoipa::path]` — what the query
//! takes (read by hand, [`query`]), what it answers — and its class as
//! the tag of its operation: a read is [`Class::PersonOrTool`], each
//! write [`Class::Person`].

use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use axum::extract::{Query, State as AxumState};
use axum::response::Response;
use engramma_core::cell::proposals::ProposalsFilter;
use engramma_core::docs::PassageCite;
use engramma_core::format::NoteType;
use engramma_core::search::{Hit, Query as SearchQuery};
use engramma_core::{Cell, CellError, CellKind, Note, Overview, Status};
use time::Duration;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use ulid::Ulid;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use super::query::{self, Args};
use super::relevance;
use super::session::{APP_ACTOR, Person};
use super::{
    A_WRITE_WITHOUT_GUARDS, ANOTHER_CELL, ApiError, ApiErrorOut, Class, FOREIGN_HOST, HitOut,
    INTERNAL, Json, NO_SESSION, NeighborOut, NoteOut, Params, ProposalOut, State, THE_CELL, TagOut,
    TheCell, VersionOut, blocking, engine, ok,
};

// ---------------------------------------------------------------------------
// the routes
// ---------------------------------------------------------------------------

/// Routes only, each where its `#[utoipa::path]` says: [`super::v1`]
/// merges them.
pub(super) fn routes() -> OpenApiRouter<Arc<State>> {
    OpenApiRouter::new()
        .routes(routes!(overview))
        .routes(routes!(islands))
        .routes(routes!(proposals))
        .routes(routes!(notes, create_note))
        .routes(routes!(note))
        .routes(routes!(restore))
        .routes(routes!(search))
        .routes(routes!(neighbors))
        .routes(routes!(timeline))
        .routes(routes!(tags))
}

// ---------------------------------------------------------------------------
// the home: the numbers and the islands
// ---------------------------------------------------------------------------

/// The most the overview goes back. The engine lays out one element per
/// day from `since` to today: a year is what the app asks for, and more
/// would build thousands.
const OVERVIEW_DAYS_BACK: i64 = 366;

/// The overview's `since` when nobody gives one: thirty days before now.
const OVERVIEW_DEFAULT_DAYS: i64 = 30;

/// `GET /overview?since=`: the numbers of the home. `since` is a day or
/// an RFC 3339 datetime in UTC (absent: thirty days back); more than 366
/// days back is refused.
#[utoipa::path(
    get,
    path = "/api/v1/cells/{cell}/overview",
    operation_id = "overview",
    summary = "The numbers of the home",
    description = "The living notes by type and in all, the proposals that wait — by actor, and one count per day from `since` to today.",
    params(
        ("cell" = String, Path, description = THE_CELL),
        ("since" = Option<String>, Query, description = "Where the count starts: a day (`YYYY-MM-DD`) or an RFC 3339 datetime in UTC. Thirty days back when absent; more than 366 days back is refused."),
    ),
    responses(
        (status = OK, description = "The numbers of the home.", body = OverviewOut),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = FOREIGN_HOST, body = ApiErrorOut),
        (status = NOT_FOUND, description = ANOTHER_CELL, body = ApiErrorOut),
        (status = BAD_REQUEST, description = "A `since` that is not a day or an instant, or more than 366 days back.", body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::PersonOrTool.as_str(),
)]
async fn overview(
    _person: Person,
    the_cell: TheCell,
    Query(query): Query<Args>,
) -> Result<Response, ApiError> {
    let since = match query::instant(&query, "since")? {
        Some(since) => {
            // counted in days, as the engine lays its own out
            let days = i64::from(
                OffsetDateTime::now_utc().to_julian_day() - since.to_utc().to_julian_day(),
            );
            if days > OVERVIEW_DAYS_BACK {
                return Err(ApiError::bad_request(format!(
                    "since is more than {OVERVIEW_DAYS_BACK} days back"
                )));
            }
            since
        }
        None => OffsetDateTime::now_utc() - Duration::days(OVERVIEW_DEFAULT_DAYS),
    };
    let overview = engine(&the_cell.cell, move |cell| cell.overview(since)).await?;
    ok(&OverviewOut::from(overview))
}

/// The numbers of the home.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct OverviewOut {
    /// The living notes by type.
    notes_by_type: BTreeMap<String, u64>,
    /// All the living notes.
    notes_total: u64,
    /// Those born since `since`.
    notes_since: u64,
    /// The proposals that wait for a decision.
    proposals_pending: u64,
    /// The pending proposals by who proposed them.
    proposals_by_actor: BTreeMap<String, u64>,
    /// One element per day from `since` to today, UTC days, ascending.
    proposals_per_day: Vec<DayOut>,
}

/// One day of the queue.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct DayOut {
    /// `YYYY-MM-DD`.
    #[schema(example = "2026-12-07")]
    date: String,
    /// The proposals born that day.
    count: u64,
}

impl From<Overview> for OverviewOut {
    fn from(overview: Overview) -> Self {
        Self {
            notes_by_type: overview.notes_by_type,
            notes_total: overview.notes_total,
            notes_since: overview.notes_since,
            proposals_pending: overview.proposals_pending,
            proposals_by_actor: overview.proposals_by_actor,
            proposals_per_day: overview
                .proposals_per_day
                .into_iter()
                .map(|(date, count)| DayOut {
                    date: date.to_string(),
                    count,
                })
                .collect(),
        }
    }
}

/// `GET /islands?limit=`: the groups the living notes form. `limit`
/// caps the tags listed (and so the bridges): 30 by default, 200 at most.
#[utoipa::path(
    get,
    path = "/api/v1/cells/{cell}/islands",
    operation_id = "islands",
    summary = "The islands: the groups the living notes form",
    description = "By type and by tag, with the notes that two of the listed tags share.",
    params(
        ("cell" = String, Path, description = THE_CELL),
        ("limit" = Option<u32>, Query, description = "How many tags are listed — and so bridged. 30 when absent, 200 at most.", minimum = 0, maximum = 200),
    ),
    responses(
        (status = OK, description = "The islands of the home.", body = IslandsOut),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = FOREIGN_HOST, body = ApiErrorOut),
        (status = NOT_FOUND, description = ANOTHER_CELL, body = ApiErrorOut),
        (status = BAD_REQUEST, description = "A `limit` that is not a whole number from 0 to 200.", body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::PersonOrTool.as_str(),
)]
async fn islands(
    _person: Person,
    the_cell: TheCell,
    Query(query): Query<Args>,
) -> Result<Response, ApiError> {
    let limit = query::count(&query, "limit", 30, 0, 200)?;
    let islands = engine(&the_cell.cell, move |cell| cell.islands(limit)).await?;
    ok(&IslandsOut::from(islands))
}

/// The islands of the home.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct IslandsOut {
    by_type: Vec<GroupOut>,
    by_tag: Vec<GroupOut>,
    bridges: Vec<BridgeOut>,
}

/// One island — a type or a tag — and the living notes sitting in it.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct GroupOut {
    key: String,
    count: u64,
}

/// The notes two of the listed tags share.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct BridgeOut {
    a: String,
    b: String,
    shared: u64,
}

impl From<engramma_core::Islands> for IslandsOut {
    fn from(islands: engramma_core::Islands) -> Self {
        let group = |island: engramma_core::Island| GroupOut {
            key: island.key,
            count: island.count,
        };
        Self {
            by_type: islands.by_type.into_iter().map(group).collect(),
            by_tag: islands.by_tag.into_iter().map(group).collect(),
            bridges: islands
                .bridges
                .into_iter()
                .map(|bridge| BridgeOut {
                    a: bridge.a,
                    b: bridge.b,
                    shared: bridge.shared,
                })
                .collect(),
        }
    }
}

// ---------------------------------------------------------------------------
// the queue
// ---------------------------------------------------------------------------

/// `GET /proposals`: what waits for a decision, each with the reason its
/// automatic review failed and, for a correction, the text it would
/// replace.
#[utoipa::path(
    get,
    path = "/api/v1/cells/{cell}/proposals",
    operation_id = "proposals",
    summary = "The queue: what waits for a decision",
    description = "Each proposal with the reason its automatic review failed and, for a correction, the text it would replace.",
    params(("cell" = String, Path, description = THE_CELL)),
    responses(
        (status = OK, description = "The queue.", body = ProposalsOut),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = FOREIGN_HOST, body = ApiErrorOut),
        (status = NOT_FOUND, description = ANOTHER_CELL, body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::PersonOrTool.as_str(),
)]
async fn proposals(_person: Person, the_cell: TheCell) -> Result<Response, ApiError> {
    let proposals = engine(&the_cell.cell, |cell| {
        let rows = cell.proposals(&ProposalsFilter::default())?;
        rows.iter()
            .filter(|row| row.state.in_queue())
            .map(|row| ProposalOut::read(&cell, row))
            .collect::<Result<Vec<_>, CellError>>()
    })
    .await?;
    ok(&ProposalsOut { proposals })
}

/// The queue.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct ProposalsOut {
    proposals: Vec<super::ProposalOut>,
}

// ---------------------------------------------------------------------------
// the notes
// ---------------------------------------------------------------------------

/// What the notes list keeps, as read from the query string.
#[derive(Default)]
struct NotesFilter {
    /// A text in the title or in the body, whatever the case.
    q: Option<String>,
    /// An exact tag.
    tag: Option<String>,
    /// An exact type.
    note_type: Option<String>,
    /// Who wrote it: the note's `source`.
    actor: Option<String>,
    /// Born since that day.
    since: Option<OffsetDateTime>,
    /// Born until that day.
    until: Option<OffsetDateTime>,
}

impl NotesFilter {
    fn read(args: &Args) -> Result<Self, ApiError> {
        Ok(Self {
            q: query::text(args, "q").map(str::to_lowercase),
            tag: query::text(args, "tag").map(str::to_string),
            note_type: query::text(args, "type").map(str::to_string),
            actor: query::text(args, "actor").map(str::to_string),
            since: query::day(args, "since", false)?,
            until: query::day(args, "until", true)?,
        })
    }

    /// Whether a note is in the list.
    fn keeps(&self, note: &Note) -> bool {
        self.q.as_ref().is_none_or(|q| {
            note.title
                .as_deref()
                .is_some_and(|title| title.to_lowercase().contains(q))
                || note.body.to_lowercase().contains(q)
        }) && self
            .tag
            .as_ref()
            .is_none_or(|tag| note.tags.iter().any(|t| t == tag))
            && self
                .note_type
                .as_ref()
                .is_none_or(|note_type| note_type == note.note_type.as_str())
            && self
                .actor
                .as_ref()
                .is_none_or(|actor| *actor == note.source)
            && self
                .since
                .is_none_or(|since| note.created_at.get() >= since)
            && self
                .until
                .is_none_or(|until| note.created_at.get() <= until)
    }
}

/// One page of the notes: the notes that pass the filters, at most
/// `limit` of them in the order of the ids (the order they were born in),
/// and the cursor of the page that follows, when one does.
///
/// The list is the home's — what [`Cell::overview`] counts. So the notes
/// in quarantine stay out: a proposal waits there, and `/proposals` lists
/// it (by id it reads all the same). A superseded note stays, faded.
fn list(
    cell: &Cell,
    filter: &NotesFilter,
    limit: usize,
    cursor: Option<Ulid>,
) -> Result<(Vec<Note>, Option<Ulid>), CellError> {
    // The engine has no bulk listing read: this walks the ids and reads
    // the notes until the page is full — and until one more passes the
    // filters, or the ids end: that alone says whether a page follows.
    let mut page: Vec<Note> = Vec::new();
    let mut next = None;
    for id in cell
        .note_ids()?
        .into_iter()
        .filter(|id| cursor.is_none_or(|cursor| *id > cursor))
    {
        // a note another process took away between the two reads is not listed
        let note = match cell.get(&id) {
            Ok(note) => note,
            Err(CellError::NoteNotFound(_)) => continue,
            Err(other) => return Err(other),
        };
        // the queue's, not the list's — the words above say it
        if note.status == Status::Quarantined {
            continue;
        }
        if !filter.keeps(&note) {
            continue;
        }
        if page.len() == limit {
            // the page is full, and one more fits: a page follows it
            next = page.last().map(|note| note.id);
            break;
        }
        page.push(note);
    }
    Ok((page, next))
}

/// `GET /notes?q&tag&type&actor&since&until&limit&cursor`: a page of the
/// notes — 50 by default, 200 at most — after the cursor, the last id of
/// the page before.
///
/// The list shows what the overview counts: the notes in quarantine (the
/// proposals in the queue) are not in it — `/proposals` lists them —
/// while a superseded note stays, faded.
#[utoipa::path(
    get,
    path = "/api/v1/cells/{cell}/notes",
    operation_id = "notes",
    summary = "A page of the notes",
    description = "The notes that pass the filters, at most `limit`, in the order of their ids; `next_cursor` is the last id of the page, to ask for the one after with. The list is the home's: a note in quarantine stays out (`/proposals` lists it), a superseded note stays, faded. The engine has no bulk listing: the notes are read one by one until the page is full.",
    params(
        ("cell" = String, Path, description = THE_CELL),
        ("q" = Option<String>, Query, description = "A text in the title or in the body, whatever the case."),
        ("tag" = Option<String>, Query, description = "An exact tag."),
        ("type" = Option<String>, Query, description = "An exact type of note: `fact`, `person`…"),
        ("actor" = Option<String>, Query, description = "Who wrote it: the note's `source`."),
        ("since" = Option<String>, Query, description = "Born from that day on: `YYYY-MM-DD`."),
        ("until" = Option<String>, Query, description = "Born up to that day: `YYYY-MM-DD`."),
        ("limit" = Option<u32>, Query, description = "How many notes a page holds. 50 when absent, 200 at most.", minimum = 1, maximum = 200),
        ("cursor" = Option<String>, Query, description = "The last id of the page before: the next page starts after it. A whole ULID."),
    ),
    responses(
        (status = OK, description = "A page of the notes.", body = NotesOut),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = FOREIGN_HOST, body = ApiErrorOut),
        (status = NOT_FOUND, description = ANOTHER_CELL, body = ApiErrorOut),
        (status = BAD_REQUEST, description = "A parameter that is not what it takes: a `limit` out of its range, a day that is not one, a `cursor` that is not a ULID.", body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::PersonOrTool.as_str(),
)]
async fn notes(
    _person: Person,
    the_cell: TheCell,
    Query(query): Query<Args>,
) -> Result<Response, ApiError> {
    let limit = query::count(&query, "limit", 50, 1, 200)?;
    let cursor = query::ulid(&query, "cursor")?;
    let filter = NotesFilter::read(&query)?;
    let (page, next) = engine(&the_cell.cell, move |cell| {
        list(&cell, &filter, limit, cursor)
    })
    .await?;
    ok(&NotesOut {
        notes: page.iter().map(NoteOut::from).collect(),
        next_cursor: next.map(|id| id.to_string()),
    })
}

/// A page of the notes; `next_cursor` is `null` on the last one.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct NotesOut {
    notes: Vec<NoteOut>,
    next_cursor: Option<String>,
}

/// `{id}` in the path of a note's routes.
#[derive(serde::Deserialize)]
struct NotePath {
    id: String,
}

/// A note by its id: the whole ULID, or a prefix or a suffix of at least
/// four characters (the eight the app shows), as the review page takes
/// it. What resolves to nothing — an id that is not one, one that names
/// nothing, one that names too many things — is 404, with the engine's
/// words.
fn resolve(cell: &Cell, input: &str) -> Result<Ulid, ApiError> {
    cell.resolve_note_id(input)
        .map_err(|refusal| match refusal {
            CellError::Invalid(words) | CellError::NoteNotFound(words) => {
                ApiError::not_found_with(words)
            }
            other => ApiError::from(other),
        })
}

/// `GET /notes/{id}`: the note, its story, and the note that corrected
/// it.
#[utoipa::path(
    get,
    path = "/api/v1/cells/{cell}/notes/{id}",
    operation_id = "note",
    summary = "A note by its id, with its story",
    description = "The versions before the one the note has now — what a restore can bring back — the oldest first. `superseded_by` is the id of the note that corrected this one: null when nobody did, and when the note that did is no longer a living one — quarantined or deleted.",
    params(
        ("cell" = String, Path, description = THE_CELL),
        ("id" = String, Path, description = "The note's id: the whole ULID, or a prefix or a suffix of at least four characters (the eight the app shows)."),
    ),
    responses(
        (status = OK, description = "The note and its story.", body = NoteDetailOut),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = FOREIGN_HOST, body = ApiErrorOut),
        (status = NOT_FOUND, description = "Another cell, or no such note: an id that is not one, one that names nothing, one that names too many things.", body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::PersonOrTool.as_str(),
)]
async fn note(
    _person: Person,
    the_cell: TheCell,
    Params(path): Params<NotePath>,
) -> Result<Response, ApiError> {
    let detail = engine(&the_cell.cell, move |cell| {
        let id = resolve(&cell, &path.id)?;
        let note = cell.get(&id).map_err(ApiError::from)?;
        let history = cell.history(&id).map_err(ApiError::from)?;
        let superseded_by = cell.superseded_by(&id).map_err(ApiError::from)?;
        Ok::<_, ApiError>(NoteDetailOut {
            superseded_by: superseded_by.map(|id| id.to_string()),
            history: history.iter().map(VersionOut::from).collect(),
            note: NoteOut::from(&note),
        })
    })
    .await?;
    ok(&detail)
}

/// A note with its story: the versions before the one it has now — what
/// a restore can bring back — the oldest first; and the note that
/// corrected it.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct NoteDetailOut {
    note: NoteOut,
    history: Vec<VersionOut>,
    /// The id of the note that corrected this one: a ULID. `null` when
    /// nobody did, and when the note that did is no longer a living one,
    /// quarantined or deleted.
    superseded_by: Option<String>,
}

/// `{ "version": n }`: the body of a restore.
#[derive(serde::Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
struct RestoreBody {
    /// The version to bring back: one of the `history` of the note.
    #[schema(example = 1)]
    version: i64,
}

/// A personal note. Identity, status, source and timestamps always come from the server.
#[derive(serde::Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
struct CreateNoteBody {
    body: String,
    title: Option<String>,
}

#[derive(serde::Serialize, utoipa::ToSchema)]
struct CreatedNoteOut {
    id: String,
}

#[utoipa::path(
    post,
    path = "/api/v1/cells/{cell}/notes",
    operation_id = "createNote",
    summary = "Save a note written by the person in the active memory",
    params(("cell" = String, Path, description = THE_CELL)),
    request_body = CreateNoteBody,
    responses(
        (status = OK, description = "The new note.", body = CreatedNoteOut),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = A_WRITE_WITHOUT_GUARDS, body = ApiErrorOut),
        (status = NOT_FOUND, description = ANOTHER_CELL, body = ApiErrorOut),
        (status = BAD_REQUEST, description = "Invalid or empty note.", body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::Person.as_str(),
)]
async fn create_note(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    the_cell: TheCell,
    Json(input): Json<CreateNoteBody>,
) -> Result<Response, ApiError> {
    if the_cell.name != state.cell_name {
        return Err(ApiError::not_found());
    }
    let title = input
        .title
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    if input.body.trim().is_empty() || title.as_ref().is_some_and(|s| s.contains(['\n', '\r'])) {
        return Err(ApiError::bad_request(
            "Expected a non-empty note and a single-line title",
        ));
    }
    let id = engine(&the_cell.cell, move |cell| {
        if cell.kind().map_err(ApiError::from)? != CellKind::Memory {
            return Err(ApiError::not_found());
        }
        let id = engramma_core::id::new_ulid().map_err(|e| ApiError::engine(e.to_string()))?;
        let note = crate::build_note(
            id,
            crate::At(OffsetDateTime::now_utc()),
            input.body,
            NoteType::Note,
            title,
            vec![],
            None,
            None,
            APP_ACTOR,
            crate::Confidence::Stated,
        );
        cell.put_note(&note, APP_ACTOR).map_err(ApiError::from)?;
        Ok(CreatedNoteOut { id: id.to_string() })
    })
    .await?;
    state.embed.schedule();
    ok(&id)
}

/// `POST /notes/{id}/restore`: a previous version becomes the note again.
/// The person's act, signed `user@app`.
#[utoipa::path(
    post,
    path = "/api/v1/cells/{cell}/notes/{id}/restore",
    operation_id = "restore",
    summary = "A previous version becomes the note again",
    description = "The person's act, signed `user@app`. The content comes back; the state does not move: a note in quarantine stays there.",
    params(
        ("cell" = String, Path, description = THE_CELL),
        ("id" = String, Path, description = "The note's id: the whole ULID, or a prefix or a suffix of at least four characters."),
    ),
    request_body = RestoreBody,
    responses(
        (status = OK, description = "The id of the note restored.", body = RestoredOut),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = A_WRITE_WITHOUT_GUARDS, body = ApiErrorOut),
        (status = NOT_FOUND, description = "Another cell, no such note, or no such version of it.", body = ApiErrorOut),
        (status = BAD_REQUEST, description = "A body that is not of this one: a key that is not one of its own, a version that is not a number.", body = ApiErrorOut),
        (status = CONFLICT, description = "`NOTE_PURGED`: the note was purged, and that id never comes back.", body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::Person.as_str(),
)]
async fn restore(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    the_cell: TheCell,
    Params(path): Params<NotePath>,
    Json(body): Json<RestoreBody>,
) -> Result<Response, ApiError> {
    let restored = engine(&the_cell.cell, move |cell| {
        let id = resolve(&cell, &path.id)?;
        cell.restore(&id, body.version, APP_ACTOR)
            .map_err(ApiError::from)?;
        Ok::<_, ApiError>(id)
    })
    .await?;
    if the_cell.name == state.cell_name {
        state.embed.schedule();
    } else {
        state.embed.schedule_cell(the_cell.name, the_cell.cell);
    }
    ok(&RestoredOut {
        ok: restored.to_string(),
    })
}

/// The id of the note restored.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct RestoredOut {
    ok: String,
}

// ---------------------------------------------------------------------------
// the search
// ---------------------------------------------------------------------------

/// `GET /search?q&at&limit`: the notes that answer a text — 20 by
/// default, 100 at most. `at`, an RFC 3339 instant, asks the memory as it
/// stood then.
///
/// A superseded note is not among the hits of the present; it is read by
/// id, or through `at`. The search takes the engine's own view, with none
/// of its flags set: `include_superseded` was tried here and changes
/// nothing in that view — the engine sends out a note whose validity
/// ended all the same — and a flag that promises what the engine does not
/// do must not stay.
#[utoipa::path(
    get,
    path = "/api/v1/cells/{cell}/search",
    operation_id = "search",
    summary = "The notes that answer a text",
    description = "A superseded note is not among the hits of the present: it is read by id, or found again with `at`.",
    params(
        ("cell" = String, Path, description = THE_CELL),
        ("q" = String, Query, description = "The text to look for."),
        ("at" = Option<String>, Query, description = "An RFC 3339 instant: the memory as it stood then."),
        ("limit" = Option<u32>, Query, description = "How many hits at most. 20 when absent, 100 at most.", minimum = 1, maximum = 100),
    ),
    responses(
        (status = OK, description = "The hits, the best first.", body = SearchOut),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = FOREIGN_HOST, body = ApiErrorOut),
        (status = NOT_FOUND, description = ANOTHER_CELL, body = ApiErrorOut),
        (status = BAD_REQUEST, description = "No `q`; a `limit` out of its range; an `at` that is not an instant; a text the engine cannot use.", body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::PersonOrTool.as_str(),
)]
async fn search(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    the_cell: TheCell,
    Query(query): Query<Args>,
) -> Result<Response, ApiError> {
    let asked = query::required(&query, "q")?.to_string();
    let at = query::rfc3339(&query, "at")?;
    let limit = query::count(&query, "limit", 20, 1, 100)?;
    let text = asked.clone();
    let state_bg = Arc::clone(&state);
    let hits = blocking(move || -> Result<Vec<HitOut>, ApiError> {
        let mut target_cells: Vec<(String, Cell)> =
            vec![(the_cell.name.clone(), the_cell.cell.clone())];
        // When searching the server's primary memory cell, merge every
        // documents cell of the root (same multi-cell rule as MCP `memory_search`).
        if the_cell.name == state_bg.cell_name
            && the_cell.cell.kind().map_err(ApiError::from)? == CellKind::Memory
        {
            for doc_name in state_bg.documents_cells() {
                if target_cells.iter().any(|(n, _)| n == &doc_name) {
                    continue;
                }
                if let Ok(doc_cell) = state_bg.open_served_cell(&doc_name) {
                    target_cells.push((doc_name, doc_cell));
                }
            }
        }

        // the engine's own view: no flag of ours — the words above say
        // why `include_superseded` in particular is not set
        let mut q = SearchQuery::text(text).k(limit);
        if let Some(at) = at {
            q.filters.as_of = Some(at);
        }

        let mut merged: Vec<(String, Hit, Option<PassageCite>)> = Vec::new();
        let mut calibrated = std::collections::HashSet::new();
        for (cell_name, cell) in &target_cells {
            q.graph_hops = u8::from(cell.kind().map_err(ApiError::from)? == CellKind::Memory);
            let ready = cell
                .models()
                .map_err(ApiError::from)?
                .into_iter()
                .find(|m| m.state == engramma_core::ModelState::Ready);
            let semantic = ready
                .and_then(|m| {
                    state_bg
                        .embed
                        .for_search()
                        .filter(|model| model.model_id() == m.model)
                })
                .map(engramma_core::search::Semantic::new);
            let cell_hits = match semantic {
                None => cell.search(&q)?,
                Some(sem) => match cell.search_semantic(&q, &sem) {
                    Ok(outcome) => {
                        if sem.embedder.model_id() == relevance::MODEL {
                            calibrated.insert(cell_name.as_str());
                        }
                        outcome.hits
                    }
                    // Model inference can fail independently of the text index.
                    Err(engramma_core::SearchError::Invalid(_)) => cell.search(&q)?,
                    Err(error) => return Err(error.into()),
                },
            };
            for hit in cell_hits {
                // A document header contains administrative text ("Passages: 1").
                // Retain title matches but never suggest it by vector proximity alone.
                if hit.note.note_type == NoteType::Document && hit.explain.bm25_rank.is_none() {
                    continue;
                }
                let cite = if hit.note.note_type == NoteType::Passage {
                    Some(cell.passage_cite(&hit.note).map_err(ApiError::from)?)
                } else {
                    None
                };
                merged.push((cell_name.clone(), hit, cite));
            }
        }

        if target_cells.len() > 1 {
            merged.sort_by(|a, b| {
                b.1.score
                    .total_cmp(&a.1.score)
                    // Each cell normalises its best result to 1. Compare evidence
                    // before using the cell name as a deterministic tie breaker.
                    .then_with(|| {
                        b.1.explain
                            .bm25_rank
                            .is_some()
                            .cmp(&a.1.explain.bm25_rank.is_some())
                    })
                    .then_with(|| {
                        b.1.explain
                            .cosine
                            .unwrap_or(-1.0)
                            .total_cmp(&a.1.explain.cosine.unwrap_or(-1.0))
                    })
                    .then_with(|| b.1.raw_score.total_cmp(&a.1.raw_score))
                    .then_with(|| a.0.cmp(&b.0))
                    .then_with(|| a.1.note.id.cmp(&b.1.note.id))
            });
        }

        // All semantic cells use the same loaded embedder. Only compare
        // their raw similarities, never their per-cell normalised scores.
        let best = merged
            .iter()
            .filter_map(|(_, h, _)| h.explain.cosine)
            .max_by(f64::total_cmp)
            .filter(|_| !calibrated.is_empty());
        // A group of near-duplicate vectors can outrank the sole literal
        // match. Preserve cross-language paraphrases when text is absent.
        let corroborated = best.is_some_and(|peak| {
            merged.iter().any(|(_, h, _)| {
                h.explain.bm25_rank.is_some()
                    && h.explain
                        .cosine
                        .is_some_and(|c| relevance::in_window(c, peak))
            })
        });
        let mut ranked: Vec<_> = merged
            .into_iter()
            .map(|(cell_name, hit, cite)| {
                let cosine = hit.explain.cosine;
                let lexical = hit.explain.bm25_rank.is_some();
                let mut out = HitOut::from_hit(&hit, cell_name, cite);
                if let Some(best) = best
                    && calibrated.contains(out.cell.as_str())
                {
                    // A lexical candidate outside the vector shortlist has no
                    // cosine. Check the answer cues without inventing a distance.
                    out.secondary = if cosine
                        .is_some_and(|score| !relevance::in_window(score, best))
                    {
                        Some("related")
                    } else {
                        let body = hit
                            .note
                            .body
                            .split_once("\n## Relations")
                            .map_or(hit.note.body.as_str(), |(text, _)| text);
                        let content = format!(
                            "{}\n{}",
                            hit.note.title.as_deref().unwrap_or_default(),
                            body
                        );
                        let supported =
                            relevance::supported(&q.text, &content, cosine, lexical, corroborated);
                        (!supported || relevance::trailing(cosine, best, lexical))
                            .then_some("uncertain")
                    };
                }
                (cosine, out)
            })
            .collect();
        if best.is_some() {
            ranked.sort_by(|(ca, a), (cb, b)| {
                a.secondary
                    .is_some()
                    .cmp(&b.secondary.is_some())
                    .then_with(|| cb.partial_cmp(ca).unwrap_or(std::cmp::Ordering::Equal))
            });
        }
        Ok(ranked.into_iter().take(limit).map(|(_, out)| out).collect())
    })
    .await?;
    ok(&SearchOut {
        query: asked,
        at: at.map(|at| at.format(&Rfc3339).unwrap_or_default()),
        hits,
    })
}

/// The answer of a search.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct SearchOut {
    query: String,
    /// The instant the memory was asked at, when one was given.
    at: Option<String>,
    hits: Vec<HitOut>,
}

// ---------------------------------------------------------------------------
// the graph, the timeline, the tags
// ---------------------------------------------------------------------------

/// What a route of the graph draws of one depth: beyond, the steps are
/// left out, and counted.
const STEPS_A_DEPTH: usize = 40;

/// `GET /neighbors?entity&depth`: the neighbours of an entity, one to
/// three steps out. A depth that lists more than [`STEPS_A_DEPTH`] is cut
/// there, and `more` says how many were left out.
///
/// v0.7.1: each step says where it starts (`from`) and names the note
/// that declares it (`title`) — what the map needs to draw an edge from
/// its source at any depth, and to name a node the page knows no note of.
#[utoipa::path(
    get,
    path = "/api/v1/cells/{cell}/neighbors",
    operation_id = "neighbors",
    summary = "The neighbours of an entity",
    description = "One to three steps out, nearest first. Each step says where it starts (`from`, the entity asked for at the first depth — named as the graph names it, the display name, where the case of the query's may differ —, an entity the depth before reached at the next ones) and, when a note declares the edge, the note's `title` — `null` when there is no note, when it has no title, or when it is gone. A depth that lists more than forty steps is cut there, and `more` says how many were left out.",
    params(
        ("cell" = String, Path, description = THE_CELL),
        ("entity" = String, Query, description = "The entity the walk starts from."),
        ("depth" = Option<u32>, Query, description = "How many steps out. 1 when absent, 3 at most.", minimum = 1, maximum = 3),
    ),
    responses(
        (status = OK, description = "The walk around the entity: each step from the entity it leaves to the one it reaches.", body = NeighborsOut),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = FOREIGN_HOST, body = ApiErrorOut),
        (status = NOT_FOUND, description = ANOTHER_CELL, body = ApiErrorOut),
        (status = BAD_REQUEST, description = "No `entity`, or a `depth` that is not a whole number from 1 to 3.", body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::PersonOrTool.as_str(),
)]
async fn neighbors(
    _person: Person,
    the_cell: TheCell,
    Query(query): Query<Args>,
) -> Result<Response, ApiError> {
    let entity = query::required(&query, "entity")?.to_string();
    // the count is at most 3 (the cap of `memory_neighbors`): it is a u8
    let depth = u8::try_from(query::count(&query, "depth", 1, 1, 3)?).unwrap_or(u8::MAX);
    let walked = entity.clone();
    let (steps, more) = engine(&the_cell.cell, move |cell| {
        let walked = cell
            .neighbors(&walked, depth, &[], false)
            .map_err(ApiError::from)?;
        let (mut steps, more) = cut(walked);
        titled(&cell, &mut steps).map_err(ApiError::from)?;
        Ok::<_, ApiError>((steps, more))
    })
    .await?;
    ok(&NeighborsOut {
        entity,
        depth,
        steps,
        more,
    })
}

/// The engine's flat list, nearest first, cut at [`STEPS_A_DEPTH`] a
/// depth: what stays, and what each cut depth left out.
fn cut(neighbors: Vec<engramma_core::search::Neighbor>) -> (Vec<NeighborOut>, Vec<OmittedOut>) {
    let mut steps = Vec::new();
    let mut more = Vec::new();
    let (mut depth, mut seen, mut omitted) = (0_u8, 0_usize, 0_usize);
    for neighbor in neighbors {
        if neighbor.depth != depth {
            // a depth ends: say what it left out, and start the next
            if omitted > 0 {
                more.push(OmittedOut { depth, omitted });
            }
            (depth, seen, omitted) = (neighbor.depth, 0, 0);
        }
        if seen < STEPS_A_DEPTH {
            seen += 1;
            steps.push(NeighborOut::from(&neighbor));
        } else {
            omitted += 1;
        }
    }
    if omitted > 0 {
        more.push(OmittedOut { depth, omitted });
    }
    (steps, more)
}

/// v0.7.1: the titles of the notes that declare the steps that stayed —
/// read AFTER the cut, so a depth of thousands costs no more than
/// [`STEPS_A_DEPTH`] reads, and only for the steps that have a note; and
/// once per NOTE, not per step: the notes repeat — the centre's own note
/// declares every forward step of the first depth.
fn titled(cell: &Cell, steps: &mut [NeighborOut]) -> Result<(), CellError> {
    let mut titles: HashMap<String, Option<String>> = HashMap::new();
    for step in steps {
        if let Some(id) = step.note_id.clone() {
            step.title = match titles.entry(id.clone()) {
                Entry::Occupied(read) => read.get().clone(),
                Entry::Vacant(unread) => {
                    let title = title_of(cell, &id)?;
                    unread.insert(title.clone());
                    title
                }
            };
        }
    }
    Ok(())
}

/// The title of the note that declares a step: `None` when the note has
/// none, when it is gone, and when the id is not one (it always is: the
/// engine writes it). `Cell::get` is the engine's cheapest read of one
/// note — one statement, cached — and no accessor reads several titles
/// at once.
fn title_of(cell: &Cell, id: &str) -> Result<Option<String>, CellError> {
    match Ulid::from_string(id).ok() {
        Some(id) => match cell.get(&id) {
            Ok(note) => Ok(note.title),
            // a note another process purged between the walk and this read
            Err(CellError::NoteNotFound(_)) => Ok(None),
            Err(other) => Err(other),
        },
        None => Ok(None),
    }
}

/// The walk around an entity.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct NeighborsOut {
    entity: String,
    depth: u8,
    steps: Vec<NeighborOut>,
    /// What each cut depth left out — absent when nothing was cut.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    more: Vec<OmittedOut>,
}

/// The steps a depth left out.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct OmittedOut {
    depth: u8,
    omitted: usize,
}

/// `GET /timeline?entity`: the notes about an entity, in the order of
/// their validity — the story of a change.
#[utoipa::path(
    get,
    path = "/api/v1/cells/{cell}/timeline",
    operation_id = "timeline",
    summary = "The notes about an entity, in the order of their validity",
    description = "The story of a change: the fact that held, then the one that took its place.",
    params(
        ("cell" = String, Path, description = THE_CELL),
        ("entity" = String, Query, description = "The entity the notes are about."),
    ),
    responses(
        (status = OK, description = "The timeline of the entity.", body = TimelineOut),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = FOREIGN_HOST, body = ApiErrorOut),
        (status = NOT_FOUND, description = ANOTHER_CELL, body = ApiErrorOut),
        (status = BAD_REQUEST, description = "No `entity`.", body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::PersonOrTool.as_str(),
)]
async fn timeline(
    _person: Person,
    the_cell: TheCell,
    Query(query): Query<Args>,
) -> Result<Response, ApiError> {
    let entity = query::required(&query, "entity")?.to_string();
    let about = entity.clone();
    let notes = engine(&the_cell.cell, move |cell| cell.timeline(&about, false)).await?;
    ok(&TimelineOut {
        entity,
        notes: notes.iter().map(|hit| NoteOut::from(&hit.note)).collect(),
    })
}

/// The timeline of an entity.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct TimelineOut {
    entity: String,
    notes: Vec<NoteOut>,
}

/// `GET /tags?prefix`: the tags with the notes that carry them; a prefix
/// takes its children along.
#[utoipa::path(
    get,
    path = "/api/v1/cells/{cell}/tags",
    operation_id = "tags",
    summary = "The tags with the notes that carry them",
    params(
        ("cell" = String, Path, description = THE_CELL),
        ("prefix" = Option<String>, Query, description = "Only the tags under this prefix, its children included. All when absent."),
    ),
    responses(
        (status = OK, description = "The tags.", body = TagsOut),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = FOREIGN_HOST, body = ApiErrorOut),
        (status = NOT_FOUND, description = ANOTHER_CELL, body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::PersonOrTool.as_str(),
)]
async fn tags(
    _person: Person,
    the_cell: TheCell,
    Query(query): Query<Args>,
) -> Result<Response, ApiError> {
    let prefix = query::text(&query, "prefix")
        .unwrap_or_default()
        .to_string();
    let tags = engine(&the_cell.cell, move |cell| cell.tags(&prefix, false)).await?;
    ok(&TagsOut {
        tags: tags.iter().map(TagOut::from).collect(),
    })
}

/// The tags.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct TagsOut {
    tags: Vec<TagOut>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::serve::testkit::test_dir;
    use engramma_core::Confidence;
    use engramma_core::format::{At, Lang, Note, NoteType};
    use time::OffsetDateTime;

    /// A fact of these tests, born now, said by the CLI — titled, or not.
    fn fact(title: Option<&str>) -> Note {
        let now = At(OffsetDateTime::now_utc());
        Note {
            id: engramma_core::id::new_ulid().unwrap(/* t */),
            note_type: NoteType::Fact,
            title: title.map(str::to_string),
            body: "Gaia lives in Milan.".to_string(),
            tags: vec![],
            scope: None,
            lang: Some(Lang::En),
            source: "cli".to_string(),
            confidence: Confidence::Stated,
            status: Status::Active,
            valid_from: None,
            valid_to: None,
            supersedes: vec![],
            created_at: now,
            updated_at: now,
            extensions: vec![],
        }
    }

    /// v0.7.1: the note that declares a step is named by its title —
    /// `None` when it has none, when it is gone, and when the id is not
    /// one.
    #[test]
    fn a_declaring_note_is_named_by_its_title_or_not_at_all() {
        let dir = test_dir();
        let cell = Cell::create_unjudged(&dir.path().join("c.sqlite"), "c", "test")
            .unwrap(/* t */);
        let titled = fact(Some("Gaia lives in Milan"));
        let untitled = fact(None);
        for note in [&titled, &untitled] {
            cell.put_note(note, "test").unwrap(/* t */);
        }
        assert_eq!(
            title_of(&cell, &titled.id.to_string()).unwrap(/* t */),
            Some("Gaia lives in Milan".to_string())
        );
        assert_eq!(
            title_of(&cell, &untitled.id.to_string()).unwrap(/* t */),
            None,
            "a note with no title names nothing"
        );
        // gone: a well-formed id that names nothing
        assert_eq!(
            title_of(&cell, "01AAAAAAAAAAAAAAAAAAAAAAAA").unwrap(/* t */),
            None
        );
        // and what is not an id at all
        assert_eq!(title_of(&cell, "zz").unwrap(/* t */), None);
    }
}
