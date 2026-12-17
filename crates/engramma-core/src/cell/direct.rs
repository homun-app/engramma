// SPDX-License-Identifier: Apache-2.0
//! Local, explicit note writes. Check the version and spend a single use
//! inside the same immediate transaction that records the signed operation.
use super::*;
use crate::grants::Action;

impl Cell {
    // A second local fence survives replacement of the cell file. A failure
    // after reservation can cost a use, never make a second one available.
    fn marker(&self, id: &str) -> Result<PathBuf, CellError> {
        let root =
            cell_root_dir(&self.path).ok_or_else(|| CellError::Invalid("missing root".into()))?;
        Ok(root
            .join(".single-use")
            .join(blake3::hash(id.as_bytes()).to_hex().as_str()))
    }
    fn reserve(&self, id: &str) -> Result<(), CellError> {
        let path = self.marker(id)?;
        std::fs::create_dir_all(
            path.parent()
                .ok_or_else(|| CellError::Invalid("missing root".into()))?,
        )?;
        std::fs::File::create_new(path)?.sync_all()?;
        Ok(())
    }

    /// Claim one local read before resolving any data, including misses.
    pub fn claim_read(&self, id: &str) -> Result<(), CellError> {
        self.reserve(id)?;
        if self.lock()?.conn.execute(
            "INSERT OR IGNORE INTO meta(key,value) VALUES(?1,'1')",
            [format!("direct:{id}")],
        )? != 1
        {
            return Err(CellError::Invalid("read already used".into()));
        }
        Ok(())
    }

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
        self.reserve(&id)?;
        if inner.conn.execute(
            "INSERT OR IGNORE INTO meta(key,value) VALUES(?1,'1')",
            [format!("direct:{id}")],
        )? != 1
        {
            return Err(CellError::Invalid("single proposal already used".into()));
        }
        Ok(Some(id))
    }

    /// Whether a local attempt or committed write has consumed this grant.
    pub fn spent(&self, grant: &str) -> Result<bool, CellError> {
        Ok(self.marker(grant)?.try_exists()?
            || self.lock()?.conn.query_row(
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
        self.change_note(actor, body, target, false)
    }

    /// Owner recovery of the reviewed version immediately preceding a local deletion.
    pub fn recover_trashed(&self, id: Ulid, version: i64) -> Result<(), CellError> {
        self.execute(
            OpKind::SetStatus,
            Some(id),
            "user@recover",
            serde_json::json!({
                "id":id.to_string(),"status":"active","previous_version":version,
                "updated_at":self.now_at()?.to_db_string()
            }),
        )
    }

    /// Move an active note to the recoverable bin at its reviewed version.
    pub fn trash_note(&self, actor: &str, id: Ulid, version: i64) -> Result<(), CellError> {
        self.change_note(actor, String::new(), Some((id, version)), true)
            .map(|_| ())
    }

    fn change_note(
        &self,
        actor: &str,
        body: String,
        target: Option<(Ulid, i64)>,
        trash: bool,
    ) -> Result<Ulid, CellError> {
        let denied = || CellError::Invalid("direct write denied or stale version".into());
        if !actor.starts_with("mcp:")
            || (!trash && body.trim().is_empty())
            || body.len() > 65536
            || self.kind()? != CellKind::Memory
        {
            return Err(denied());
        }
        let at = self.now_at()?;
        let (kind, id, payload) = if trash {
            let (id, _) = target.ok_or_else(denied)?;
            (
                OpKind::DeleteNote,
                id,
                serde_json::json!({"id":id.to_string(),"updated_at":at.to_db_string()}),
            )
        } else if let Some((id, _)) = target {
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
        let cell = &inner.cell_name;
        let requested = if trash {
            Action::Cestina
        } else if target.is_some() {
            Action::Aggiorna
        } else {
            Action::Aggiungi
        };
        let (grant, action) = set
            .direct_grant(actor, cell, requested, now)
            .ok_or_else(denied)?;
        let single = grant.single_action(now) == Some(action);
        if single
            && tx.execute(
                "INSERT OR IGNORE INTO meta(key,value) VALUES(?1,'1')",
                [format!("direct:{}", grant.use_id())],
            )? != 1
        {
            return Err(denied());
        }
        if let Some((_, version)) = target {
            let sql = format!(
                "SELECT EXISTS(SELECT 1 FROM notes n WHERE n.id=?1 AND n.version=?2 AND n.status='active' AND (?3=0 OR n.confidence!='external') AND {})",
                bin::not_in_bin("n")
            );
            if !tx.query_row(
                &sql,
                rusqlite::params![id.to_string(), version, trash],
                |r| r.get::<_, bool>(0),
            )? {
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
        if single {
            self.reserve(grant.use_id())?;
        }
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
    index.set.proposal_ticket(actor, &index.cell, now)
}

impl crate::grants::Set {
    /// Resolve exactly the same grant for inspection and for a direct write.
    pub fn direct_grant(
        &self,
        actor: &str,
        cell: &str,
        requested: Action,
        now: u64,
    ) -> Option<(&crate::grants::Grant, Action)> {
        if !matches!(
            requested,
            Action::Cestina | Action::Aggiungi | Action::Aggiorna
        ) {
            return None;
        }
        let subject = self.subject_of(actor, now)?;
        if !self.permits(actor, cell, Action::Leggi, now) {
            return None;
        }
        let grants = self.in_force_at(&subject, Some(cell), now);
        // Read and the requested action may come from separate acts.
        // Never infer a new capability from a generic legacy write.
        let (grant, action) = if self.permits(actor, cell, requested, now) {
            let mut matching = grants.iter().copied().filter(|g| {
                g.actions_at(now, Some(cell))
                    .is_some_and(|a| a.contains(&requested))
            });
            let grant = matching.next()?;
            if matching.next().is_some() {
                return None;
            }
            (grant, requested)
        } else {
            let [grant] = grants.as_slice() else {
                return None;
            };
            if requested == Action::Cestina
                || !self.permits(actor, cell, Action::Scrivi, now)
                || !matches!(
                    (grant.local_mode(), requested == Action::Aggiorna),
                    (Some("autonomous"), _)
                        | (Some("add" | "addonce"), false)
                        | (Some("update" | "updateonce"), true)
                )
            {
                return None;
            }
            (*grant, Action::Scrivi)
        };
        Some((grant, action))
    }

    /// The use marker checked before a proposal attempt.
    pub fn proposal_ticket(&self, actor: &str, cell: &str, now: u64) -> Option<String> {
        let subject = self.subject_of(actor, now)?;
        self.in_force_at(&subject, Some(cell), now)
            .into_iter()
            .find(|g| g.local_mode() == Some("proposeonce"))
            .map(|g| g.use_id().to_owned())
    }
}
