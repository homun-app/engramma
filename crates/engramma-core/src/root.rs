// SPDX-License-Identifier: Apache-2.0

//! v0.7.0 (DESIGN § 8.7): a data-root — its registry of the grants and
//! THE FACTORY OF ITS CELLS.
//!
//! Who opens a cell of a root opens it with the judge of that root, always.
//! Until the tappa 2 the arming was a point per surface — `set_judge` after
//! `Cell::open` in the CLI, in the MCP, in the binding — and out of those
//! points five openings stayed without a judge (`init`, `cell create`,
//! `cell drop`, the two of the sync); none lost a refusal, because all of
//! them wrote as the owner, but each was a place to forget. Now the naked
//! openings say what they are ([`Cell::open_unjudged`],
//! [`Cell::create_unjudged`]: the tests and the benches) and a surface goes
//! through [`RootCells`]: one place arms the judge, and the proofs that it
//! is armed (`the_cells_the_cli_opens_are_judged_from_then_on`,
//! `every_cell_the_server_opens_is_judged`, the restart of the JS contract)
//! bite there.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::cell::Cell;
use crate::cell::ops;
use crate::grants::Judge;
use crate::{CellError, GrantRegistry, GrantsError, PolicyHandle};

/// The grants registry of a root, with the judge its cells hold: the
/// registry behind its lock, the judge that reloads it when it moves. Opened
/// by every surface the same way — the registry (an older root gets it
/// here), its era when the root has none (the first act, the basic
/// concession of «personale libero», signed by the device the person is at),
/// the judge.
pub struct RootGrants {
    /// The registry (`<root>/grants.db`).
    pub registry: Arc<Mutex<GrantRegistry>>,
    /// The judge the cells hold.
    pub handle: Arc<PolicyHandle>,
}

impl RootGrants {
    /// Open the grants of a data-root, on the system clock.
    ///
    /// # Errors
    /// [`GrantsError`] when the registry cannot be opened or built, or is
    /// newer than this binary.
    pub fn open(root: &Path, signer: &dyn ops::Signer) -> Result<Self, GrantsError> {
        Self::open_with_clock(root, signer, || {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0)
        })
    }

    /// The same, with the wall clock injected (the tests move it).
    ///
    /// # Errors
    /// As [`RootGrants::open`].
    pub fn open_with_clock(
        root: &Path,
        signer: &dyn ops::Signer,
        now: impl Fn() -> u64 + Send + Sync + 'static,
    ) -> Result<Self, GrantsError> {
        let mut registry = GrantRegistry::open_with_clock(root, now)?;
        if registry.era_ms()?.is_none() {
            registry.open_the_era(signer)?;
        }
        let registry = Arc::new(Mutex::new(registry));
        let handle = PolicyHandle::for_registry(Arc::clone(&registry))?;
        Ok(Self { registry, handle })
    }

    /// The factory of this root's cells.
    #[must_use]
    pub fn cells(self: &Arc<Self>, root: &Path) -> RootCells {
        RootCells::new(root, self.handle.as_judge())
    }
}

/// The names of the cells a root holds: the `cells/` folder's `*.sqlite`
/// that are cells — a compaction snapshot (`x-snap-7`) is not one.
///
/// # Errors
/// [`CellError::Io`] when the folder cannot be read.
pub fn cell_names(root: &Path) -> Result<Vec<String>, CellError> {
    let entries = match std::fs::read_dir(root.join("cells")) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|entry| {
            let file_name = entry.file_name().to_string_lossy().into_owned();
            let stem = file_name.strip_suffix(".sqlite")?;
            crate::cell::snapshot_of(&file_name)
                .is_none()
                .then(|| stem.to_string())
        })
        .collect();
    names.sort();
    Ok(names)
}

/// The factory of a root's cells (v0.7.0): every cell it opens comes with
/// the root's judge, and every cell it creates asks `init` of it.
pub struct RootCells {
    root: PathBuf,
    judge: Arc<dyn Judge>,
}

impl RootCells {
    /// The cells of `root` under `judge`.
    #[must_use]
    pub fn new(root: impl Into<PathBuf>, judge: Arc<dyn Judge>) -> Self {
        Self {
            root: root.into(),
            judge,
        }
    }

    /// The root.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The judge every cell carries.
    #[must_use]
    pub fn judge(&self) -> &Arc<dyn Judge> {
        &self.judge
    }

    /// The file of the cell `name` (`<root>/cells/<name>.sqlite`).
    #[must_use]
    pub fn path(&self, name: &str) -> PathBuf {
        self.root.join("cells").join(format!("{name}.sqlite"))
    }

    /// Open (or create) the file of a COPY without a history of its own —
    /// the road by which a device joins a shared cell — with the root's
    /// judge armed: the operations it is about to receive are judged like
    /// on every copy.
    ///
    /// # Errors
    /// As [`Cell::open_bare`]; [`CellError::Db`] when the cell's lock is
    /// poisoned.
    pub fn open_bare(&self, path: &Path) -> Result<Cell, CellError> {
        let cell = Cell::open_bare(path)?;
        cell.set_judge(Arc::clone(&self.judge))?;
        Ok(cell)
    }

    /// Open an existing cell (any path — the judge is the root's, whatever
    /// file it is) WITH the root's judge armed.
    ///
    /// # Errors
    /// As [`Cell::open_unjudged`]; [`CellError::Db`] when the cell's lock
    /// is poisoned.
    pub fn open(&self, path: &Path) -> Result<Cell, CellError> {
        let cell = Cell::open_unjudged(path)?;
        cell.set_judge(Arc::clone(&self.judge))?;
        Ok(cell)
    }

    /// [`RootCells::open`] on the root's own file of `name`.
    ///
    /// # Errors
    /// [`CellError::Invalid`] for a name that is not a cell's; as
    /// [`RootCells::open`].
    pub fn open_name(&self, name: &str) -> Result<Cell, CellError> {
        self.check(name)?;
        self.open(&self.path(name))
    }

    /// Create a cell under the root's judge: `init` asks `scrivi` on the
    /// cell, so an actor that holds nothing is refused with
    /// [`CellError::NotGranted`] and the file is not left behind.
    ///
    /// # Errors
    /// As [`Cell::create_unjudged`]; [`CellError::NotGranted`].
    pub fn create(&self, path: &Path, name: &str, actor: &str) -> Result<Cell, CellError> {
        Cell::create_with(path, name, actor, Some(Arc::clone(&self.judge)))
    }

    /// [`RootCells::create`] on the root's own file of `name`.
    ///
    /// # Errors
    /// As [`RootCells::create`]; [`CellError::Invalid`] for a bad name.
    pub fn create_name(&self, name: &str, actor: &str) -> Result<Cell, CellError> {
        self.check(name)?;
        self.create(&self.path(name), name, actor)
    }

    /// Create a documents cell under the root's judge: `init` carries
    /// `"kind": "documents"` and asks `scrivi` on the cell, so an actor that
    /// holds nothing is refused with [`CellError::NotGranted`] and the file is
    /// not left behind.
    ///
    /// # Errors
    /// As [`Cell::create_documents`]; [`CellError::NotGranted`].
    pub fn create_documents(
        &self,
        path: &Path,
        name: &str,
        actor: &str,
    ) -> Result<Cell, CellError> {
        Cell::create_with_kind(
            path,
            name,
            actor,
            crate::cell::CellKind::Documents,
            Some(Arc::clone(&self.judge)),
        )
    }

    /// [`RootCells::create_documents`] on the root's own file of `name`.
    ///
    /// # Errors
    /// As [`RootCells::create_documents`]; [`CellError::Invalid`] for a bad name.
    pub fn create_documents_name(&self, name: &str, actor: &str) -> Result<Cell, CellError> {
        self.check(name)?;
        self.create_documents(&self.path(name), name, actor)
    }

    /// [`cell_names`] of this root.
    ///
    /// # Errors
    /// [`CellError::Io`] when the folder cannot be read.
    pub fn names(&self) -> Result<Vec<String>, CellError> {
        cell_names(&self.root)
    }

    /// The union of valid blake3 blob hashes referenced by living `document`
    /// notes across every `Documents` cell in this root.
    ///
    /// # Errors
    /// [`CellError`] if the cells directory or a cell cannot be read.
    pub fn referenced_blob_hashes(&self) -> Result<std::collections::HashSet<String>, CellError> {
        let mut hashes = std::collections::HashSet::new();
        for name in self.names()? {
            let cell = Cell::open_as_is(&self.path(&name))?;
            if cell.kind()? == crate::cell::CellKind::Documents {
                hashes.extend(cell.referenced_blob_hashes()?);
            }
        }
        Ok(hashes)
    }

    fn check(&self, name: &str) -> Result<(), CellError> {
        if crate::grants::is_cell_name(name) {
            Ok(())
        } else {
            Err(CellError::Invalid(format!(
                "`{name}` is not a cell name (lowercase letters, digits, `-` and `_`)"
            )))
        }
    }
}
