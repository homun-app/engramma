// SPDX-License-Identifier: Apache-2.0

//! v0.7.1: the memory over the API — the routes under
//! `/api/v1/cells/{cell}` that read the cell (the numbers of the home,
//! the islands, the queue, the notes and one note, the search, the graph,
//! the timeline, the tags) and the one that writes a note (a restore).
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
//! its `status`), or through `at`, which answers the memory as it stood
//! then. The engine's `include_superseded` was tried, and changes nothing
//! there: its present view sends out a note whose validity ended, and a
//! superseded note always has a `valid_to`. No `superseded_by` travels
//! here yet — the engine has no read from an old note to the one that
//! corrected it.

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::Router;
use axum::extract::{Query, State as AxumState};
use axum::response::Response;
use axum::routing::{get, post};
use engramma_core::cell::proposals::ProposalsFilter;
use engramma_core::search::Query as SearchQuery;
use engramma_core::{Cell, CellError, Note, Overview, Status};
use time::Duration;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use ulid::Ulid;

use super::query::{self, Args};
use super::session::{APP_ACTOR, Person};
use super::{
    ApiError, HitOut, Json, NeighborOut, NoteOut, Params, ProposalOut, State, TagOut, TheCell,
    VersionOut, engine, ok,
};

// ---------------------------------------------------------------------------
// the routes
// ---------------------------------------------------------------------------

/// Routes only, under their full paths: [`super::v1`] merges them.
pub(super) fn routes() -> Router<Arc<State>> {
    Router::new()
        .route("/cells/{cell}/overview", get(overview))
        .route("/cells/{cell}/islands", get(islands))
        .route("/cells/{cell}/proposals", get(proposals))
        .route("/cells/{cell}/notes", get(notes))
        .route("/cells/{cell}/notes/{id}", get(note))
        .route("/cells/{cell}/notes/{id}/restore", post(restore))
        .route("/cells/{cell}/search", get(search))
        .route("/cells/{cell}/neighbors", get(neighbors))
        .route("/cells/{cell}/timeline", get(timeline))
        .route("/cells/{cell}/tags", get(tags))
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
async fn overview(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    _: TheCell,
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
    let overview = engine(&state.cell, move |cell| cell.overview(since)).await?;
    ok(&OverviewOut::from(overview))
}

/// The numbers of the home.
#[derive(serde::Serialize)]
struct OverviewOut {
    notes_by_type: BTreeMap<String, u64>,
    notes_total: u64,
    notes_since: u64,
    proposals_pending: u64,
    proposals_by_actor: BTreeMap<String, u64>,
    /// One element per day from `since` to today, UTC days, ascending.
    proposals_per_day: Vec<DayOut>,
}

/// One day of the queue.
#[derive(serde::Serialize)]
struct DayOut {
    /// `YYYY-MM-DD`.
    date: String,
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
async fn islands(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    _: TheCell,
    Query(query): Query<Args>,
) -> Result<Response, ApiError> {
    let limit = query::count(&query, "limit", 30, 0, 200)?;
    let islands = engine(&state.cell, move |cell| cell.islands(limit)).await?;
    ok(&IslandsOut::from(islands))
}

/// The islands of the home.
#[derive(serde::Serialize)]
struct IslandsOut {
    by_type: Vec<GroupOut>,
    by_tag: Vec<GroupOut>,
    bridges: Vec<BridgeOut>,
}

/// One island — a type or a tag — and the living notes sitting in it.
#[derive(serde::Serialize)]
struct GroupOut {
    key: String,
    count: u64,
}

/// The notes two of the listed tags share.
#[derive(serde::Serialize)]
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
async fn proposals(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    _: TheCell,
) -> Result<Response, ApiError> {
    let proposals = engine(&state.cell, |cell| {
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
#[derive(serde::Serialize)]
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
async fn notes(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    _: TheCell,
    Query(query): Query<Args>,
) -> Result<Response, ApiError> {
    let limit = query::count(&query, "limit", 50, 1, 200)?;
    let cursor = query::ulid(&query, "cursor")?;
    let filter = NotesFilter::read(&query)?;
    let (page, next) = engine(&state.cell, move |cell| list(&cell, &filter, limit, cursor)).await?;
    ok(&NotesOut {
        notes: page.iter().map(NoteOut::from).collect(),
        next_cursor: next.map(|id| id.to_string()),
    })
}

/// A page of the notes; `next_cursor` is `null` on the last one.
#[derive(serde::Serialize)]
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

/// `GET /notes/{id}`: the note and its story.
async fn note(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    _: TheCell,
    Params(path): Params<NotePath>,
) -> Result<Response, ApiError> {
    let detail = engine(&state.cell, move |cell| {
        let id = resolve(&cell, &path.id)?;
        let note = cell.get(&id).map_err(ApiError::from)?;
        let history = cell.history(&id).map_err(ApiError::from)?;
        Ok::<_, ApiError>(NoteDetailOut {
            history: history.iter().map(VersionOut::from).collect(),
            note: NoteOut::from(&note),
        })
    })
    .await?;
    ok(&detail)
}

/// A note with its story: the versions before the one it has now — what
/// a restore can bring back — the oldest first.
#[derive(serde::Serialize)]
struct NoteDetailOut {
    note: NoteOut,
    history: Vec<VersionOut>,
}

/// `{ "version": n }`: the body of a restore.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RestoreBody {
    version: i64,
}

/// `POST /notes/{id}/restore`: a previous version becomes the note again.
/// The person's act, signed `user@app`.
async fn restore(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    _: TheCell,
    Params(path): Params<NotePath>,
    Json(body): Json<RestoreBody>,
) -> Result<Response, ApiError> {
    let restored = engine(&state.cell, move |cell| {
        let id = resolve(&cell, &path.id)?;
        cell.restore(&id, body.version, APP_ACTOR)
            .map_err(ApiError::from)?;
        Ok::<_, ApiError>(id)
    })
    .await?;
    ok(&RestoredOut {
        ok: restored.to_string(),
    })
}

/// The id of the note restored.
#[derive(serde::Serialize)]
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
async fn search(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    _: TheCell,
    Query(query): Query<Args>,
) -> Result<Response, ApiError> {
    let asked = query::required(&query, "q")?.to_string();
    let at = query::rfc3339(&query, "at")?;
    let limit = query::count(&query, "limit", 20, 1, 100)?;
    let text = asked.clone();
    let hits = engine(&state.cell, move |cell| {
        // the engine's own view: no flag of ours — the words above say
        // why `include_superseded` in particular is not set
        let mut query = SearchQuery::text(text).k(limit);
        if let Some(at) = at {
            query.filters.as_of = Some(at);
        }
        cell.search(&query)
    })
    .await?;
    ok(&SearchOut {
        query: asked,
        at: at.map(|at| at.format(&Rfc3339).unwrap_or_default()),
        hits: hits.iter().map(HitOut::from).collect(),
    })
}

/// The answer of a search.
#[derive(serde::Serialize)]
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
async fn neighbors(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    _: TheCell,
    Query(query): Query<Args>,
) -> Result<Response, ApiError> {
    let entity = query::required(&query, "entity")?.to_string();
    // the count is at most 3 (the cap of `memory_neighbors`): it is a u8
    let depth = u8::try_from(query::count(&query, "depth", 1, 1, 3)?).unwrap_or(u8::MAX);
    let walked = entity.clone();
    let (steps, more) = engine(&state.cell, move |cell| {
        cell.neighbors(&walked, depth, &[], false).map(cut)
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

/// The walk around an entity.
#[derive(serde::Serialize)]
struct NeighborsOut {
    entity: String,
    depth: u8,
    steps: Vec<NeighborOut>,
    /// What each cut depth left out — absent when nothing was cut.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    more: Vec<OmittedOut>,
}

/// The steps a depth left out.
#[derive(serde::Serialize)]
struct OmittedOut {
    depth: u8,
    omitted: usize,
}

/// `GET /timeline?entity`: the notes about an entity, in the order of
/// their validity — the story of a change.
async fn timeline(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    _: TheCell,
    Query(query): Query<Args>,
) -> Result<Response, ApiError> {
    let entity = query::required(&query, "entity")?.to_string();
    let about = entity.clone();
    let notes = engine(&state.cell, move |cell| cell.timeline(&about, false)).await?;
    ok(&TimelineOut {
        entity,
        notes: notes.iter().map(|hit| NoteOut::from(&hit.note)).collect(),
    })
}

/// The timeline of an entity.
#[derive(serde::Serialize)]
struct TimelineOut {
    entity: String,
    notes: Vec<NoteOut>,
}

/// `GET /tags?prefix`: the tags with the notes that carry them; a prefix
/// takes its children along.
async fn tags(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    _: TheCell,
    Query(query): Query<Args>,
) -> Result<Response, ApiError> {
    let prefix = query::text(&query, "prefix")
        .unwrap_or_default()
        .to_string();
    let tags = engine(&state.cell, move |cell| cell.tags(&prefix, false)).await?;
    ok(&TagsOut {
        tags: tags.iter().map(TagOut::from).collect(),
    })
}

/// The tags.
#[derive(serde::Serialize)]
struct TagsOut {
    tags: Vec<TagOut>,
}
