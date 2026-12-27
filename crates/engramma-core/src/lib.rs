// SPDX-License-Identifier: Apache-2.0

//! Engramma core: note format, cells, change log, search, embedding
//! contract (v0.2).

pub mod blobs;
pub mod cell;
pub mod consolidation;
pub mod docs;
pub mod embed;
pub mod error;
pub mod format;
pub mod grants;
pub mod graph;
pub mod hlc;
pub mod id;
pub mod port;
pub mod private;
pub mod review;
pub mod root;
pub mod search;
pub mod text;
pub mod vector;

pub use blobs::{BlobError, BlobRef};
pub use cell::{
    Cell, CellKind, DERIVED_RULES, NotePatch, PurgeReport, PutReport, ResolveKeep, VaultFile,
    VaultView, VerifyReport, Waiting, snapshot_of,
};
pub use cell::{EmbedPendingReport, ModelCoverage, ModelRow, ModelState};
// v0.7.1: the numbers of the app's home — `Cell::overview`'s answer (the
// islands of `Cell::islands` are `search::Islands`, exported below).
pub use cell::overview::Overview;
// v0.5 (P1): proposals, decisions, rollback.
pub use cell::proposals::{
    DecisionAction, DecisionInput, DecisionRow, DecisionState, DecisionsFilter, ProposalInput,
    ProposalMode, ProposalOutcome, ProposalRow, ProposalState, ProposalStatus, ProposalsFilter,
    RevertFilter, RevertOutcome, RevertReport, ReviewMeta,
};
pub use consolidation::{Candidate, CandidateKind, Consolidation};
pub use embed::{Embedder, TextKind};
pub use error::{CellError, EmbedError, FormatError, PortError, SearchError};
pub use format::{Confidence, Lang, Note, NoteType, ParseMode, Status, Validity};
// v0.7.0: actors and grants (DESIGN § 8.7).
pub use grants::registry::{GrantRegistry, Members, PolicyHandle, ToolKey, ToolRow};
pub use grants::{
    Act, ActBody, ActKind, Action, Followed, GrantsError, Judge, Policy, Projection, Set, Subject,
    Verdict,
};
pub use hlc::{Hlc, HlcClock};
pub use port::{export, import_cell, import_obsidian};
pub use root::{RootCells, RootGrants};
pub use search::{
    Bridge, CosNorm, Explain, Filters, Fusion, GraphExplain, GraphOverride, GraphPolicy,
    GraphSeeding, Hit, Island, Islands, Mode, Query, SearchOutcome, Semantic, Weights,
};
pub use vector::{FlatI8, IndexHit, IndexRow, VectorIndex};

#[cfg(test)]
mod setup_checks {
    /// The bundled SQLite must have FTS5 (the text index depends on it).
    #[test]
    fn bundled_sqlite_has_fts5() {
        let c = rusqlite::Connection::open_in_memory().unwrap(/* test-only */);
        c.execute_batch(
            "CREATE VIRTUAL TABLE t USING fts5(x, tokenize='unicode61 remove_diacritics 2');",
        )
        .unwrap(/* test-only */);
    }
}
