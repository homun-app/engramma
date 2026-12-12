// SPDX-License-Identifier: Apache-2.0

//! Lazy background embedder for `engramma serve`.
//!
//! `serve` often stays alive all day as a background service: a user who
//! reads or never accepts a proposal must not pay the RAM of loading the
//! embedding model. The embedder is therefore loaded lazily on first use
//! inside a blocking thread (`OnceLock`), never on the async runtime.
//!
//! At most one embedding pass runs at a time. Any write that arrives while
//! a pass is in flight sets a single `again` flag so the worker runs one
//! follow-up pass when the current one finishes: no unbounded queue, and a
//! burst of approvals coalesces into at most two passes.

#[cfg(test)]
use std::path::Path;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use engramma_core::embed::Embedder;
use engramma_core::{Cell, EmbedError};

use crate::embedding::{WRITE_EMBED_BATCH, embed_pending_if_target, target_model};

#[cfg(test)]
pub(super) type EmbedderLoader =
    Arc<dyn Fn(&Path) -> Result<Option<Arc<dyn Embedder>>, EmbedError> + Send + Sync>;

/// Coalescing state for the single-flight background worker.
struct PassState {
    running: bool,
    again: bool,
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

/// Lazily loaded embedder and single-flight background worker bound to a
/// server's root and cell.
pub(super) struct BackgroundEmbed {
    root: PathBuf,
    cell: Cell,
    embedder: OnceLock<Option<Arc<dyn Embedder>>>,
    pass: Mutex<PassState>,
    #[cfg(test)]
    loader: Option<EmbedderLoader>,
}

impl BackgroundEmbed {
    /// A lazy holder for production: loads via
    /// [`engramma_embed::config::load_embedder`] on first use.
    pub(super) fn new(root: PathBuf, cell: Cell) -> Arc<Self> {
        Arc::new(Self {
            root,
            cell,
            embedder: OnceLock::new(),
            pass: Mutex::new(PassState {
                running: false,
                again: false,
            }),
            #[cfg(test)]
            loader: None,
        })
    }

    /// Test-only constructor with an injected embedder loader, so tests never
    /// download or open a real model.
    #[cfg(test)]
    pub(super) fn with_loader(root: PathBuf, cell: Cell, loader: EmbedderLoader) -> Arc<Self> {
        Arc::new(Self {
            root,
            cell,
            embedder: OnceLock::new(),
            pass: Mutex::new(PassState {
                running: false,
                again: false,
            }),
            loader: Some(loader),
        })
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

    /// Schedule the startup catch-up check in the background.
    ///
    /// Checks on a blocking thread whether an embedder is configured and
    /// whether the cell has pending notes for the target model BEFORE loading
    /// the embedder; when nothing waits, the model is never loaded.
    pub(super) fn schedule_startup(self: &Arc<Self>) {
        self.enqueue(true);
    }

    fn enqueue(self: &Arc<Self>, startup: bool) {
        if matches!(self.embedder.get(), Some(None)) {
            return;
        }
        let should_spawn = {
            let mut guard = match self.pass.lock() {
                Ok(g) => g,
                Err(poisoned) => poisoned.into_inner(),
            };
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

    /// Return the configured embedder, loading it once on first call.
    ///
    /// Must only be called from a blocking thread, never directly on the
    /// async runtime.
    pub(super) fn get_or_load(&self) -> Option<&Arc<dyn Embedder>> {
        self.embedder
            .get_or_init(|| match self.load_embedder() {
                Ok(Some(embedder)) => Some(embedder),
                Ok(None) => None,
                Err(e) => {
                    eprintln!("engramma serve: an embedder is configured but unusable: {e}");
                    None
                }
            })
            .as_ref()
    }

    /// Single-flight worker loop running on a blocking thread.
    fn run_loop(&self, mut check_pending_first: bool) {
        struct ResetOnPanic<'a>(&'a Mutex<PassState>);
        impl Drop for ResetOnPanic<'_> {
            fn drop(&mut self) {
                let mut guard = match self.0.lock() {
                    Ok(g) => g,
                    Err(poisoned) => poisoned.into_inner(),
                };
                guard.running = false;
                guard.again = false;
            }
        }
        let panic_guard = ResetOnPanic(&self.pass);

        loop {
            if check_pending_first {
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
                let mut guard = match self.pass.lock() {
                    Ok(g) => g,
                    Err(poisoned) => poisoned.into_inner(),
                };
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
    /// thread and checks config + `Cell::pending_embeddings()` without loading
    /// the model weights.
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
                let _ = self.embedder.set(None);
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

    /// Check under `pass` whether another write arrived while the last pass
    /// ran; if not, release the single-flight slot atomically.
    fn finish_or_continue(&self) -> bool {
        let mut guard = match self.pass.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        if guard.again {
            guard.again = false;
            true
        } else {
            guard.running = false;
            false
        }
    }

    /// Run one `embed_pending_if_target` pass. Returns `true` when more notes
    /// still wait after progress was made (`remaining > 0 && done > 0`).
    fn run_one_pass(&self) -> bool {
        if self.embedder.get().is_none() && matches!(target_model(&self.cell), Ok(None)) {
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

    #[cfg(test)]
    pub(super) fn is_initialized(&self) -> bool {
        self.embedder.get().is_some()
    }

    #[cfg(test)]
    pub(super) fn is_idle(&self) -> bool {
        let guard = match self.pass.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        !guard.running && !guard.again
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::serve::testkit::test_dir;
    use engramma_core::TextKind;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct DummyEmbedder;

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
                Ok(Some(Arc::new(DummyEmbedder)))
            }),
        );
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        let first = embed.get_or_load().expect(/* t */ "embedder loaded");
        assert_eq!(first.model_id(), "dummy@1");
        let second = embed.get_or_load().expect(/* t */ "reused");
        assert!(Arc::ptr_eq(first, second));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }
}
