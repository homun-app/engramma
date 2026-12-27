// SPDX-License-Identifier: Apache-2.0

//! `--follow-grants`: the memories of a stdio server are the ones the
//! person gives its identity, read at every call instead of at the start.
//!
//! `--cells` was read once, so a memory given to a connected assistant was
//! there only after a restart, while a revocation closed at once. Following
//! is asked for by the entry (`connect` writes it): without the flag
//! `--cells` stays the limit it always was, and an entry written by hand
//! never grows by itself.
//!
//! Nothing is decided here: the registry says what the identity holds, and
//! every tool judges again on the cell it opens.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use engramma_core::cell::conflicts::{ActorClass, classify_actor};
use engramma_core::cell::ops::Signer;
use engramma_core::grants::Policy;
use engramma_core::{Action, Cell, CellKind, Judge, RootCells};

use crate::grants::Grants;

/// Which file a cell is: one made again under the same name is another.
/// The birth alone may be missing, or the same twice; the inode alone may
/// be used again.
#[derive(PartialEq, Eq)]
struct FileId {
    born: Option<SystemTime>,
    #[cfg(unix)]
    inode: (u64, u64),
}

impl FileId {
    /// `None`: there is no such file.
    fn of(path: &Path) -> Option<Self> {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        let m = std::fs::metadata(path).ok()?;
        Some(Self {
            born: m.created().ok(),
            #[cfg(unix)]
            inode: (m.dev(), m.ino()),
        })
    }
}

/// An open cell, with the file it was opened on.
struct Opened {
    file: FileId,
    cell: Cell,
}

/// What a following server keeps between two calls.
pub(crate) struct Follow {
    cells: RootCells,
    grants: Grants,
    /// `mcp:<label>`.
    actor: String,
    /// The direct surface signs what it writes with this device.
    signer: Option<Arc<dyn Signer>>,
    /// The cells of `--cells`: they stay addressable without a grant, so
    /// that a refusal says why, and every tool refuses on its own.
    start: Vec<String>,
    opened: Mutex<HashMap<String, Opened>>,
}

/// The cells of `root` that `actor` reaches now through a following server,
/// by name. A folder that cannot be read gives none, and so does an actor of
/// the human class, whom the registry never limits.
pub fn reachable(root: &Path, policy: &Policy, actor: &str, now: u64) -> Vec<String> {
    if classify_actor(actor) == ActorClass::Human {
        return Vec::new();
    }
    let mut names = engramma_core::root::cell_names(root).unwrap_or_else(|e| {
        eprintln!("engramma-mcp: the cells of the root: {e}");
        Vec::new()
    });
    names.retain(|name| {
        engramma_core::grants::is_cell_name(name) && reaches(policy, actor, name, now)
    });
    names
}

/// Whether `actor` may do something through this server on `cell` now.
/// The permission to create a cell alone opens nothing.
fn reaches(policy: &Policy, actor: &str, cell: &str, now: u64) -> bool {
    policy.may_read(actor, cell, now).unwrap_or(false)
        || proposes(policy, actor, cell, now)
        || crate::read_ticket(policy, actor, cell, now).is_some()
}

fn proposes(policy: &Policy, actor: &str, cell: &str, now: u64) -> bool {
    policy
        .judge_cached(actor, cell, Action::Proponi, now)
        .is_ok_and(|v| v.permits())
}

impl Follow {
    pub(crate) fn new(
        root: &Path,
        grants: &Grants,
        actor: String,
        signer: Option<Arc<dyn Signer>>,
        start: Vec<String>,
    ) -> Self {
        Self {
            start,
            cells: RootCells::new(root, grants.handle.as_judge()),
            grants: grants.clone(),
            actor,
            signer,
            opened: Mutex::new(HashMap::new()),
        }
    }

    /// The cells the identity reaches now. A registry that cannot be read
    /// opens nothing.
    fn reachable(&self) -> Vec<String> {
        self.grants
            .handle
            .current()
            .map(|p| {
                reachable(
                    self.cells.root(),
                    &p,
                    &self.actor,
                    self.grants.handle.now_ms(),
                )
            })
            .unwrap_or_default()
    }

    /// Those that are readable now, for the words of the server.
    pub(crate) fn readable(&self) -> Vec<String> {
        let Ok(policy) = self.grants.handle.current() else {
            return Vec::new();
        };
        let now = self.grants.handle.now_ms();
        let mut names = self.reachable();
        names.retain(|name| policy.may_read(&self.actor, name, now).unwrap_or(false));
        names
    }

    /// Whether the identity may propose anywhere now.
    pub(crate) fn may_propose(&self) -> bool {
        let Ok(policy) = self.grants.handle.current() else {
            return false;
        };
        let now = self.grants.handle.now_ms();
        self.reachable()
            .iter()
            .any(|name| proposes(&policy, &self.actor, name, now))
    }

    /// Bring `cells` and `write` up to this moment: the reachable cells
    /// that are not there yet are opened, what is no longer reachable is
    /// let go, and a cell made again is opened again, the ones of the start
    /// too. A cell that does not open is left out, and the others are
    /// served.
    pub(crate) fn extend(
        &self,
        cells: &mut HashMap<String, Cell>,
        write: Option<&mut Vec<String>>,
    ) {
        let names = self.reachable();
        let mut opened = self
            .opened
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        cells.clear();
        opened.retain(|name, _| names.contains(name) || self.start.contains(name));
        for name in names.iter().chain(&self.start) {
            if cells.contains_key(name) {
                continue;
            }
            let Some(file) = FileId::of(&self.cells.path(name)) else {
                opened.remove(name);
                continue;
            };
            if opened.get(name).is_none_or(|held| held.file != file) {
                opened.remove(name);
                match self.open(name) {
                    Ok(cell) => {
                        opened.insert(name.clone(), Opened { file, cell });
                    }
                    Err(e) => eprintln!("engramma-mcp: cell {name}: {e}"),
                }
            }
            if let Some(held) = opened.get(name) {
                cells.insert(name.clone(), held.cell.clone());
            }
        }
        drop(opened);
        let Some(write) = write else { return };
        let Ok(policy) = self.grants.handle.current() else {
            return;
        };
        let now = self.grants.handle.now_ms();
        for name in names {
            if !write.contains(&name)
                && proposes(&policy, &self.actor, &name, now)
                && cells
                    .get(&name)
                    .is_some_and(|c| matches!(c.kind(), Ok(CellKind::Memory)))
            {
                write.push(name);
            }
        }
    }

    fn open(&self, name: &str) -> Result<Cell, engramma_core::CellError> {
        let cell = self.cells.open_name(name)?;
        if let Some(signer) = &self.signer {
            cell.set_signer(Arc::clone(signer))?;
        }
        Ok(cell)
    }
}
