// SPDX-License-Identifier: Apache-2.0

//! Lazy, idle-released background embedder for `engramma serve`.
//!
//! `serve` often stays alive all day as a background service: a user who
//! reads or never accepts a proposal must not pay the RAM of loading the
//! embedding model, and a server that finished embedding a burst of writes
//! must not keep the model weights resident for the rest of the day.
//!
//! All model work (loading, running embedding passes, dropping weights on idle
//! release, and asking the allocator to return freed pages) runs on a single
//! dedicated OS thread named `engramma-embed` (never on the async runtime).
//! Keeping allocation, use, deallocation, and `mi_collect(true)` on one thread
//! prevents freed model pages from getting stranded in other threads' mimalloc
//! delayed-free lists on macOS.
//!
//! At most one embedding pass runs at a time. Any write that arrives while
//! a pass is in flight sets a single `again` flag so the worker runs one
//! follow-up pass when the current one finishes: no unbounded queue, and a
//! burst of approvals coalesces into at most two passes.

#[cfg(test)]
use std::path::Path;
use std::path::PathBuf;
#[cfg(test)]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::thread::JoinHandle;
use std::time::Duration;

use engramma_core::embed::Embedder;
use engramma_core::{Cell, EmbedError};

use crate::embedding::{WRITE_EMBED_BATCH, embed_pending_if_target, target_model};

/// How long an idle embedder stays loaded after a pass finishes before
/// [`BackgroundEmbed`] releases it to free model memory.
pub(super) const IDLE_RELEASE_TIMEOUT: Duration = Duration::from_secs(60);

/// Name of the dedicated OS thread that owns all model allocations and frees.
const WORKER_THREAD_NAME: &str = "engramma-embed";

#[cfg(test)]
pub(super) type EmbedderLoader =
    Arc<dyn Fn(&Path) -> Result<Option<Arc<dyn Embedder>>, EmbedError> + Send + Sync>;

/// Lifecycle of the lazily loaded, idle-released embedder.
enum EmbedderSlot {
    /// Not currently in memory (either never loaded yet, or released after
    /// going idle).
    Unloaded,
    /// Loaded and reused by any pass arriving before the idle timeout fires.
    Loaded(Arc<dyn Embedder>),
    /// Permanently unavailable for this process: either `<root>/config.json`
    /// is absent, or loading failed (the warning has already been logged once).
    Disabled,
}

/// Coalescing and slot state protected by one mutex.
///
/// The mutex is never held across model loading, SQLite/embedding work,
/// stderr logging, or dropping the model weights.
struct WorkerState {
    running: bool,
    again: bool,
    slot: EmbedderSlot,
    warned_unusable: bool,
    /// Monotonically bumped on every schedule and idle-timer arm so a stale
    /// timeout firing concurrently with a new pass can never unload the model.
    generation: u64,
}

/// Orders sent from HTTP handlers or startup to the `engramma-embed` thread.
enum WorkerCmd {
    /// Run a background embedding pass (optionally checking startup work first
    /// without loading model weights).
    Run { check_pending_first: bool },
}

/// How the `engramma-embed` thread waits for the next order.
enum IdleWait {
    /// No model is loaded (or a `Run` order is already on the channel): sleep
    /// indefinitely until the next command or channel disconnect.
    Indefinite,
    /// A model is loaded and idle at `expected_generation`: wait up to
    /// `idle_timeout` before releasing it on this same thread.
    UntilIdle { expected_generation: u64 },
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

/// State shared between [`BackgroundEmbed`] and its `engramma-embed` thread.
///
/// The worker thread holds only `Arc<Shared>`, never `Arc<BackgroundEmbed>`,
/// so dropping the last `Arc<BackgroundEmbed>` always closes the command
/// channel and stops the worker thread cleanly.
struct Shared {
    root: PathBuf,
    cell: Cell,
    idle_timeout: Duration,
    state: Mutex<WorkerState>,
    #[cfg(test)]
    loader: Option<EmbedderLoader>,
}

/// Lazily loaded, idle-released embedder and single-flight background worker
/// bound to a server's root and cell.
pub(super) struct BackgroundEmbed {
    shared: Arc<Shared>,
    tx: Option<Mutex<mpsc::Sender<WorkerCmd>>>,
    worker: Option<JoinHandle<()>>,
    #[cfg(test)]
    worker_alive: Arc<AtomicBool>,
}

impl Drop for BackgroundEmbed {
    fn drop(&mut self) {
        // Close the command channel first so the worker thread wakes from
        // `recv` / `recv_timeout`, drops any loaded model on its own thread,
        // and exits cleanly.
        drop(self.tx.take());
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

impl BackgroundEmbed {
    /// A lazy, idle-released holder for production: loads via
    /// [`engramma_embed::config::load_embedder`] on first use and releases
    /// after [`IDLE_RELEASE_TIMEOUT`] without writes.
    pub(super) fn new(root: PathBuf, cell: Cell) -> Arc<Self> {
        Self::build(
            root,
            cell,
            IDLE_RELEASE_TIMEOUT,
            #[cfg(test)]
            None,
        )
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
        Self::build(root, cell, idle_timeout, Some(loader))
    }

    fn build(
        root: PathBuf,
        cell: Cell,
        idle_timeout: Duration,
        #[cfg(test)] loader: Option<EmbedderLoader>,
    ) -> Arc<Self> {
        let shared = Arc::new(Shared {
            root,
            cell,
            idle_timeout,
            state: Mutex::new(WorkerState {
                running: false,
                again: false,
                slot: EmbedderSlot::Unloaded,
                warned_unusable: false,
                generation: 0,
            }),
            #[cfg(test)]
            loader,
        });

        let (tx, rx) = mpsc::channel();
        let worker_shared = Arc::clone(&shared);
        #[cfg(test)]
        let worker_alive = Arc::new(AtomicBool::new(false));
        #[cfg(test)]
        let worker_alive_ref = Arc::clone(&worker_alive);

        match std::thread::Builder::new()
            .name(WORKER_THREAD_NAME.into())
            .spawn(move || {
                worker_loop(
                    worker_shared,
                    rx,
                    #[cfg(test)]
                    worker_alive_ref,
                );
            }) {
            Ok(handle) => {
                #[cfg(test)]
                worker_alive.store(true, Ordering::SeqCst);
                Arc::new(Self {
                    shared,
                    tx: Some(Mutex::new(tx)),
                    worker: Some(handle),
                    #[cfg(test)]
                    worker_alive,
                })
            }
            Err(e) => {
                eprintln!("engramma serve: could not start embed worker thread: {e}");
                shared.lock_state().slot = EmbedderSlot::Disabled;
                Arc::new(Self {
                    shared,
                    tx: None,
                    worker: None,
                    #[cfg(test)]
                    worker_alive,
                })
            }
        }
    }

    /// Schedule a background embedding pass after a write.
    ///
    /// Never blocks the caller and never awaits: returns immediately so the
    /// HTTP response never waits for vector calculation or model loading. If
    /// a pass is already running, marks `again` so the running worker makes
    /// one follow-up pass when it finishes.
    pub(super) fn schedule(&self) {
        self.enqueue(false);
    }

    /// Schedule the startup catch-up check in the background.
    ///
    /// Checks on the dedicated worker thread whether an embedder is configured
    /// and whether the cell has pending notes for the target model BEFORE
    /// loading the embedder; when nothing waits, the model is never loaded.
    pub(super) fn schedule_startup(&self) {
        self.enqueue(true);
    }

    fn enqueue(&self, startup: bool) {
        let should_send = {
            let mut guard = self.shared.lock_state();
            if matches!(guard.slot, EmbedderSlot::Disabled) {
                return;
            }
            // Advance generation immediately so a concurrent idle timeout on
            // the worker thread cannot unload the embedder underneath this pass.
            guard.generation = guard.generation.wrapping_add(1);
            if guard.running {
                guard.again = true;
                false
            } else {
                guard.running = true;
                guard.again = false;
                true
            }
        };
        if should_send {
            let sent = self.tx.as_ref().is_some_and(|tx| {
                let sender = match tx.lock() {
                    Ok(g) => g,
                    Err(poisoned) => poisoned.into_inner(),
                };
                sender
                    .send(WorkerCmd::Run {
                        check_pending_first: startup,
                    })
                    .is_ok()
            });
            if !sent {
                let mut guard = self.shared.lock_state();
                guard.running = false;
                guard.again = false;
            }
        }
    }

    /// Return the configured embedder, loading it on demand when unloaded.
    ///
    /// Must only be called from a blocking thread, never directly on the
    /// async runtime.
    #[cfg(test)]
    pub(super) fn get_or_load(&self) -> Option<Arc<dyn Embedder>> {
        self.shared.get_or_load()
    }

    #[cfg(test)]
    fn lock_state(&self) -> MutexGuard<'_, WorkerState> {
        self.shared.lock_state()
    }

    #[cfg(test)]
    fn release_if_idle(&self, expected_generation: u64) {
        let _ = self.shared.release_if_idle(expected_generation);
    }

    #[cfg(test)]
    pub(super) fn is_loaded(&self) -> bool {
        self.shared.is_loaded()
    }

    #[cfg(test)]
    pub(super) fn is_initialized(&self) -> bool {
        !matches!(self.shared.lock_state().slot, EmbedderSlot::Unloaded)
    }

    #[cfg(test)]
    pub(super) fn is_idle(&self) -> bool {
        let guard = self.shared.lock_state();
        !guard.running && !guard.again
    }

    #[cfg(test)]
    pub(super) fn worker_alive_handle(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.worker_alive)
    }
}

/// Main loop of the dedicated `engramma-embed` worker thread.
fn worker_loop(
    shared: Arc<Shared>,
    rx: mpsc::Receiver<WorkerCmd>,
    #[cfg(test)] alive: Arc<AtomicBool>,
) {
    #[cfg(test)]
    struct AliveGuard(Arc<AtomicBool>);
    #[cfg(test)]
    impl Drop for AliveGuard {
        fn drop(&mut self) {
            self.0.store(false, Ordering::SeqCst);
        }
    }
    #[cfg(test)]
    let _alive_guard = AliveGuard(alive);

    let mut wait = IdleWait::Indefinite;
    loop {
        let cmd = match wait {
            IdleWait::Indefinite => match rx.recv() {
                Ok(cmd) => Some(cmd),
                Err(_) => break,
            },
            IdleWait::UntilIdle {
                expected_generation,
            } => match rx.recv_timeout(shared.idle_timeout) {
                Ok(cmd) => Some(cmd),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    wait = shared.release_if_idle(expected_generation);
                    None
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            },
        };
        if let Some(WorkerCmd::Run {
            check_pending_first,
        }) = cmd
        {
            wait = shared.run_loop(check_pending_first);
        }
    }
    shared.unload_on_shutdown();
}

impl Shared {
    fn lock_state(&self) -> MutexGuard<'_, WorkerState> {
        match self.state.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    fn load_embedder(&self) -> Result<Option<Arc<dyn Embedder>>, EmbedError> {
        #[cfg(test)]
        if let Some(loader) = &self.loader {
            return loader(&self.root);
        }
        engramma_embed::config::load_embedder(&self.root)
    }

    fn get_or_load(&self) -> Option<Arc<dyn Embedder>> {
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

    /// Single-flight pass loop executed on the `engramma-embed` worker thread.
    fn run_loop(&self, mut check_pending_first: bool) -> IdleWait {
        struct ResetOnPanic<'a>(&'a Shared);
        impl Drop for ResetOnPanic<'_> {
            fn drop(&mut self) {
                let mut guard = self.0.lock_state();
                guard.running = false;
                guard.again = false;
            }
        }
        let panic_guard = ResetOnPanic(self);

        loop {
            if check_pending_first {
                check_pending_first = false;
                if !self.has_startup_work() {
                    if let Some(wait) = self.finish_or_continue() {
                        std::mem::forget(panic_guard);
                        return wait;
                    }
                    continue;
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
            if let Some(wait) = self.finish_or_continue() {
                std::mem::forget(panic_guard);
                return wait;
            }
        }
    }

    /// Whether startup catch-up actually has work to do. Checks config +
    /// `Cell::pending_embeddings()` without loading the model weights.
    fn has_startup_work(&self) -> bool {
        let configured_model = match self.startup_config_model() {
            StartupConfig::None => return false,
            StartupConfig::Known(id) => Some(id),
            StartupConfig::Unknown => None,
        };
        let target = match target_model(&self.cell) {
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
        match self.cell.pending_embeddings() {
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
            Ok(None) => {
                let mut guard = self.lock_state();
                if matches!(guard.slot, EmbedderSlot::Unloaded) {
                    guard.slot = EmbedderSlot::Disabled;
                }
                StartupConfig::None
            }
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
    /// ran; if not, release the single-flight slot and return the next
    /// [`IdleWait`] atomically.
    fn finish_or_continue(&self) -> Option<IdleWait> {
        let mut guard = self.lock_state();
        if guard.again {
            guard.again = false;
            None
        } else {
            guard.running = false;
            let wait = if matches!(guard.slot, EmbedderSlot::Loaded(_)) {
                guard.generation = guard.generation.wrapping_add(1);
                IdleWait::UntilIdle {
                    expected_generation: guard.generation,
                }
            } else {
                IdleWait::Indefinite
            };
            Some(wait)
        }
    }

    /// Release the loaded embedder if and only if no pass is running and no
    /// newer activity has occurred since the idle deadline was armed.
    ///
    /// Called on the `engramma-embed` thread so the model weights are dropped
    /// on the same thread that allocated them, followed immediately by
    /// [`crate::alloc::return_free_memory`].
    fn release_if_idle(&self, expected_generation: u64) -> IdleWait {
        let (dropped, next_wait) = {
            let mut guard = self.lock_state();
            if guard.running {
                (None, IdleWait::Indefinite)
            } else if guard.generation != expected_generation {
                let wait = if matches!(guard.slot, EmbedderSlot::Loaded(_)) {
                    IdleWait::UntilIdle {
                        expected_generation: guard.generation,
                    }
                } else {
                    IdleWait::Indefinite
                };
                (None, wait)
            } else if matches!(guard.slot, EmbedderSlot::Loaded(_)) {
                let embedder = match std::mem::replace(&mut guard.slot, EmbedderSlot::Unloaded) {
                    EmbedderSlot::Loaded(embedder) => Some(embedder),
                    _ => None,
                };
                (embedder, IdleWait::Indefinite)
            } else {
                (None, IdleWait::Indefinite)
            }
        };
        if let Some(embedder) = dropped {
            drop(embedder);
            crate::alloc::return_free_memory();
        }
        next_wait
    }

    /// Drop any still-loaded embedder on the `engramma-embed` thread when the
    /// command channel closes on shutdown.
    fn unload_on_shutdown(&self) {
        let dropped = {
            let mut guard = self.lock_state();
            if matches!(guard.slot, EmbedderSlot::Loaded(_)) {
                match std::mem::replace(&mut guard.slot, EmbedderSlot::Unloaded) {
                    EmbedderSlot::Loaded(embedder) => Some(embedder),
                    _ => None,
                }
            } else {
                None
            }
        };
        if let Some(embedder) = dropped {
            drop(embedder);
            crate::alloc::return_free_memory();
        }
    }

    /// Run one `embed_pending_if_target` pass. Returns `true` when more notes
    /// still wait after progress was made (`remaining > 0 && done > 0`).
    fn run_one_pass(&self) -> bool {
        if !self.is_loaded() && matches!(target_model(&self.cell), Ok(None)) {
            return false;
        }
        let Some(embedder) = self.get_or_load() else {
            return false;
        };
        match embed_pending_if_target(&self.cell, Some(embedder.as_ref()), WRITE_EMBED_BATCH) {
            Ok(Some(report)) => report.remaining > 0 && report.done > 0,
            Ok(None) => false,
            Err(e) => {
                // Never log note text; only the engine/embedder error.
                eprintln!("engramma serve: embed after a write: {e}");
                false
            }
        }
    }

    fn is_loaded(&self) -> bool {
        matches!(self.lock_state().slot, EmbedderSlot::Loaded(_))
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

    #[tokio::test]
    async fn load_pass_and_release_run_on_same_named_worker_thread_and_exit_on_drop() {
        use engramma_core::format::{At, Note, NoteType};
        use engramma_core::{Confidence, Status};
        use std::thread::ThreadId;
        use std::time::Instant;

        struct TrackingEmbedder {
            embed_thread: Arc<Mutex<Option<ThreadId>>>,
            drop_thread: Arc<Mutex<Option<ThreadId>>>,
        }

        impl Drop for TrackingEmbedder {
            fn drop(&mut self) {
                *self.drop_thread.lock().unwrap(/* t */) = Some(std::thread::current().id());
            }
        }

        impl Embedder for TrackingEmbedder {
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
                *self.embed_thread.lock().unwrap(/* t */) = Some(std::thread::current().id());
                Ok(texts.iter().map(|_| vec![0.5_f32; 4]).collect())
            }
        }

        let dir = test_dir();
        let cell = fresh_cell(dir.path());
        cell.add_model("dummy@1", 4).unwrap(/* t */);
        let now = At(time::OffsetDateTime::now_utc());
        let note = Note {
            id: engramma_core::id::new_ulid().unwrap(/* t */),
            note_type: NoteType::Fact,
            title: None,
            body: "Claudio tests the dedicated embed thread.".into(),
            tags: vec![],
            scope: None,
            lang: None,
            source: "test".into(),
            confidence: Confidence::Stated,
            status: Status::Active,
            valid_from: None,
            valid_to: None,
            supersedes: vec![],
            created_at: now,
            updated_at: now,
            extensions: vec![],
        };
        cell.put_note(&note, "t").unwrap(/* t */);

        struct LoadInfo {
            id: ThreadId,
            name: Option<String>,
        }

        let load_info: Arc<Mutex<Option<LoadInfo>>> = Arc::new(Mutex::new(None));
        let embed_thread: Arc<Mutex<Option<ThreadId>>> = Arc::new(Mutex::new(None));
        let drop_thread: Arc<Mutex<Option<ThreadId>>> = Arc::new(Mutex::new(None));

        let load_ref = Arc::clone(&load_info);
        let embed_ref = Arc::clone(&embed_thread);
        let drop_ref = Arc::clone(&drop_thread);
        let embed = BackgroundEmbed::with_loader_and_idle_timeout(
            dir.path().to_path_buf(),
            cell,
            Arc::new(move |_| {
                let current = std::thread::current();
                *load_ref.lock().unwrap(/* t */) = Some(LoadInfo {
                    id: current.id(),
                    name: current.name().map(str::to_string),
                });
                Ok(Some(Arc::new(TrackingEmbedder {
                    embed_thread: Arc::clone(&embed_ref),
                    drop_thread: Arc::clone(&drop_ref),
                })))
            }),
            Duration::from_millis(50),
        );
        let alive = embed.worker_alive_handle();
        assert!(
            alive.load(Ordering::SeqCst),
            "worker thread must be alive while BackgroundEmbed is held"
        );

        embed.schedule();

        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if !embed.is_loaded() && drop_thread.lock().unwrap(/* t */).is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }

        let (load_tid, load_name) = {
            let guard = load_info.lock().unwrap(/* t */);
            let info = guard.as_ref().expect(/* t */ "loader ran");
            (info.id, info.name.clone())
        };
        let embed_tid = embed_thread
            .lock()
            .unwrap(/* t */)
            .expect(/* t */ "embed ran");
        let drop_tid = drop_thread
            .lock()
            .unwrap(/* t */)
            .expect(/* t */ "embedder dropped after idle timeout");

        assert_eq!(load_name.as_deref(), Some(WORKER_THREAD_NAME));
        assert_eq!(load_tid, embed_tid, "load and pass must share one thread");
        assert_eq!(
            embed_tid, drop_tid,
            "pass and idle release must share one thread"
        );
        assert_ne!(
            load_tid,
            std::thread::current().id(),
            "model work must not run on the caller thread"
        );
        assert!(
            alive.load(Ordering::SeqCst),
            "worker stays alive until BackgroundEmbed drops"
        );

        drop(embed);
        assert!(
            !alive.load(Ordering::SeqCst),
            "worker thread must exit when BackgroundEmbed is dropped"
        );
    }

    #[test]
    fn dropping_background_embed_while_loaded_exits_immediately_and_drops_on_worker() {
        use engramma_core::format::{At, Note, NoteType};
        use engramma_core::{Confidence, Status};
        use std::thread::ThreadId;
        use std::time::Instant;

        struct DropTracker(Arc<Mutex<Option<ThreadId>>>);
        impl Drop for DropTracker {
            fn drop(&mut self) {
                *self.0.lock().unwrap(/* t */) = Some(std::thread::current().id());
            }
        }
        impl Embedder for DropTracker {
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

        let dir = test_dir();
        let cell = fresh_cell(dir.path());
        cell.add_model("dummy@1", 4).unwrap(/* t */);
        let now = At(time::OffsetDateTime::now_utc());
        let note = Note {
            id: engramma_core::id::new_ulid().unwrap(/* t */),
            note_type: NoteType::Fact,
            title: None,
            body: "Gaia drops the embedder before the 60s timeout.".into(),
            tags: vec![],
            scope: None,
            lang: None,
            source: "test".into(),
            confidence: Confidence::Stated,
            status: Status::Active,
            valid_from: None,
            valid_to: None,
            supersedes: vec![],
            created_at: now,
            updated_at: now,
            extensions: vec![],
        };
        cell.put_note(&note, "t").unwrap(/* t */);

        let load_tid: Arc<Mutex<Option<ThreadId>>> = Arc::new(Mutex::new(None));
        let drop_tid: Arc<Mutex<Option<ThreadId>>> = Arc::new(Mutex::new(None));
        let load_ref = Arc::clone(&load_tid);
        let drop_ref = Arc::clone(&drop_tid);

        // Full 60s timeout: drop must wake the worker immediately instead of waiting 60s.
        let embed = BackgroundEmbed::with_loader(
            dir.path().to_path_buf(),
            cell,
            Arc::new(move |_| {
                *load_ref.lock().unwrap(/* t */) = Some(std::thread::current().id());
                Ok(Some(Arc::new(DropTracker(Arc::clone(&drop_ref)))))
            }),
        );
        let alive = embed.worker_alive_handle();
        embed.schedule();

        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if embed.is_loaded() && embed.is_idle() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(embed.is_loaded());

        let drop_start = Instant::now();
        drop(embed);
        assert!(
            drop_start.elapsed() < Duration::from_secs(2),
            "dropping BackgroundEmbed must not wait for the 60s idle timeout"
        );
        assert!(!alive.load(Ordering::SeqCst));
        assert_eq!(
            *load_tid.lock().unwrap(/* t */),
            *drop_tid.lock().unwrap(/* t */),
            "shutdown drop must also happen on the worker thread"
        );
    }
}
