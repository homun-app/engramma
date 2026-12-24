// SPDX-License-Identifier: Apache-2.0

//! Lazy, idle-released background embedder for `engramma serve`.
//!
//! `serve` often stays alive all day as a background service: a user who
//! reads or never accepts a proposal must not pay the RAM of loading the
//! embedding model, and a server that finished embedding a burst of writes
//! must not keep the model weights resident for the rest of the day.
//!
//! The embedder is therefore loaded lazily on first use inside a blocking
//! thread (never on the async runtime) and released automatically once a pass
//! finishes and [`IDLE_RELEASE_TIMEOUT`] elapses with no new work; the next
//! write reloads it in the background without delaying any HTTP response.
//!
//! At most one embedding pass runs at a time. Any write that arrives while
//! a pass is in flight sets a single `again` flag so the worker runs one
//! follow-up pass when the current one finishes: no unbounded queue, and a
//! burst of approvals coalesces into at most two passes.

use std::collections::HashMap;
#[cfg(test)]
use std::path::Path;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use engramma_core::embed::Embedder;
use engramma_core::{Cell, CellKind, EmbedError};

use crate::embedding::{WRITE_EMBED_BATCH, embed_pending_if_target, target_model};

/// How long an idle embedder stays loaded after a pass finishes before
/// [`BackgroundEmbed`] releases it to free model memory.
pub(super) const IDLE_RELEASE_TIMEOUT: Duration = Duration::from_secs(60);

#[cfg(test)]
pub(super) type EmbedderLoader =
    Arc<dyn Fn(&Path) -> Result<Option<Arc<dyn Embedder>>, EmbedError> + Send + Sync>;

/// Lifecycle of the lazily loaded, idle-released embedder.
enum EmbedderSlot {
    /// Not currently in memory (either never loaded yet, or released after
    /// going idle).
    Unloaded,
    /// Loaded and reused by any pass arriving before the idle timer fires.
    Loaded(Arc<dyn Embedder>),
    /// Permanently unavailable for this process: either `<root>/config.json`
    /// is absent, or loading failed (the warning has already been logged once).
    Disabled,
}

/// Coalescing, slot, and idle-timer state protected by one mutex.
///
/// The mutex is never held across model loading, SQLite/embedding work,
/// stderr logging, or dropping the model weights.
struct WorkerState {
    rescan: bool,
    running: bool,
    again: bool,
    slot: EmbedderSlot,
    warned_unusable: bool,
    /// Monotonically bumped on every schedule and idle-timer arm so a stale
    /// timer firing concurrently with a new pass can never unload the model.
    generation: u64,
    release_timer: Option<tokio::task::AbortHandle>,
    /// Additional cells (such as documents cells) with writes to embed.
    extra_cells: HashMap<String, Cell>,
    failures: std::collections::HashSet<String>,
    active: Option<String>,
}

/// What `<root>/config.json` says about the embedder before any weights are
/// loaded.
enum StartupConfig {
    /// No embedder configured.
    None,
    /// Full model id resolved without loading weights.
    Known(String),
    /// Injected test loader or unreadable/unresolvable config.
    Unknown,
}

/// Lazily loaded, idle-released embedder and single-flight background worker
/// bound to a server's root and cell.
pub(super) struct BackgroundEmbed {
    root: PathBuf,
    cell: Cell,
    idle_timeout: Duration,
    state: Mutex<WorkerState>,
    loading: Mutex<()>,
    #[cfg(test)]
    loader: Option<EmbedderLoader>,
}

impl Drop for BackgroundEmbed {
    fn drop(&mut self) {
        let mut guard = self.lock_state();
        if let Some(timer) = guard.release_timer.take() {
            timer.abort();
        }
    }
}

impl BackgroundEmbed {
    /// A lazy, idle-released holder for production: loads via
    /// [`engramma_embed::config::load_embedder`] on first use and releases
    /// after [`IDLE_RELEASE_TIMEOUT`] without writes.
    pub(super) fn new(root: PathBuf, cell: Cell) -> Arc<Self> {
        Arc::new(Self {
            root,
            cell,
            idle_timeout: IDLE_RELEASE_TIMEOUT,
            loading: Mutex::new(()),
            state: Mutex::new(WorkerState {
                rescan: false,
                running: false,
                again: false,
                slot: EmbedderSlot::Unloaded,
                warned_unusable: false,
                generation: 0,
                release_timer: None,
                extra_cells: HashMap::new(),
                failures: Default::default(),
                active: None,
            }),
            #[cfg(test)]
            loader: None,
        })
    }

    /// Test-only constructor with an injected embedder loader, so tests never
    /// download or open a real model.
    #[cfg(test)]
    pub(super) fn with_loader(root: PathBuf, cell: Cell, loader: EmbedderLoader) -> Arc<Self> {
        Self::with_loader_and_idle_timeout(root, cell, loader, IDLE_RELEASE_TIMEOUT)
    }

    /// Test-only constructor with both an injected loader and a shortened
    /// idle release timeout.
    #[cfg(test)]
    pub(super) fn with_loader_and_idle_timeout(
        root: PathBuf,
        cell: Cell,
        loader: EmbedderLoader,
        idle_timeout: Duration,
    ) -> Arc<Self> {
        Arc::new(Self {
            root,
            cell,
            idle_timeout,
            loading: Mutex::new(()),
            state: Mutex::new(WorkerState {
                rescan: false,
                running: false,
                again: false,
                slot: EmbedderSlot::Unloaded,
                warned_unusable: false,
                generation: 0,
                release_timer: None,
                extra_cells: HashMap::new(),
                failures: Default::default(),
                active: None,
            }),
            loader: Some(loader),
        })
    }

    fn lock_state(&self) -> MutexGuard<'_, WorkerState> {
        match self.state.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    /// Replace the cached model (including a previous missing configuration).
    pub(super) fn select(self: &Arc<Self>, model: Arc<dyn Embedder>) {
        let _load = self.loading.lock().unwrap_or_else(|e| e.into_inner());
        let previous = {
            let mut guard = self.lock_state();
            guard.warned_unusable = false;
            guard.generation = guard.generation.wrapping_add(1);
            if let Some(timer) = guard.release_timer.take() {
                timer.abort();
            }
            std::mem::replace(&mut guard.slot, EmbedderSlot::Loaded(model))
        };
        // Force a fresh inventory even if a previous pass is still running.
        self.lock_state().rescan = true;
        self.schedule_startup();
        drop(previous);
    }

    pub(super) fn status(&self, name: &str) -> (bool, bool) {
        let g = self.lock_state();
        (
            g.active.as_deref() == Some(name),
            g.failures.contains(name) || matches!(g.slot, EmbedderSlot::Disabled),
        )
    }

    /// The archive config, not an individual cell, determines the search mode.
    pub(super) fn configured(&self) -> Result<Option<String>, super::ApiError> {
        match self.startup_config_model() {
            StartupConfig::Known(id) => Ok(Some(id)),
            StartupConfig::None => Ok(None),
            StartupConfig::Unknown => {
                #[cfg(test)]
                if self.loader.is_some() {
                    return Ok(target_model(&self.cell)?.map(|m| m.model));
                }
                Err(super::ApiError::bad_request(
                    "Embedding configuration unavailable",
                ))
            }
        }
    }

    /// Schedule a background embedding pass after a write.
    ///
    /// Never blocks the caller and never awaits: returns immediately so the
    /// HTTP response never waits for vector calculation or model loading. If
    /// a pass is already running, marks `again` so the running worker makes
    /// one follow-up pass when it finishes.
    pub(super) fn schedule(self: &Arc<Self>) {
        self.enqueue(false);
    }

    /// Schedule a background embedding pass for an additional served cell
    /// (such as a documents cell after `POST /documents`).
    pub(super) fn schedule_cell(self: &Arc<Self>, name: String, cell: Cell) {
        {
            let mut guard = self.lock_state();
            guard.extra_cells.insert(name, cell);
        }
        self.enqueue(false);
    }

    /// Pick up cells and imports created outside this process. Poll file
    /// stamps only. A matching stamp never opens a cell or loads weights.
    pub(super) fn watch(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
        tokio::spawn(async move {
            let mut last = None;
            loop {
                tokio::time::sleep(Duration::from_secs(5)).await;
                let Some(worker) = weak.upgrade() else { break };
                let result = tokio::task::spawn_blocking(move || {
                    let spec = crate::embedding::local_spec(&worker.root)?;
                    let mut stamp = Vec::new();
                    for name in crate::embedding::archive_names(&worker.root) {
                        let file = worker.root.join("cells").join(format!("{name}.sqlite"));
                        let wal = file.with_extension("sqlite-wal");
                        let modified = |p: &std::path::Path| {
                            std::fs::metadata(p)
                                .ok()
                                .filter(|m| m.len() > 0)
                                .and_then(|m| m.modified().ok())
                        };
                        stamp.push((name, modified(&file), modified(&wal)));
                    }
                    let signature = (spec.model_id(), stamp);
                    if last.as_ref() != Some(&signature) {
                        let _load = worker.loading.lock().unwrap_or_else(|e| e.into_inner());
                        let mut g = worker.lock_state();
                        if matches!(&g.slot,EmbedderSlot::Loaded(m) if m.model_id()!=signature.0)
                            || matches!(g.slot, EmbedderSlot::Disabled)
                        {
                            g.slot = EmbedderSlot::Unloaded;
                        }
                        if g.running {
                            return last;
                        }
                        drop(g);
                        worker.schedule_startup();
                    }
                    Some(signature)
                })
                .await;
                last = result.unwrap_or_default();
            }
        });
    }

    /// Schedule the startup catch-up check in the background.
    ///
    /// Checks on a blocking thread whether an embedder is configured and
    /// whether the cell has pending notes for the target model BEFORE loading
    /// the embedder; when nothing waits, the model is never loaded.
    pub(super) fn schedule_startup(self: &Arc<Self>) {
        self.enqueue(true);
    }

    fn enqueue(self: &Arc<Self>, startup: bool) {
        let should_spawn = {
            let mut guard = self.lock_state();
            if matches!(guard.slot, EmbedderSlot::Disabled) {
                return;
            }
            // Cancel any pending idle-release timer immediately and advance
            // the generation so an already-waking timer cannot unload the
            // embedder underneath this pass.
            guard.generation = guard.generation.wrapping_add(1);
            if let Some(timer) = guard.release_timer.take() {
                timer.abort();
            }
            if guard.running {
                guard.again = true;
                false
            } else {
                guard.running = true;
                guard.again = false;
                true
            }
        };
        if should_spawn {
            let this = Arc::clone(self);
            tokio::task::spawn_blocking(move || this.run_loop(startup));
        }
    }

    fn load_embedder(&self) -> Result<Option<Arc<dyn Embedder>>, EmbedError> {
        #[cfg(test)]
        if let Some(loader) = &self.loader {
            return loader(&self.root);
        }
        engramma_embed::config::load_embedder(&self.root)
    }

    /// A read may be the only activity after startup. Re-arm the same idle
    /// timer as writes so a query never pins the model for the server lifetime.
    pub(super) fn for_search(self: &Arc<Self>) -> Option<Arc<dyn Embedder>> {
        let model = self.get_or_load()?;
        let mut guard = self.lock_state();
        if !guard.running {
            self.arm_idle_release_locked(&mut guard);
        }
        Some(model)
    }

    /// Return the configured embedder, loading it on demand when unloaded.
    ///
    /// Must only be called from a blocking thread, never directly on the
    /// async runtime.
    pub(super) fn get_or_load(&self) -> Option<Arc<dyn Embedder>> {
        // Cold searches and the writer share one load, even for simultaneous requests.
        let _loading = self.loading.lock().unwrap_or_else(|e| e.into_inner());
        {
            let guard = self.lock_state();
            match &guard.slot {
                EmbedderSlot::Loaded(embedder) => return Some(Arc::clone(embedder)),
                EmbedderSlot::Disabled => return None,
                EmbedderSlot::Unloaded => {}
            }
        }
        let loaded = self.load_embedder();
        let mut warning: Option<String> = None;
        let mut redundant: Option<Arc<dyn Embedder>> = None;
        let result = {
            let mut guard = self.lock_state();
            match &guard.slot {
                EmbedderSlot::Loaded(existing) => {
                    if let Ok(Some(extra)) = loaded {
                        redundant = Some(extra);
                    }
                    Some(Arc::clone(existing))
                }
                EmbedderSlot::Disabled => {
                    if let Ok(Some(extra)) = loaded {
                        redundant = Some(extra);
                    }
                    None
                }
                EmbedderSlot::Unloaded => match loaded {
                    Ok(Some(embedder)) => {
                        guard.slot = EmbedderSlot::Loaded(Arc::clone(&embedder));
                        Some(embedder)
                    }
                    Ok(None) => {
                        guard.slot = EmbedderSlot::Disabled;
                        None
                    }
                    Err(e) => {
                        guard.slot = EmbedderSlot::Disabled;
                        if !guard.warned_unusable {
                            guard.warned_unusable = true;
                            warning = Some(e.to_string());
                        }
                        None
                    }
                },
            }
        };
        drop(redundant);
        if let Some(e) = warning {
            eprintln!("engramma serve: an embedder is configured but unusable: {e}");
        }
        result
    }

    /// Single-flight worker loop running on a blocking thread.
    fn run_loop(self: &Arc<Self>, mut check_pending_first: bool) {
        struct ResetOnPanic<'a>(&'a Arc<BackgroundEmbed>);
        impl Drop for ResetOnPanic<'_> {
            fn drop(&mut self) {
                let mut guard = self.0.lock_state();
                guard.running = false;
                guard.again = false;
                self.0.arm_idle_release_locked(&mut guard);
            }
        }
        let panic_guard = ResetOnPanic(self);

        loop {
            let rescan = std::mem::take(&mut self.lock_state().rescan);
            if rescan || check_pending_first {
                check_pending_first = false;
                if !self.has_startup_work() {
                    if self.finish_or_continue() {
                        continue;
                    }
                    std::mem::forget(panic_guard);
                    return;
                }
            }

            let more_remaining = self.run_one_pass();
            if more_remaining {
                // Another batch of pending notes remains (> WRITE_EMBED_BATCH
                // or concurrent writes landed mid-pass). Clear `again` before
                // starting the next pass: every write whose `schedule()` ran
                // before this point has already committed to SQLite and will
                // be seen by the pass we are about to start.
                let mut guard = self.lock_state();
                guard.again = false;
                continue;
            }
            if !self.finish_or_continue() {
                std::mem::forget(panic_guard);
                return;
            }
        }
    }

    /// Whether startup catch-up actually has work to do. Runs on a blocking
    /// thread and checks config + `Cell::pending_embeddings()` across the
    /// primary cell and any existing documents cells without loading weights.
    fn has_startup_work(&self) -> bool {
        let configured_model = match self.startup_config_model() {
            StartupConfig::None => return false,
            StartupConfig::Known(id) => Some(id),
            StartupConfig::Unknown => None,
        };
        let local = crate::embedding::local_spec(&self.root);
        let mut any_work = self.cell_has_pending_work(&self.cell, configured_model.as_deref());
        let names = if local.is_some() {
            crate::embedding::archive_names(&self.root)
        } else {
            crate::connect::document_cells(&self.root)
        };
        if local.is_some() {
            self.lock_state()
                .extra_cells
                .retain(|name, _| names.binary_search(name).is_ok());
        }
        for doc_name in names {
            if doc_name == self.cell.cell_name() {
                continue;
            }
            let path = self.root.join("cells").join(format!("{doc_name}.sqlite"));
            let Ok(ro) = Cell::open_as_is(&path) else {
                continue;
            };
            if self.cell_has_pending_work(&ro, configured_model.as_deref()) {
                drop(ro);
                if let Ok(armed) = crate::open_cell_armed(&path) {
                    self.lock_state().extra_cells.insert(doc_name, armed);
                    any_work = true;
                }
            }
        }
        any_work
    }

    fn cell_has_pending_work(&self, cell: &Cell, configured_model: Option<&str>) -> bool {
        if let Some(spec) = crate::embedding::local_spec(&self.root)
            && configured_model == Some(spec.model_id().as_str())
            && target_model(cell).is_ok_and(|m| {
                m.is_none_or(|row| {
                    row.model != spec.model_id() || row.state == engramma_core::ModelState::Building
                })
            })
        {
            return true;
        }
        let target = match target_model(cell) {
            Ok(Some(t)) => t,
            Ok(None) => return false,
            Err(e) => {
                eprintln!("engramma serve: embed after a write: {e}");
                return false;
            }
        };
        if let Some(id) = configured_model
            && id != target.model
        {
            return false;
        }
        match cell.pending_embeddings() {
            Ok(n) => n > 0,
            Err(e) => {
                eprintln!("engramma serve: embed after a write: {e}");
                false
            }
        }
    }

    fn startup_config_model(&self) -> StartupConfig {
        #[cfg(test)]
        if self.loader.is_some() {
            return StartupConfig::Unknown;
        }
        match engramma_embed::config::load_config(&self.root) {
            Ok(None) => StartupConfig::None,
            Ok(Some(cfg)) => match cfg.kind.as_str() {
                "http" => StartupConfig::Known(format!("http:{}", cfg.model)),
                "ollama" => StartupConfig::Known(format!("ollama:{}", cfg.model)),
                "builtin" => match engramma_embed::spec::resolve(
                    &engramma_embed::spec::model_root(),
                    &cfg.model,
                ) {
                    Ok((spec, _)) => StartupConfig::Known(spec.model_id()),
                    Err(_) => StartupConfig::Unknown,
                },
                _ => StartupConfig::Unknown,
            },
            Err(_) => StartupConfig::Unknown,
        }
    }

    /// Check under `state` whether another write arrived while the last pass
    /// ran; if not, release the single-flight slot and arm the idle release
    /// timer atomically.
    fn finish_or_continue(self: &Arc<Self>) -> bool {
        let mut guard = self.lock_state();
        if guard.again {
            guard.again = false;
            true
        } else {
            guard.running = false;
            self.arm_idle_release_locked(&mut guard);
            false
        }
    }

    /// Arm the single idle-release timer when an embedder is currently loaded.
    ///
    /// Called under `self.state` right after `guard.running` becomes `false`.
    /// The timer holds only a `Weak` pointer so server shutdown or test
    /// teardown never waits for the timeout.
    fn arm_idle_release_locked(self: &Arc<Self>, guard: &mut WorkerState) {
        if !matches!(guard.slot, EmbedderSlot::Loaded(_)) {
            return;
        }
        guard.generation = guard.generation.wrapping_add(1);
        let expected_generation = guard.generation;
        if let Some(prev) = guard.release_timer.take() {
            prev.abort();
        }
        if let Ok(rt) = tokio::runtime::Handle::try_current() {
            let weak = Arc::downgrade(self);
            let timeout = self.idle_timeout;
            let task = rt.spawn(async move {
                tokio::time::sleep(timeout).await;
                if let Some(this) = weak.upgrade() {
                    this.release_if_idle(expected_generation);
                }
            });
            guard.release_timer = Some(task.abort_handle());
        }
    }

    /// Release the loaded embedder if and only if no pass is running and no
    /// newer activity has occurred since the timer was armed.
    fn release_if_idle(&self, expected_generation: u64) {
        let dropped = {
            let mut guard = self.lock_state();
            if guard.running || guard.generation != expected_generation {
                None
            } else {
                guard.release_timer = None;
                if matches!(guard.slot, EmbedderSlot::Loaded(_)) {
                    match std::mem::replace(&mut guard.slot, EmbedderSlot::Unloaded) {
                        EmbedderSlot::Loaded(embedder) => Some(embedder),
                        _ => None,
                    }
                } else {
                    None
                }
            }
        };
        // Drop the model weights outside the mutex and off the async executor
        // thread so freeing large buffers never stalls HTTP handling, then ask
        // the allocator (mimalloc on macOS) to return freed pages to the OS.
        if let Some(embedder) = dropped {
            if let Ok(rt) = tokio::runtime::Handle::try_current() {
                rt.spawn_blocking(move || {
                    drop(embedder);
                    crate::alloc::return_free_memory();
                });
            } else {
                drop(embedder);
                crate::alloc::return_free_memory();
            }
        }
    }

    /// Run one `embed_pending_if_target` pass across the primary cell and any
    /// scheduled extra cells. Returns `true` when more notes still wait after
    /// progress was made (`remaining > 0 && done > 0`).
    fn run_one_pass(&self) -> bool {
        let extras: Vec<Cell> = {
            let guard = self.lock_state();
            guard.extra_cells.values().cloned().collect()
        };
        let local = crate::embedding::local_spec(&self.root);
        let primary_needs = local.is_some() || !matches!(target_model(&self.cell), Ok(None));
        let extra_needs = extras.iter().any(|cell| {
            !matches!(target_model(cell), Ok(None))
                || (cell.kind().ok() == Some(CellKind::Documents)
                    && cell.models().is_ok_and(|m| m.is_empty()))
        });
        if !self.is_loaded() && !primary_needs && !extra_needs {
            return false;
        }
        let Some(embedder) = self.get_or_load() else {
            return false;
        };
        if local
            .as_ref()
            .is_some_and(|s| s.model_id() != embedder.model_id())
        {
            return false;
        }
        let mut more_remaining = false;
        for (cell, allow_auto_register) in
            std::iter::once((&self.cell, false)).chain(extras.iter().map(|c| (c, true)))
        {
            let name = cell.cell_name();
            if let Some(spec) = &local {
                if crate::embedding::local_spec(&self.root)
                    .is_none_or(|current| current.model_id() != spec.model_id())
                {
                    break;
                }
                if crate::embedding::align(cell, spec).is_err() {
                    self.lock_state().failures.insert(name);
                    continue;
                }
            } else if allow_auto_register
                && cell.kind().ok() == Some(CellKind::Documents)
                && cell.models().is_ok_and(|m| m.is_empty())
                && let Err(e) = cell.add_model(embedder.model_id(), embedder.dim())
            {
                eprintln!("engramma serve: register model on documents cell: {e}");
                continue;
            }
            self.lock_state().active = Some(name.clone());
            let pass = embed_pending_if_target(cell, Some(embedder.as_ref()), WRITE_EMBED_BATCH);
            {
                let mut g = self.lock_state();
                g.active = None;
                if pass.is_err() {
                    g.failures.insert(name);
                } else {
                    g.failures.remove(&name);
                }
            }
            match pass {
                Ok(Some(report)) if report.remaining > 0 && report.done > 0 => {
                    more_remaining = true;
                }
                Ok(_) => {}
                Err(e) => {
                    // Never log note text; only the engine/embedder error.
                    eprintln!("engramma serve: embed after a write: {e}");
                }
            }
        }
        more_remaining
    }

    pub(super) fn is_loaded(&self) -> bool {
        matches!(self.lock_state().slot, EmbedderSlot::Loaded(_))
    }

    #[cfg(test)]
    pub(super) fn is_initialized(&self) -> bool {
        !matches!(self.lock_state().slot, EmbedderSlot::Unloaded)
    }

    #[cfg(test)]
    pub(super) fn is_idle(&self) -> bool {
        let guard = self.lock_state();
        !guard.running && !guard.again
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::serve::testkit::test_dir;
    use engramma_core::TextKind;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct DummyEmbedder {
        drops: Option<Arc<AtomicUsize>>,
    }

    impl Drop for DummyEmbedder {
        fn drop(&mut self) {
            if let Some(drops) = &self.drops {
                drops.fetch_add(1, Ordering::SeqCst);
            }
        }
    }

    impl Embedder for DummyEmbedder {
        fn model_id(&self) -> &str {
            "dummy@1"
        }

        fn dim(&self) -> usize {
            4
        }

        fn max_tokens(&self) -> usize {
            512
        }

        fn embed(&self, texts: &[&str], _kind: TextKind) -> Result<Vec<Vec<f32>>, EmbedError> {
            Ok(texts.iter().map(|_| vec![0.5_f32; 4]).collect())
        }
    }

    fn fresh_cell(root: &Path) -> Cell {
        Cell::create_unjudged(&root.join("default.sqlite"), "default", "t").unwrap(/* t */)
    }

    #[test]
    fn missing_config_caches_none_without_error() {
        let dir = test_dir();
        let cell = fresh_cell(dir.path());
        let embed = BackgroundEmbed::new(dir.path().to_path_buf(), cell);
        assert!(!embed.is_initialized(), "lazy: untouched before first use");
        assert!(embed.get_or_load().is_none());
        assert!(embed.is_initialized());
        assert!(!embed.is_loaded());
        // Even if a config appears later, the process stays without an embedder.
        assert!(embed.get_or_load().is_none());
    }

    #[test]
    fn broken_config_loads_once_and_caches_none() {
        let dir = test_dir();
        let cell = fresh_cell(dir.path());
        let calls = Arc::new(AtomicUsize::new(0));
        let calls_ref = Arc::clone(&calls);
        let embed = BackgroundEmbed::with_loader(
            dir.path().to_path_buf(),
            cell,
            Arc::new(move |_| {
                calls_ref.fetch_add(1, Ordering::SeqCst);
                Err(EmbedError::BadModel("corrupt config".into()))
            }),
        );
        assert!(!embed.is_initialized());
        assert!(embed.get_or_load().is_none());
        assert!(embed.get_or_load().is_none());
        assert_eq!(calls.load(Ordering::SeqCst), 1, "warned and tried once");
    }

    #[test]
    fn valid_loader_is_called_lazily_and_only_once() {
        let dir = test_dir();
        let cell = fresh_cell(dir.path());
        let calls = Arc::new(AtomicUsize::new(0));
        let calls_ref = Arc::clone(&calls);
        let embed = BackgroundEmbed::with_loader(
            dir.path().to_path_buf(),
            cell,
            Arc::new(move |_| {
                calls_ref.fetch_add(1, Ordering::SeqCst);
                Ok(Some(Arc::new(DummyEmbedder { drops: None })))
            }),
        );
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        let first = embed.get_or_load().expect(/* t */ "embedder loaded");
        assert_eq!(first.model_id(), "dummy@1");
        let second = embed.get_or_load().expect(/* t */ "reused");
        assert!(Arc::ptr_eq(&first, &second));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn idle_release_never_unloads_while_running_or_stale_and_drops_when_idle() {
        let dir = test_dir();
        let cell = fresh_cell(dir.path());
        let loads = Arc::new(AtomicUsize::new(0));
        let drops = Arc::new(AtomicUsize::new(0));
        let loads_ref = Arc::clone(&loads);
        let drops_ref = Arc::clone(&drops);
        let embed = BackgroundEmbed::with_loader(
            dir.path().to_path_buf(),
            cell,
            Arc::new(move |_| {
                loads_ref.fetch_add(1, Ordering::SeqCst);
                Ok(Some(Arc::new(DummyEmbedder {
                    drops: Some(Arc::clone(&drops_ref)),
                })))
            }),
        );

        let first = embed.get_or_load().expect(/* t */ "loaded");
        drop(first);
        assert!(embed.is_loaded());
        assert_eq!(loads.load(Ordering::SeqCst), 1);
        assert_eq!(drops.load(Ordering::SeqCst), 0);

        // Simulate a pass actively running: release_if_idle must refuse.
        let gen_while_running = {
            let mut g = embed.lock_state();
            g.running = true;
            g.generation
        };
        embed.release_if_idle(gen_while_running);
        assert!(embed.is_loaded(), "must never unload while a pass runs");
        assert_eq!(drops.load(Ordering::SeqCst), 0);

        // Mark idle at generation + 1: stale generation must refuse.
        let current_gen = {
            let mut g = embed.lock_state();
            g.running = false;
            g.generation += 1;
            g.generation
        };
        embed.release_if_idle(gen_while_running);
        assert!(embed.is_loaded(), "stale timer generation must not unload");
        assert_eq!(drops.load(Ordering::SeqCst), 0);

        // Matching idle generation unloads and drops the embedder instance.
        embed.release_if_idle(current_gen);
        assert!(!embed.is_loaded());
        assert_eq!(drops.load(Ordering::SeqCst), 1);

        // Next call reloads a fresh instance.
        let second = embed.get_or_load().expect(/* t */ "reloaded");
        drop(second);
        assert!(embed.is_loaded());
        assert_eq!(loads.load(Ordering::SeqCst), 2);
    }
}
