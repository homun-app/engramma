// SPDX-License-Identifier: Apache-2.0

//! v0.7.1: the overview — the numbers of the app's home. One read, plain
//! SQL over the tables the cell already has: how many living notes there
//! are (by type, and since an instant), and what the queue holds (how many
//! proposals, by whom, on which days).
//!
//! The visibility is `tags()`'s: a living note is neither a tombstone nor
//! in quarantine, and the bin's one predicate is spoken too — a copy that
//! follows a lapide is nobody's note here. The queue is `Cell::proposals`':
//! pending or reverted, and none of the bin. The two SQL texts live in
//! this module, so the other read of the home, [`Cell::islands`], counts
//! the same notes — and [`Cell::superseded_by`], no read of the home,
//! names a correction through the first of them.

use std::collections::BTreeMap;

use time::OffsetDateTime;

use crate::error::CellError;
use crate::format::At;

use super::Cell;

/// What [`Cell::overview`] answers (v0.7.1): the numbers of the app's home.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Overview {
    /// The living notes per type — the `type` column as stored, the strings
    /// [`crate::NoteType::as_str`] gives — by type name.
    pub notes_by_type: BTreeMap<String, u64>,
    /// Every living note of the cell: the sum of [`Self::notes_by_type`],
    /// read off the same statement (the two cannot disagree).
    pub notes_total: u64,
    /// The living notes born since the instant [`Cell::overview`] was asked
    /// for: `created_at` at or after it.
    pub notes_since: u64,
    /// The proposals in the queue — pending or reverted — exactly the rows
    /// [`Cell::proposals`] lists for the queue. A pending conflict copy
    /// whose original holds a lapide is in the bin, and is not counted.
    pub proposals_pending: u64,
    /// The same proposals by proposer (the propose op's actor, e.g.
    /// `mcp:claude-desktop`), by name.
    pub proposals_by_actor: BTreeMap<String, u64>,
    /// The same proposals by UTC day of `proposed_at`: one element per day
    /// from the UTC date of `since` through today's UTC date, ascending,
    /// the days without a proposal at zero. A proposal dated before
    /// `since` has no element here — it counts in
    /// [`Self::proposals_pending`] all the same. Empty when the UTC date of
    /// `since` is after today.
    pub proposals_per_day: Vec<(time::Date, u64)>,
}

/// The LIVING notes of the row `n`, as `tags()` counts them (v0.7.1): no
/// tombstone, nothing in quarantine, and the bin's one predicate
/// ([`super::bin::not_in_bin`]) — an open copy that follows a lapide is
/// not a note here either. A superseded note stays: a faded fact is still
/// a note of the memory. The two reads of the app's home —
/// [`Cell::overview`] and [`Cell::islands`] — speak this one text, so
/// their counts are the same counts; and so does [`Cell::superseded_by`],
/// which names a correction only through it.
pub(crate) fn living_notes(n: &str) -> String {
    format!(
        "{n}.status NOT IN ('quarantined', 'deleted') AND {}",
        super::bin::not_in_bin(n)
    )
}

/// The proposals IN THE QUEUE — pending or reverted, as
/// [`crate::ProposalState::in_queue`] says — and none of the bin (v0.7.1).
/// [`Cell::proposals`] hides a pending conflict copy whose original holds
/// a lapide (v0.6.7, G2: the listing's rule of the bin); the count speaks
/// the SAME rule through the same fragment
/// ([`super::bin::original_holds_lapide`]), so the two cannot differ on
/// it. Where they can: a row the listing cannot read — a state it does
/// not know, an id that is not a ULID — fails the listing, and is simply
/// not counted here.
fn queue_rows(p: &str) -> String {
    format!(
        "{p}.state IN ('pending', 'reverted')
          AND NOT (COALESCE({p}.reason, '') = 'conflitto' AND {p}.state = 'pending'
                   AND EXISTS (SELECT 1 FROM conflict_copies cc
                               WHERE cc.copy_id = {p}.note_id AND {}))",
        super::bin::original_holds_lapide("cc.original_id")
    )
}

/// `since` in the fixed form the timestamps are stored in — and exactly:
/// the smallest whole second at or after the instant. `created_at` has a
/// second of precision (a note born at second `s` IS the instant `s.000`),
/// so «born at or after `since`» asks `s >= since`, and a `since` that
/// carries a fraction of a second rounds UP: truncated, it would take in
/// the notes born in `since`'s own second, before it. The instant is read
/// as itself whatever offset it carries; the text is UTC, like the column.
fn since_text(since: OffsetDateTime) -> String {
    const SECOND: i128 = 1_000_000_000;
    // the ceiling of the seconds (a positive divisor: above the truncated
    // quotient when a fraction is left; below zero the truncation already
    // is the ceiling)
    let nanos = since.unix_timestamp_nanos();
    let mut second = nanos / SECOND;
    if nanos % SECOND > 0 {
        second += 1;
    }
    OffsetDateTime::from_unix_timestamp_nanos(second * SECOND)
        .map(|dt| At(dt).to_db_string())
        .unwrap_or_default()
}

/// The UTC day of an `At` in its stored form (`None` for a text that is
/// not one: the proposal still counts in [`Overview::proposals_pending`],
/// under no day).
fn day_of(at: &str) -> Option<time::Date> {
    At::parse(at).ok().map(|a| a.get().date())
}

impl Cell {
    /// v0.7.1: the numbers of the app's home, in one read. The notes are
    /// the LIVING ones — as [`Cell::tags`] counts them: no tombstone,
    /// nothing in quarantine, and nothing in the bin — by type and in
    /// total, and the ones born since `since`. The proposals are the
    /// QUEUE's — as [`Cell::proposals`] lists it: pending or reverted,
    /// none of the bin — in total, by proposer, and by UTC day of
    /// `proposed_at`, one element per day from the UTC date of `since`
    /// through today's (the system clock, as `search` reads its «now»).
    /// The read writes nothing.
    ///
    /// # Errors
    /// [`CellError::Db`] when the cell lock is poisoned or on SQL failure.
    pub fn overview(&self, since: OffsetDateTime) -> Result<Overview, CellError> {
        let inner = self.lock()?;
        let living = living_notes("n");

        // 1. the living notes by type: one statement gives the groups and,
        //    summed, the total
        let mut notes_by_type: BTreeMap<String, u64> = BTreeMap::new();
        {
            let mut stmt = inner.conn.prepare(&format!(
                "SELECT n.type, COUNT(*) FROM notes n
                 WHERE {living}
                 GROUP BY n.type ORDER BY n.type"
            ))?;
            let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
            for row in rows {
                let (note_type, count) = row?;
                notes_by_type.insert(note_type, u64::try_from(count).unwrap_or(0));
            }
        }
        let notes_total = notes_by_type.values().sum();

        // 2. the living notes born since. `created_at` is an `At`: UTC, a
        //    second of precision, written `YYYY-MM-DDTHH:MM:SSZ` — twenty
        //    characters, zero-padded, neither an offset nor a fraction
        //    (`At::to_db_string` is the one writer: `write_note` stores
        //    `note.created_at` through it). On that form text order IS time
        //    order, so `>=` on the text is `>=` on the instant, and no row
        //    is parsed.
        let since_text = since_text(since);
        let notes_since: u64 = u64::try_from(inner.conn.query_row(
            &format!("SELECT COUNT(*) FROM notes n WHERE {living} AND n.created_at >= ?1"),
            [&since_text],
            |r| r.get::<_, i64>(0),
        )?)
        .unwrap_or(0);

        // 3. the queue: one statement, tallied three ways
        let mut proposals_by_actor: BTreeMap<String, u64> = BTreeMap::new();
        let mut proposals_pending = 0_u64;
        let mut proposed_at: Vec<String> = Vec::new();
        {
            let mut stmt = inner.conn.prepare(&format!(
                "SELECT p.proposer, p.proposed_at FROM proposals p
                 WHERE {}
                 ORDER BY p.proposer, p.proposed_at, p.note_id",
                queue_rows("p")
            ))?;
            let rows =
                stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
            for row in rows {
                let (proposer, at) = row?;
                *proposals_by_actor.entry(proposer).or_default() += 1;
                proposals_pending += 1;
                proposed_at.push(at);
            }
        }

        // 4. the days: one element per day from the UTC date of `since`
        //    through today, then each proposal lands on its own
        let first = since.to_utc().date();
        let today = OffsetDateTime::now_utc().date();
        let mut proposals_per_day: Vec<(time::Date, u64)> = Vec::new();
        let mut day = first;
        while day <= today {
            proposals_per_day.push((day, 0));
            let Some(next) = day.next_day() else {
                break;
            };
            day = next;
        }
        for at in &proposed_at {
            let Some(date) = day_of(at) else {
                continue;
            };
            if let Ok(i) = usize::try_from((date - first).whole_days())
                && let Some((_, count)) = proposals_per_day.get_mut(i)
            {
                *count += 1;
            }
        }

        Ok(Overview {
            notes_by_type,
            notes_total,
            notes_since,
            proposals_pending,
            proposals_by_actor,
            proposals_per_day,
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::cell::Cell;
    use crate::cell::proposals::{
        DecisionAction, DecisionInput, ProposalInput, ProposalMode, ProposalsFilter, ProposeContext,
    };
    use crate::format::{At, Confidence, Note, NoteType, Status, Validity};
    use serde_json::json;
    use std::collections::BTreeMap;
    use time::{Duration, OffsetDateTime};
    use ulid::Ulid;

    /// An instant far from the wall: the notes of these tests are born
    /// there. Only the days of the queue are read from the real clock.
    fn at(day: u32) -> OffsetDateTime {
        OffsetDateTime::from_unix_timestamp(1_800_000_000 + i64::from(day) * 86_400)
            .unwrap(/* test-only */)
    }

    fn note(id: u16, title: &str, body: &str, note_type: NoteType) -> Note {
        Note {
            id: Ulid::from_string(&format!("01{:024}", id)).unwrap(/* test-only */),
            note_type,
            title: Some(title.into()),
            body: body.into(),
            tags: vec![],
            scope: None,
            lang: Some(crate::format::Lang::It),
            source: "user".into(),
            confidence: Confidence::Stated,
            status: Status::Active,
            valid_from: None,
            valid_to: None,
            supersedes: vec![],
            created_at: At(at(1)),
            updated_at: At(at(1)),
            extensions: vec![],
        }
    }

    /// A note that never counts among the living ones: external content,
    /// born in quarantine.
    fn quarantined(id: u16, body: &str) -> Note {
        let mut n = note(id, "Notizia web", body, NoteType::Fact);
        n.confidence = Confidence::External;
        n.status = Status::Quarantined;
        n.source = "import:web".into();
        n
    }

    fn setup() -> (tempfile::TempDir, Cell) {
        let dir =
            tempfile::Builder::new().prefix("engramma-test-").tempdir().unwrap(/* test-only */);
        let cell = Cell::create_unjudged(&dir.path().join("t.sqlite"), "t", "tester")
            .unwrap(/* test-only */);
        (dir, cell)
    }

    /// Open the cell to proposals, then queue `n` by `actor`. Back comes
    /// the proposed note's id.
    fn queue(cell: &Cell, n: Note, actor: &str) -> Ulid {
        cell.set_policy(json!({ "write": "propose" }), "tester")
            .unwrap(/* test-only */);
        cell.propose(
            &ProposalInput {
                note: n,
                mode: ProposalMode::New,
                client: None,
                reason: None,
            },
            actor,
            &ProposeContext::default(),
        )
        .unwrap(/* test-only */)
        .id
        .unwrap(/* test-only */)
    }

    /// The proposals [`Cell::proposals`] lists for the queue: the count of
    /// the overview must equal this number.
    fn listed_queue(cell: &Cell) -> u64 {
        cell.proposals(&ProposalsFilter::default())
            .unwrap(/* test-only */)
            .iter()
            .filter(|p| p.state.in_queue())
            .count() as u64
    }

    /// v0.7.1: the overview counts the LIVING notes — one living note
    /// counts, a tombstone does not, a note in quarantine does not (and a
    /// proposal is a quarantined note: it rides the queue, not the counts)
    /// — and the queue is counted by what it holds, by actor.
    #[test]
    fn overview_counts_live_notes_only() {
        let (_d, cell) = setup();
        cell.put_note(
            &note(
                1,
                "Claudio abita a Milano",
                "Claudio ha traslocato a Milano.",
                NoteType::Fact,
            ),
            "tester",
        )
        .unwrap(/* test-only */);
        let gone = note(
            2,
            "Gaia abitava a Roma",
            "Gaia viveva a Roma.",
            NoteType::Fact,
        );
        cell.put_note(&gone, "tester").unwrap(/* test-only */);
        cell.delete_note(&gone.id, "tester").unwrap(/* test-only */);
        cell.put_note(
            &quarantined(3, "Si dice che Claudio traslochi a Torino."),
            "tester",
        )
        .unwrap(/* test-only */);
        queue(
            &cell,
            note(4, "Proposta", "Claudio corre la maratona.", NoteType::Fact),
            "mcp:claude-code",
        );
        queue(
            &cell,
            note(5, "Proposta", "Gaia scrive in Rust.", NoteType::Fact),
            "mcp:cursor",
        );

        let o = cell.overview(at(1)).unwrap(/* test-only */);
        assert_eq!(o.notes_total, 1);
        assert_eq!(o.notes_by_type, BTreeMap::from([("fact".to_string(), 1)]));
        assert_eq!(o.proposals_pending, 2);
        assert_eq!(
            o.proposals_by_actor,
            BTreeMap::from([
                ("mcp:claude-code".to_string(), 1),
                ("mcp:cursor".to_string(), 1),
            ])
        );
        assert_eq!(o.proposals_pending, listed_queue(&cell));
    }

    /// v0.7.1: `proposals_per_day` has ONE element per day from the UTC
    /// date of `since` through today — seven days ago give eight, the days
    /// without a proposal at zero, and a proposal queued now lands in
    /// today's element. A `since` dated tomorrow has no day to show.
    #[test]
    fn overview_days_are_complete() {
        let (_d, cell) = setup();
        queue(
            &cell,
            note(1, "Proposta", "Claudio corre la maratona.", NoteType::Fact),
            "mcp:claude-code",
        );
        let proposed_on = cell.proposals(&ProposalsFilter::default())
            .unwrap(/* test-only */)[0]
            .proposed_at[..10]
            .to_string();

        // by the same clock the read will ask
        let since = OffsetDateTime::now_utc() - Duration::days(7);
        let o = cell.overview(since).unwrap(/* test-only */);
        let today = OffsetDateTime::now_utc().date();
        let first = since.date();
        let span = (today - first).whole_days();
        // seven days — eight only if the UTC midnight fell between the two
        // reads of the clock
        assert!(span == 7 || span == 8, "seven days span {span} days");
        let days = o.proposals_per_day.len();
        assert_eq!(days, usize::try_from(span + 1).unwrap(/* test-only */));
        for (i, (day, count)) in o.proposals_per_day.iter().enumerate() {
            assert_eq!(*day, first + Duration::days(i as i64));
            // every day is there, and only the day of the proposal is not empty
            assert_eq!(*count, u64::from(day.to_string() == proposed_on), "{day}");
        }
        assert_eq!(o.proposals_per_day.last().map(|(d, _)| *d), Some(today));
        assert_eq!(o.proposals_per_day.iter().map(|(_, c)| c).sum::<u64>(), 1);

        let tomorrow =
            today.next_day().unwrap(/* test-only */).midnight().assume_utc() + Duration::hours(1);
        let o = cell.overview(tomorrow).unwrap(/* test-only */);
        assert!(o.proposals_per_day.is_empty());
        // the queue is counted all the same: `since` bounds the days, not the queue
        assert_eq!(o.proposals_pending, 1);
    }

    /// v0.7.1: `notes_since` counts the LIVING notes born at or after
    /// `since` — one note before it, one after: one. The instant itself
    /// counts, a `since` with a fraction of a second is honoured to the
    /// instant, and a note in quarantine born after `since` is no living
    /// note.
    #[test]
    fn overview_counts_the_notes_born_since() {
        let (_d, cell) = setup();
        let mut older = note(
            1,
            "Claudio abitava a Roma",
            "Claudio viveva a Roma.",
            NoteType::Fact,
        );
        older.created_at = At(at(1));
        older.updated_at = At(at(1));
        let mut newer = note(
            2,
            "Claudio abita a Milano",
            "Claudio ha traslocato a Milano.",
            NoteType::Fact,
        );
        newer.created_at = At(at(5));
        newer.updated_at = At(at(5));
        let mut hidden = quarantined(3, "Si dice che Gaia traslochi a Torino.");
        hidden.created_at = At(at(9));
        hidden.updated_at = At(at(9));
        for n in [&older, &newer, &hidden] {
            cell.put_note(n, "tester").unwrap(/* test-only */);
        }

        assert_eq!(cell.overview(at(3)).unwrap(/* test-only */).notes_since, 1);
        // the boundary is inclusive: `since` at the birth instant counts the note
        assert_eq!(cell.overview(at(5)).unwrap(/* test-only */).notes_since, 1);
        // half a second later that note was born before `since`
        assert_eq!(
            cell.overview(at(5) + Duration::milliseconds(500))
                .unwrap(/* test-only */)
                .notes_since,
            0
        );
        // and before everything: every living note, the quarantined one never
        let o = cell.overview(at(0)).unwrap(/* test-only */);
        assert_eq!(o.notes_since, 2);
        assert_eq!(o.notes_total, 2);
    }

    /// v0.7.1: the queue is what is still to decide — pending, and
    /// reverted (back in the queue after a cancelled decision). An
    /// accepted or a rejected proposal is out of it, and the count stays
    /// the listing's. An accepted proposal is a living note from then on.
    #[test]
    fn overview_counts_the_queue_as_the_listing_does() {
        let (_d, cell) = setup();
        queue(
            &cell,
            note(1, "Proposta", "Claudio corre la maratona.", NoteType::Fact),
            "mcp:claude-code",
        );
        let accepted = queue(
            &cell,
            note(2, "Proposta", "Gaia corre la maratona.", NoteType::Fact),
            "mcp:cursor",
        );
        let rejected = queue(
            &cell,
            note(3, "Proposta", "Nessuno corre la maratona.", NoteType::Fact),
            "mcp:claude-code",
        );
        let reverted = queue(
            &cell,
            note(4, "Proposta", "Claudio cammina svelto.", NoteType::Fact),
            "mcp:cursor",
        );
        cell.decide(
            &accepted,
            &DecisionInput {
                action: DecisionAction::Accept { edited: None },
                reason: None,
                review: None,
            },
            "tester",
        )
        .unwrap(/* test-only */);
        cell.decide(
            &rejected,
            &DecisionInput {
                action: DecisionAction::Reject,
                reason: None,
                review: None,
            },
            "tester",
        )
        .unwrap(/* test-only */);
        let decision = cell
            .decide(
                &reverted,
                &DecisionInput {
                    action: DecisionAction::Reject,
                    reason: None,
                    review: None,
                },
                "tester",
            )
            .unwrap(/* test-only */);
        cell.revert_decision(&decision, "ripensata", "tester")
            .unwrap(/* test-only */);

        let o = cell.overview(at(1)).unwrap(/* test-only */);
        assert_eq!(o.proposals_pending, 2);
        assert_eq!(
            o.proposals_by_actor,
            BTreeMap::from([
                ("mcp:claude-code".to_string(), 1),
                ("mcp:cursor".to_string(), 1),
            ])
        );
        assert_eq!(o.proposals_pending, listed_queue(&cell));
        // the accepted proposal is a note of the memory now; the refused one stays a tombstone
        assert_eq!(o.notes_total, 1);
    }

    /// v0.7.1: a faded fact is still a note of the memory — a superseded
    /// note counts, where the search's default view does not show it.
    #[test]
    fn overview_counts_a_superseded_note() {
        let (_d, cell) = setup();
        let old = note(
            1,
            "Claudio abitava a Roma",
            "Claudio viveva a Roma.",
            NoteType::Fact,
        );
        cell.put_note(&old, "tester").unwrap(/* test-only */);
        let mut newer = note(
            2,
            "Claudio abita a Milano",
            "Claudio ha traslocato a Milano.",
            NoteType::Fact,
        );
        newer.supersedes = vec![old.id];
        newer.valid_from = Some(Validity::parse("2026-09-01").unwrap(/* test-only */));
        cell.supersede(&old.id, &newer, None, "tester")
            .unwrap(/* test-only */);

        let o = cell.overview(at(1)).unwrap(/* test-only */);
        assert_eq!(o.notes_by_type, BTreeMap::from([("fact".to_string(), 2)]));
        assert_eq!(o.notes_total, 2);
    }
}
