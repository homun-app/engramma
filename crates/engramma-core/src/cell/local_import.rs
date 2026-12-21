// SPDX-License-Identifier: Apache-2.0
//! Device-local provenance and retry records. Never part of the searchable note.
use super::{Cell, CellError, Note, bin};
use crate::docs::parse_blob_meta;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

/// Input for one authorised local import. The caller serialises source and
/// registry changes until the cell transaction has committed.
pub struct LocalImport<'a> {
    pub source: &'a str,
    pub folder: &'a str,
    pub item: &'a str,
    pub label: &'a str,
    pub request: &'a str,
    pub cell: &'a str,
    pub hash: &'a str,
    pub valid: &'a dyn Fn() -> bool,
}

fn installed(db: &Connection) -> Result<bool, CellError> {
    Ok(db.table_exists(None, "local_origins")?)
}

#[derive(serde::Serialize, Debug)]
pub struct LocalVersion {
    pub folder: String,
    pub item: String,
    pub source: String,
    pub label: String,
    pub document: String,
    pub created: String,
    pub latest: bool,
}

impl Cell {
    /// Record the receipt, the origin and any new notes in one transaction.
    pub fn import_local(
        &self,
        notes: &[Note],
        actor: &str,
        input: &LocalImport<'_>,
    ) -> Result<(), CellError> {
        let Some((doc, passages)) = notes.split_first() else {
            return Err(CellError::Invalid("empty import".into()));
        };
        if actor != "user@app"
            && !actor
                .strip_prefix("mcp:")
                .is_some_and(|s| s != "user" && crate::grants::is_label(s))
            || doc.note_type != crate::format::NoteType::Document
            || parse_blob_meta(doc).is_none_or(|b| {
                b.hash != input.hash || crate::docs::short_mime_label(&b.mime) == "file"
            })
            || notes.iter().any(|n| {
                n.status != crate::Status::Quarantined
                    || n.confidence != crate::Confidence::External
                    || !n.supersedes.is_empty()
            })
            || passages.iter().any(|n| {
                n.note_type != crate::format::NoteType::Passage
                    || crate::docs::parse_document_id(n) != Some(doc.id)
            })
            || !(input.valid)()
        {
            return Err(CellError::Invalid("invalid import".into()));
        }
        self.put_checked(notes, actor, None, Some(input))
            .map(|_| ())
    }

    /// Changes only, in commit order. A restored document can occur more than once.
    pub fn local_versions(&self) -> Result<Vec<LocalVersion>, CellError> {
        let inner = self.lock()?;
        let db = &inner.conn;
        if !installed(db)? {
            return Ok(vec![]);
        }
        let sql = if db.table_exists(None, "local_versions")? {
            "SELECT v.seq,o.item,o.source,o.label,o.document,v.created,v.seq=(SELECT max(seq) FROM local_versions WHERE item=o.item),v.folder FROM local_versions v JOIN local_origins o ON o.id=v.origin"
        } else {
            "SELECT o.rowid,o.item,o.source,o.label,o.document,o.created,0,'' FROM local_origins o"
        };
        let mut stmt = db.prepare(&format!(
            "{sql} JOIN notes n ON n.id=o.document WHERE n.status='active' AND {} ORDER BY 1 DESC",
            bin::not_in_bin("n")
        ))?;
        Ok(stmt
            .query_map([], |r| {
                Ok(LocalVersion {
                    item: r.get(1)?,
                    source: r.get(2)?,
                    label: r.get(3)?,
                    document: r.get(4)?,
                    created: r.get(5)?,
                    latest: r.get(6)?,
                    folder: r.get(7)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?)
    }

    /// A replay is valid only for the same arguments and a living document.
    pub fn local_receipt(
        &self,
        actor: &str,
        request: &str,
        item: &str,
    ) -> Result<Option<(Value, String)>, CellError> {
        let inner = self.lock()?;
        let db = &inner.conn;
        if !installed(db)? {
            return Ok(None);
        }
        let sql = format!(
            "SELECT r.item,r.receipt,r.hash, n.id FROM local_receipts r
            LEFT JOIN notes n ON n.id=r.document AND n.status='active' AND {}
            WHERE r.actor=?1 AND r.request=?2",
            bin::not_in_bin("n")
        );
        let row = db
            .query_row(&sql, params![actor, request], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, Option<String>>(3)?,
                ))
            })
            .optional()?;
        let Some((key, receipt, hash, id)) = row else {
            return Ok(None);
        };
        if key != item || id.is_none() || !crate::blobs::is_valid_hash(&hash) {
            return Err(CellError::Invalid("conflict".into()));
        }
        Ok(Some((
            serde_json::from_str(&receipt).map_err(|_| CellError::Invalid("receipt".into()))?,
            hash,
        )))
    }

    /// For the local owner only.
    pub fn local_origins(&self) -> Result<Vec<Value>, CellError> {
        let inner = self.lock()?;
        let db = &inner.conn;
        if !installed(db)? {
            return Ok(Vec::new());
        }
        let mut stmt = db.prepare(&format!(
            "SELECT o.id,o.document,o.source,o.label,o.actor,o.created
            FROM local_origins o JOIN notes n ON n.id=o.document WHERE n.status='active' AND {}
            ORDER BY o.rowid",
            bin::not_in_bin("n")
        ))?;
        let rows=stmt.query_map([],|r|Ok(json!({"origin_id":r.get::<_,String>(0)?,"document_id":r.get::<_,String>(1)?,
            "source":r.get::<_,String>(2)?,"label":r.get::<_,String>(3)?,"actor":r.get::<_,String>(4)?,"acquired_at":r.get::<_,String>(5)?})))?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }
}

pub(super) fn purge(db: &Connection, id: &str) -> Result<(), CellError> {
    if installed(db)? {
        if db.table_exists(None, "local_versions")? {
            // Keep a gap so forgetting the head cannot promote an older copy.
            db.execute("UPDATE local_versions SET origin=NULL,folder='' WHERE origin IN (SELECT id FROM local_origins WHERE document=?1)",[id])?;
            db.execute("DELETE FROM local_versions WHERE origin IS NULL AND NOT EXISTS(SELECT 1 FROM local_origins WHERE item=local_versions.item AND document<>?1)",[id])?;
        }
        db.execute("DELETE FROM local_origins WHERE document=?1", [id])?;
        // Reserve the request key, but erase the old response and content digests.
        db.execute(
            "UPDATE local_receipts SET item='',receipt='',hash='',document='' WHERE document=?1",
            [id],
        )?;
    }
    Ok(())
}

impl LocalImport<'_> {
    /// Under BEGIN IMMEDIATE. Return true when no document write is needed.
    pub(super) fn record(
        &self,
        db: &Connection,
        actor: &str,
        notes: &[Note],
    ) -> Result<bool, CellError> {
        db.execute_batch("CREATE TABLE IF NOT EXISTS local_origins(
            id TEXT PRIMARY KEY,document TEXT NOT NULL,source TEXT NOT NULL,item TEXT NOT NULL,
            label TEXT NOT NULL,actor TEXT NOT NULL,created TEXT DEFAULT CURRENT_TIMESTAMP,
            UNIQUE(document,item));
            CREATE TABLE IF NOT EXISTS local_receipts(actor TEXT,request TEXT,item TEXT,document TEXT,
            hash TEXT,receipt TEXT,PRIMARY KEY(actor,request));")?;
        if !db.table_exists(None, "local_versions")? {
            db.execute_batch("CREATE TABLE local_versions(seq INTEGER PRIMARY KEY,item TEXT NOT NULL,origin TEXT,folder TEXT NOT NULL DEFAULT '',created TEXT DEFAULT CURRENT_TIMESTAMP);
              CREATE INDEX local_version_item ON local_versions(item,seq);
              INSERT INTO local_versions(item,origin,created) SELECT item,id,created FROM local_origins ORDER BY rowid;
              INSERT INTO local_versions(item,origin) SELECT item,NULL FROM local_origins GROUP BY item HAVING COUNT(*)>1;")?;
        }
        let sql = format!(
            "SELECT n.frontmatter_json,n.body FROM notes n WHERE n.type='document'
             AND n.status='active' AND {} AND instr(n.frontmatter_json,'{}')>0",
            bin::not_in_bin("n"),
            self.hash
        );
        if !crate::blobs::is_valid_hash(self.hash) {
            return Err(CellError::Invalid("hash".into()));
        }
        let existing = crate::docs::load_notes_by_sql(db, &sql)?
            .into_iter()
            .find(|n| parse_blob_meta(n).is_some_and(|b| b.hash == self.hash));
        let doc = existing.as_ref().unwrap_or(&notes[0]).id.to_string();
        let added = db.execute(
            "INSERT INTO local_origins(id,document,source,item,label,actor)
             VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(document,item) DO NOTHING",
            params![
                crate::id::new_ulid()?.to_string(),
                doc,
                self.source,
                self.item,
                self.label,
                actor
            ],
        )?;
        let origin: String = db.query_row(
            "SELECT id FROM local_origins WHERE document=?1 AND item=?2",
            params![doc, self.item],
            |r| r.get(0),
        )?;
        db.execute("INSERT INTO local_versions(item,origin,folder) SELECT ?1,?2,?3 WHERE (SELECT origin FROM local_versions WHERE item=?1 ORDER BY seq DESC LIMIT 1) IS NOT ?2",params![self.item,origin,self.folder])?;
        let status = if existing.is_none() {
            "stored"
        } else if added == 1 {
            "origin_added"
        } else {
            "already_present"
        };
        let count = if let Some(d) = existing.as_ref() {
            let sql = format!(
                "SELECT n.frontmatter_json,n.body FROM notes n WHERE n.type='passage' AND n.status='active' AND {} AND instr(n.frontmatter_json,'{}')>0",
                bin::not_in_bin("n"),
                d.id
            );
            crate::docs::load_notes_by_sql(db, &sql)?
                .iter()
                .filter(|n| crate::docs::passage_belongs_to_doc(n, d))
                .count()
        } else {
            notes.len() - 1
        };
        let text = if count == 0 {
            "none"
        } else if crate::docs::parse_pages_without_text(existing.as_ref().unwrap_or(&notes[0]))
            .is_empty()
        {
            "available"
        } else {
            "partial"
        };
        let receipt = json!({"status":status,"cell":self.cell,"document_id":doc,"origin_id":origin,
             "request_id":self.request,"original":"local","passages":count,"text":text});
        db.execute(
            "INSERT INTO local_receipts VALUES(?1,?2,?3,?4,?5,?6)",
            params![
                actor,
                self.request,
                self.item,
                doc,
                self.hash,
                receipt.to_string()
            ],
        )?;
        Ok(existing.is_some())
    }
}
