// SPDX-License-Identifier: Apache-2.0

//! Typed errors for the whole crate. No panic ever crosses the API.

use std::path::PathBuf;

/// Errors returned by the format parser and serialiser.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum FormatError {
    /// The file does not start with a frontmatter delimiter.
    #[error("frontmatter not found: the file must start with a `---` line")]
    NoFrontmatter,
    /// The YAML header is malformed.
    #[error("invalid YAML in frontmatter: {0}")]
    Yaml(String),
    /// The YAML header uses constructs outside the restricted model.
    #[error("unsupported YAML construct in frontmatter: {0}")]
    UnsupportedYaml(String),
    /// A field value is not valid.
    #[error("invalid value for `{field}`: {message}")]
    Field {
        /// Field name.
        field: &'static str,
        /// Human-readable explanation.
        message: String,
    },
    /// A required field is missing.
    #[error("missing required field `{0}`")]
    MissingField(&'static str),
    /// Unknown key without the `x-` prefix in strict mode.
    #[error("unknown key `{0}` (only `x-` keys may be extended)")]
    UnknownKey(String),
    /// A relation line in `## Relations` does not follow the spec syntax.
    #[error("invalid relation line `{0}`: {1}")]
    RelationLine(String, String),
}

/// Errors returned by the cell (storage, log, operations).
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum CellError {
    /// SQLite failure.
    #[error("database error: {0}")]
    Db(String),
    /// The requested note does not exist.
    #[error("note {0} not found")]
    NoteNotFound(String),
    /// The requested entity does not exist.
    #[error("entity {0} not found")]
    EntityNotFound(String),
    /// The requested note version does not exist.
    #[error("version {1} of note {0} not found")]
    VersionNotFound(String, i64),
    /// The operation violates an invariant (e.g. quarantine rules).
    #[error("invalid operation: {0}")]
    Invalid(String),
    /// The cell file is not a cell (bad schema, not a database, …).
    #[error("not an engramma cell: {0}")]
    NotACell(String),
    /// I/O failure.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    /// The hash chain does not verify.
    #[error("log verification failed at seq {0}: {1}")]
    BadHash(i64, String),
    /// Replaying the log produced a different state.
    #[error("replay mismatch: {0}")]
    ReplayMismatch(String),
    /// The requested changes sit under the latest compaction snapshot: the
    /// payloads are gone, a replica restarts from the snapshot (DESIGN §4.3).
    #[error("ops below seq {snapshot_seq} were compacted: restart from the snapshot")]
    Compacted { snapshot_seq: i64 },
    /// v0.5 (P0): the cell's schema is NEWER than this binary knows. An older
    /// binary must refuse to open (let alone migrate) a cell a newer one
    /// wrote: it would write under tables it does not know and the derived
    /// state would diverge from the log. The cell is left untouched.
    #[error(
        "the cell schema is newer than this binary: schema version {found}, \
             this binary supports up to {supported} — upgrade Engramma first"
    )]
    SchemaTooNew {
        /// Schema version found in the cell.
        found: i64,
        /// Highest schema version this binary understands.
        supported: i64,
    },
    /// v0.5 (P1): the operation would land over a later correction — a
    /// `revert_decision` whose note (or supersede target) was touched by a
    /// later operation. The message names the operations in the way.
    #[error("conflict: {0}")]
    Conflict(String),
    /// v0.6.9 (I1): the write touches an id the set holds a PURGE of.
    /// «Forgotten forever» means the id does not come back: every local
    /// write that has it as its object is refused (the arrival and the
    /// replay keep the v0.6.7 rule — the purge dominates the set, the
    /// operation rests redacted); to write similar content again takes a
    /// NEW note, with a new id. The message carries the id.
    #[error("note {0} is purged: that id never comes back — write a new note")]
    NotePurged(String),
    /// v0.6.18 (F3): a supersede acceptance whose target a LATER
    /// correction (or a delete) already closed — the rule of a git merge:
    /// a correction is worth against the version it corrected. Two
    /// accepts of the same note used to leave two active versions of the
    /// same fact. The proposal stays in the queue: reject it, or propose
    /// again against the note that now carries the fact. v0.6.18 (the
    /// chain family): also an accept over a proposal still in the queue,
    /// over a quarantined target a standing correction closed, or of a
    /// proposal a standing correction already corrected — `target` is
    /// then the note that is not the current version.
    #[error(
        "the target {target} is no longer active: closed by {closed_by} — \
         reject this proposal or propose again against {closed_by}"
    )]
    StaleTarget {
        /// The closed target the proposal pointed at.
        target: String,
        /// The note that now carries the fact — the active head of the
        /// target's supersede chain — or the target itself when a
        /// tombstone closed it.
        closed_by: String,
    },
    /// v0.6.22 (tappa 5): a LOCAL body write on a proposal that was
    /// refused. The refusal is the proposal's lapide, and the way back
    /// is the revert of that decision — a human's word, never a text: a
    /// write does not bring the proposal back. The write used to answer
    /// Ok and land nowhere. The same write, written where the proposal
    /// was still in the queue, arrives where it was refused and stays
    /// in the log without effect — like every operation the context
    /// does not allow.
    #[error(
        "the proposal {proposal} was refused: a write does not bring it back — \
         the decision stands, and reverting it returns the proposal to the queue"
    )]
    ProposalRejected {
        /// The refused proposal the write named.
        proposal: String,
    },
    /// v0.7.0 (DESIGN § 8.7): the operation is not granted to its actor on
    /// the cell — refused at CREATION, before anything is written, with the
    /// stable code `NOT_GRANTED`. `has_proponi`: the caller holds `proponi`
    /// there, and the words say the way (no conversion at creation, D4).
    #[error(
        "not granted: `{actor}` may not `{action}` on cell `{cell}` — {words}{hint}",
        hint = if *has_proponi { " (you hold `proponi` on the cell: use `propose`)" } else { "" }
    )]
    NotGranted {
        /// Who asked.
        actor: String,
        /// Where.
        cell: String,
        /// What.
        action: String,
        /// Why nothing covers it.
        words: String,
        /// The caller holds `proponi` on the cell.
        has_proponi: bool,
    },
    /// v0.7.0: the actor is one the ENGINE signs with (`engramma:repair`,
    /// `reviewer:<x>`): a surface that declares it is refused as a usage
    /// error — never `NOT_GRANTED`, which is about a permission.
    #[error("the actor `{0}` is reserved for the engine: a surface never declares it")]
    ReservedActor(String),
    /// v0.7.0 (tappa 3): the actor looks like a person and is not one —
    /// `user:x`, which is neither of the human class (`user`, `<x>:user`,
    /// `user@<x>`) nor a tool: an agent's label like any other, that would
    /// fall in silence among the agents. A surface that declares it answers
    /// a usage error — never `NOT_GRANTED`, which is about a permission.
    #[error(
        "the actor `{0}` is not of the human class — the class is `user`, \
         `<something>:user` or `user@<something>`; an agent's label is anything else, \
         and this one would be judged as an agent's: name the person, or the agent \
         as an agent"
    )]
    NotHumanClass(String),
    /// v0.7.0: the grants judge could not evaluate (the set does not
    /// validate, a request does not build). An error of the engine, never a
    /// refusal: a judge that cannot speak must not look like a closed door.
    #[error("the grants judge failed: {0}")]
    Judge(String),
}

/// Errors returned by import/export.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum PortError {
    /// I/O failure.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    /// The folder is not a valid Engramma export.
    #[error("not an engramma export: {0}")]
    NotAnExport(String),
    /// A note file could not be parsed.
    #[error("{path}: {source}")]
    Note {
        /// File that failed.
        path: PathBuf,
        /// Underlying parse failure.
        #[source]
        source: FormatError,
    },
    /// A cell-level failure while importing.
    #[error("cell error: {0}")]
    Cell(#[from] CellError),
}

/// Errors returned by search.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum SearchError {
    /// SQLite failure.
    #[error("database error: {0}")]
    Db(String),
    /// Bad query parameters.
    #[error("invalid query: {0}")]
    Invalid(String),
}

impl From<rusqlite::Error> for CellError {
    fn from(e: rusqlite::Error) -> Self {
        CellError::Db(e.to_string())
    }
}

impl From<rusqlite::Error> for SearchError {
    fn from(e: rusqlite::Error) -> Self {
        SearchError::Db(e.to_string())
    }
}

/// Errors returned by embedding (the trait lives in `engramma-core`, the
/// implementations in `engramma-embed`).
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum EmbedError {
    /// The model files are missing from the local cache (run `engramma model pull`).
    #[error("embedding model missing: {0}")]
    ModelMissing(String),
    /// The model is present but unusable (bad hash, bad config, wrong shapes).
    #[error("bad embedding model: {0}")]
    BadModel(String),
    /// A remote embedder failed (transport, HTTP status, malformed response).
    #[error("embedding endpoint error: {0}")]
    Remote(String),
    /// An embedding came back with the wrong dimension.
    #[error("embedding dimension mismatch: expected {expected}, got {got}")]
    Dimension {
        /// Expected dimension.
        expected: usize,
        /// Received dimension.
        got: usize,
    },
}

/// Result alias for format parsing.
pub type FormatResult<T> = Result<T, FormatError>;
