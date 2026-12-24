// SPDX-License-Identifier: Apache-2.0

//! A document is one search unit. Its header and every live passage must
//! have current hashes for the same model, even on the lexical branch.
use super::{Cell, CellError, Inner, bin};
use crate::embed::note_hash;
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

/// Progress for active, visible content only. Never return passage bodies.
#[derive(Default)]
pub struct IndexProgress {
    /// Number of notes and whole documents.
    pub total: usize,
    /// Unavailable titles, with a flag for a superseded vector.
    pub pending: Vec<(String, bool)>,
    blocked: HashSet<String>,
}

impl IndexProgress {
    pub(crate) fn accepts(&self, n: &crate::format::Note) -> bool {
        let id = crate::docs::parse_document_id(n).unwrap_or(n.id);
        !self.blocked.contains(&id.to_string()) && !self.blocked.contains(&n.id.to_string())
    }
}

pub(crate) struct Cached {
    stamp: (i64, u64),
    model: String,
    value: Arc<IndexProgress>,
}

impl Cell {
    /// Current search coverage for the requested model, without inference.
    /// # Errors
    /// Returns an error if the cell cannot be read.
    pub fn index_progress(&self, model: &str) -> Result<Arc<IndexProgress>, CellError> {
        progress(&mut *self.lock()?, model)
    }

    /// Align this cell with a verified local archive model. A different
    /// unfinished build is derived data, never a reason to retire the live index.
    /// # Errors
    /// Returns an error if the registration cannot be committed.
    pub fn align_local_model(&self, model: &str, dim: usize) -> Result<(), CellError> {
        let _guard = self
            .write_lock
            .lock()
            .map_err(|_| CellError::Db("write lock poisoned".into()))?;
        let mut inner = self.lock()?;
        let tx = inner
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        tx.execute("DELETE FROM note_vectors WHERE model IN (SELECT model FROM embedding_models WHERE state='building' AND model<>?1)",[model])?;
        tx.execute(
            "UPDATE embedding_models SET state='retired' WHERE state='building' AND model<>?1",
            [model],
        )?;
        super::vectors::VectorTx { conn: &tx }.add_model(model, dim)?;
        tx.commit()?;
        Ok(())
    }
}

pub(crate) fn progress(inner: &mut Inner, model: &str) -> Result<Arc<IndexProgress>, CellError> {
    // data_version observes other connections, total_changes our own.
    let stamp = (
        inner
            .conn
            .query_row("PRAGMA data_version", [], |r| r.get(0))?,
        inner.conn.total_changes(),
    );
    if let Some(c) = &inner.progress
        && c.stamp == stamp
        && c.model == model
    {
        return Ok(c.value.clone());
    }
    let mut result = IndexProgress::default();
    let mut waiting = HashMap::<String, bool>::new();
    let mut titles = Vec::new();
    let mut stmt = inner.conn.prepare(&format!(
        "SELECT n.id,n.type,n.title,n.body,v.note_hash,
        CASE WHEN n.type='passage' THEN n.frontmatter_json END
        FROM notes n LEFT JOIN note_vectors v ON v.note_id=n.id AND v.model=?1 AND v.chunk=0
        WHERE n.status='active' AND {} ORDER BY n.id",
        bin::not_in_bin("n")
    ))?;
    let mut rows = stmt.query([model])?;
    while let Some(row) = rows.next()? {
        let id: String = row.get(0)?;
        let kind: String = row.get(1)?;
        let title: Option<String> = row.get(2)?;
        let body: String = row.get(3)?;
        let stored: Option<String> = row.get(4)?;
        let fresh = stored.as_deref() == Some(note_hash(model, title.as_deref(), &body).as_str());
        if kind != "passage" {
            result.total += 1;
            titles.push((
                id.clone(),
                title.filter(|t| !t.is_empty()).unwrap_or_else(|| {
                    body.lines().next().unwrap_or("").chars().take(72).collect()
                }),
            ));
        }
        if !fresh {
            let parent = if kind == "passage" {
                let fm: String = row.get(5)?;
                let json = serde_json::from_str(&fm)
                    .map_err(|e| CellError::Db(format!("invalid passage: {e}")))?;
                let note = crate::format::Note::from_json(&json)
                    .map_err(|e| CellError::Db(format!("invalid passage: {e}")))?;
                crate::docs::parse_document_id(&note).map(|p| p.to_string())
            } else {
                None
            };
            result.blocked.insert(id.clone());
            let unit = parent.unwrap_or(id);
            result.blocked.insert(unit.clone());
            *waiting.entry(unit).or_default() |= stored.is_some();
        }
    }
    result.pending = titles
        .into_iter()
        .filter_map(|(id, title)| waiting.get(&id).map(|stale| (title, *stale)))
        .collect();
    let value = Arc::new(result);
    inner.progress = Some(Cached {
        stamp,
        model: model.to_string(),
        value: value.clone(),
    });
    Ok(value)
}
