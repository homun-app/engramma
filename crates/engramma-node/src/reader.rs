// SPDX-License-Identifier: Apache-2.0
//! Agent reads. Only a trusted host may choose an actor or hold the Engine.
use super::*;
use engramma_core::grants::{Policy, is_cell_name, is_host_label, is_label};

fn denied() -> Error {
    transport_err("NOT_GRANTED", "read not granted")
}

#[napi]
pub struct Reader {
    handle: EngineHandle,
    actor: String,
}

type ReadWork<O> = Box<dyn FnOnce(&EngineHandle, Vec<String>) -> Result<O> + Send>;

pub struct ReadTask<O> {
    handle: EngineHandle,
    actor: String,
    requested: Option<Vec<String>>,
    single: bool,
    work: Option<ReadWork<O>>,
    _open: GateGuard,
}

pub struct Checked<O> {
    value: O,
    names: Vec<String>,
    stamp: engramma_core::grants::registry::RegistryWatch,
    policy: Arc<Policy>,
}

impl<O: napi::bindgen_prelude::ToNapiValue + napi::bindgen_prelude::TypeName + Send + 'static> Task
    for ReadTask<O>
{
    type Output = Checked<O>;
    type JsValue = O;

    fn compute(&mut self) -> Result<Self::Output> {
        let h = &self.handle;
        // Match physical names exactly, even on a case-insensitive volume.
        let mut names = CellsTask {
            root: h.root.clone(),
            _open: h.gate.enter_now()?,
        }
        .compute()?;
        names.retain(|n| {
            is_cell_name(n) && self.requested.as_ref().is_none_or(|set| set.contains(n))
        });
        let (policy, stamp) = with_registry(h, |r, now| {
            let stamp = r.watch_commits().map_err(|_| denied())?;
            r.verify_chain().map_err(|_| denied())?;
            let p = r.policy().map_err(|_| denied())?;
            let now = now.max(p.watermark_ms());
            names.retain(|n| p.may_read(&self.actor, n, now).unwrap_or(false));
            if !stamp.unchanged() {
                return Err(denied());
            }
            Ok((p, stamp))
        })?;
        names.retain(|n| regular(h, n));
        if self.single && names.len() != 1 {
            return Err(denied());
        }
        let value = self.work.take().ok_or_else(denied)?(h, names.clone())?;
        Ok(Checked {
            value,
            names,
            stamp,
            policy,
        })
    }

    fn resolve(&mut self, env: Env, out: Self::Output) -> Result<O> {
        // Also cover revocation while the result waited on the event loop.
        // Never reconstruct the policy or wait for the host mutex on JS.
        let valid = || -> Result<bool> {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|_| denied())?
                .as_millis() as u64;
            Ok(out.stamp.unchanged()
                && out.names.iter().all(|n| {
                    out.policy
                        .may_read(&self.actor, n, now.max(out.policy.watermark_ms()))
                        .unwrap_or(false)
                }))
        };
        if !valid().unwrap_or(false) {
            return Err(recode(env, denied()));
        }
        Ok(out.value)
    }
    reject_recode!();
}

fn regular(h: &EngineHandle, name: &str) -> bool {
    let Ok(path) = h.cell_path(name) else {
        return false;
    };
    if !path
        .parent()
        .is_some_and(|p| p.symlink_metadata().is_ok_and(|m| m.is_dir()))
    {
        return false;
    }
    let Ok(m) = path.symlink_metadata() else {
        return false;
    };
    #[cfg(unix)]
    if std::os::unix::fs::MetadataExt::nlink(&m) != 1 {
        return false;
    }
    m.is_file()
}

impl Reader {
    pub(super) fn bind(handle: EngineHandle, actor: String) -> Result<Self> {
        if actor.trim() != actor
            || actor.ends_with(":user")
            || !(is_host_label(&actor) || actor.strip_prefix("mcp:").is_some_and(is_label))
        {
            return Err(invalid_argument("expected an agent identity"));
        }
        Ok(Self { handle, actor })
    }
    fn task<O>(
        &self,
        env: Env,
        requested: Option<Vec<String>>,
        single: bool,
        work: ReadWork<O>,
    ) -> Result<AsyncTask<ReadTask<O>>>
    where
        O: napi::bindgen_prelude::ToNapiValue + napi::bindgen_prelude::TypeName + Send + 'static,
    {
        Ok(AsyncTask::new(ReadTask {
            handle: self.handle.clone(),
            actor: self.actor.clone(),
            requested,
            single,
            work: Some(work),
            _open: self.handle.gate.enter_now().map_err(|e| recode(env, e))?,
        }))
    }
}

fn existing(h: &EngineHandle, name: &str) -> Result<(CoreCell, CellPermits)> {
    let (cell, tracker) = h.open_tracked_cell(name, false)?;
    Ok((
        cell,
        CellPermits {
            _engine: h.gate.enter_now()?,
            _generation: tracker.enter_now()?,
        },
    ))
}

fn active(cell: &CoreCell, id: &str) -> Option<Note> {
    let id = parse_ulid(id).ok()?;
    cell.get(&id)
        .ok()
        .filter(|n| n.status == NoteStatus::Active)
}

/// Location of a passage within one saved copy. Folder links are device-local.
#[napi(object)]
pub struct PassageCitation {
    pub cell: String,
    pub passage_id: String,
    /// True when the current passage text has a recorded human correction.
    pub corrected: bool,
    pub document_id: String,
    pub document: String,
    pub page: Option<u32>,
    pub locator: Option<String>,
    pub bbox: Option<Vec<f64>>,
    pub section: Option<String>,
    pub citation: String,
}

#[napi]
impl Reader {
    #[napi(ts_return_type = "Promise<string[]>")]
    pub fn cells(&self, env: Env) -> Result<AsyncTask<ReadTask<Vec<String>>>> {
        self.task(env, None, false, Box::new(|_, names| Ok(names)))
    }
    #[napi(ts_return_type = "Promise<NoteView | null>")]
    pub fn get(
        &self,
        env: Env,
        name: String,
        id: String,
    ) -> Result<AsyncTask<ReadTask<Option<NoteView>>>> {
        self.task(
            env,
            Some(vec![name.clone()]),
            true,
            Box::new(move |h, _| {
                let (cell, _guard) = existing(h, &name)?;
                active(&cell, &id).map(|n| note_view(&cell, &n)).transpose()
            }),
        )
    }
    /// Recheck the passage and its exact parent within one authorized cell.
    #[napi(ts_return_type = "Promise<PassageCitation | null>")]
    pub fn passage_citation(
        &self,
        env: Env,
        name: String,
        id: String,
    ) -> Result<AsyncTask<ReadTask<Option<PassageCitation>>>> {
        self.task(
            env,
            Some(vec![name.clone()]),
            true,
            Box::new(move |h, _| {
                let (cell, _guard) = existing(h, &name)?;
                let Some(p) = active(&cell, &id).filter(|n| n.note_type == NoteType::Passage)
                else {
                    return Ok(None);
                };
                // Legacy title matches are ambiguous for saved copies.
                let Some(parent) = engramma_core::docs::parse_document_id(&p) else {
                    return Ok(None);
                };
                let document_id = parent.to_string();
                let Some(doc) =
                    active(&cell, &document_id).filter(|n| n.note_type == NoteType::Document)
                else {
                    return Ok(None);
                };
                let pc = cell.passage_cite(&p).map_err(cell_error)?;
                if pc.cite.document_id.as_deref() != Some(document_id.as_str())
                    || pc.cite.document != doc.display_title()
                {
                    return Ok(None);
                }
                Ok(Some(PassageCitation {
                    cell: name,
                    passage_id: p.id.to_string(),
                    corrected: engramma_core::docs::is_corrected(&p),
                    citation: format!("{} [{document_id}]", pc.citation),
                    document_id,
                    document: pc.cite.document,
                    page: pc.cite.page,
                    locator: pc.cite.locator,
                    bbox: pc
                        .cite
                        .bbox
                        .map(|b| engramma_core::docs::round_bbox(b).to_vec()),
                    section: pc.cite.section,
                }))
            }),
        )
    }

    #[napi(ts_return_type = "Promise<VersionView[]>")]
    pub fn history(
        &self,
        env: Env,
        name: String,
        id: String,
    ) -> Result<AsyncTask<ReadTask<Vec<VersionView>>>> {
        self.task(
            env,
            Some(vec![name.clone()]),
            true,
            Box::new(move |h, _| {
                let (cell, _guard) = existing(h, &name)?;
                if active(&cell, &id).is_none() {
                    return Ok(vec![]);
                }
                cell.history(&parse_ulid(&id)?)
                    .map_err(cell_error)?
                    .iter()
                    .filter(|v| v.note.status == NoteStatus::Active)
                    .map(|v| {
                        Ok(VersionView {
                            version: v.version,
                            op_id: v.op_id.to_string(),
                            note: note_view(&cell, &v.note)?,
                        })
                    })
                    .collect()
            }),
        )
    }
    #[napi(ts_return_type = "Promise<NoteView[]>")]
    pub fn list(
        &self,
        env: Env,
        name: String,
        f: Option<ListFilter>,
    ) -> Result<AsyncTask<ReadTask<Vec<NoteView>>>> {
        self.task(
            env,
            Some(vec![name.clone()]),
            true,
            Box::new(move |h, _| {
                if f.as_ref()
                    .and_then(|f| f.status.as_ref())
                    .is_some_and(|s| s.len() != 1 || s[0] != "active")
                {
                    return Err(denied());
                }
                let (cell, permits) = existing(h, &name)?;
                let mut list = ListTask {
                    cell: cell.clone(),
                    tags: f.as_ref().and_then(|f| f.tags.clone()),
                    note_type: f.as_ref().and_then(|f| f.note_type.clone()),
                    statuses: Some(vec!["active".into()]),
                    limit: f.as_ref().and_then(|f| f.limit),
                    offset: f.as_ref().and_then(|f| f.offset),
                    _open: permits,
                };
                list.compute()?
                    .iter()
                    .map(|n| note_view(&cell, n))
                    .collect()
            }),
        )
    }
    #[napi(ts_return_type = "Promise<SearchHit[]>")]
    pub fn search(
        &self,
        env: Env,
        cells: Vec<String>,
        q: SearchInput,
    ) -> Result<AsyncTask<ReadTask<Vec<SearchHit>>>> {
        self.task(
            env,
            Some(cells),
            false,
            Box::new(move |h, names| {
                if names.is_empty() {
                    return Ok(vec![]);
                }
                if q.include_quarantined.unwrap_or(false) || q.as_of.is_some() {
                    return Err(denied());
                }
                let _guards = names
                    .iter()
                    .map(|n| existing(h, n))
                    .collect::<Result<Vec<_>>>()?;
                EngineSearchTask {
                    register_model: false,
                    handle: h.clone(),
                    cells: names,
                    q,
                    _open: h.gate.enter_now()?,
                }
                .compute()
            }),
        )
    }
}
