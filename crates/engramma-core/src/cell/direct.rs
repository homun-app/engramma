// SPDX-License-Identifier: Apache-2.0
//! Local, explicit note writes. Check the version and spend a single use
//! inside the same immediate transaction that records the signed operation.
use super::*;
use crate::grants::Action;

impl Cell {
    // Reserve a single proposal attempt before duplicate detection,
    // embeddings or automatic review can observe the input.
    pub(super) fn begin_proposal(&self, actor: &str) -> Result<Option<String>, CellError> {
        let mut inner = self.lock()?;
        if !actor.starts_with("mcp:") || inner.judge.is_none() {
            return Ok(None);
        }
        let mark = follow_grants_locked(&mut inner)?;
        let now = inner.clock.wall_ms().max(mark.0);
        let Some(index) = grants_effect::load(&inner.conn)? else {
            return Ok(None);
        };
        let Some(id) = single_proposal(&index, actor, now) else {
            return Ok(None);
        };
        if inner.conn.execute(
            "INSERT OR IGNORE INTO meta(key,value) VALUES(?1,'1')",
            [format!("direct:{id}")],
        )? != 1
        {
            return Err(CellError::Invalid("single proposal already used".into()));
        }
        Ok(Some(id))
    }

    /// Whether this local cell has committed a write against this grant.
    pub fn spent(&self, grant: &str) -> Result<bool, CellError> {
        Ok(self.lock()?.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM meta WHERE key=?1)",
            [format!("direct:{grant}")],
            |r| r.get(0),
        )?)
    }

    /// Add a fact or revise the body of an active note at the given version.
    /// Fails closed for unjudged cells, old broad grants and hidden notes.
    pub fn direct_note(
        &self,
        actor: &str,
        body: String,
        target: Option<(Ulid, i64)>,
    ) -> Result<Ulid, CellError> {
        let denied = || CellError::Invalid("direct write denied or stale version".into());
        if !actor.starts_with("mcp:")
            || body.trim().is_empty()
            || body.len() > 65536
            || self.kind()? != CellKind::Memory
        {
            return Err(denied());
        }
        let at = self.now_at()?;
        let (kind, id, payload) = if let Some((id, _)) = target {
            (
                OpKind::PatchNote,
                id,
                serde_json::json!({"id":id.to_string(),"set":{"body":body,"source":actor,"confidence":"inferred"},"updated_at":at.to_db_string()}),
            )
        } else {
            let id = crate::id::new_ulid()?;
            let note = Note {
                id,
                note_type: crate::NoteType::Fact,
                title: None,
                body,
                tags: vec![],
                scope: None,
                lang: None,
                source: actor.into(),
                confidence: crate::Confidence::Inferred,
                status: crate::Status::Active,
                valid_from: None,
                valid_to: None,
                supersedes: vec![],
                created_at: at,
                updated_at: at,
                extensions: vec![],
            };
            (
                OpKind::PutNote,
                id,
                serde_json::json!({"note":note.to_json()}),
            )
        };
        let _guard = self.write_lock.lock().map_err(|_| denied())?;
        let mut locked = self.lock()?;
        let inner = &mut *locked;
        let judge = inner.judge.clone().ok_or_else(denied)?;
        let mark = follow_grants_locked(inner)?;
        let minted = mint_ids(inner)?;
        let now = inner.clock.wall_ms().max(mark.0);
        let tx = inner
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let index = grants_effect::load(&tx)?.ok_or_else(denied)?;
        let set = &index.set;
        let subject = set.subject_of(actor, now).ok_or_else(denied)?;
        let cell = &inner.cell_name;
        if !set.permits(actor, cell, Action::Leggi, now)
            || !set.permits(actor, cell, Action::Scrivi, now)
        {
            return Err(denied());
        }
        let grants = set.in_force_at(&subject, Some(cell), now);
        let [grant] = grants.as_slice() else {
            return Err(denied());
        };
        let mode = grant.local_mode().ok_or_else(denied)?;
        if !matches!(
            (mode, target.is_some()),
            ("autonomous", _) | ("add" | "addonce", false) | ("update" | "updateonce", true)
        ) {
            return Err(denied());
        }
        if mode.ends_with("once")
            && tx.execute(
                "INSERT OR IGNORE INTO meta(key,value) VALUES(?1,'1')",
                [format!("direct:{}", grant.use_id())],
            )? != 1
        {
            return Err(denied());
        }
        if let Some((_, version)) = target {
            let sql = format!(
                "SELECT EXISTS(SELECT 1 FROM notes n WHERE n.id=?1 AND n.version=?2 AND n.status='active' AND {})",
                bin::not_in_bin("n")
            );
            if !tx.query_row(&sql, rusqlite::params![id.to_string(), version], |r| {
                r.get::<_, bool>(0)
            })? {
                return Err(denied());
            }
        }
        let (op, _) = append_local_op(
            &tx,
            &mut inner.clock,
            inner.signer.as_ref(),
            Some(&judge),
            LocalWrite {
                kind,
                note_id: Some(id),
                actor,
                payload,
                hand: Hand::Surface,
                cell,
            },
            minted,
            mark,
        )?;
        material::reconcile_after_local_write(&tx, &op)?;
        tx.commit()?;
        local_write_committed(inner, &[op]);
        Ok(id)
    }
}

pub(super) fn single_proposal(
    index: &grants_effect::Index,
    actor: &str,
    now: u64,
) -> Option<String> {
    let subject = index.set.subject_of(actor, now)?;
    index
        .set
        .in_force_at(&subject, Some(&index.cell), now)
        .into_iter()
        .find(|g| g.local_mode() == Some("proposeonce"))
        .map(|g| g.use_id().to_owned())
}
