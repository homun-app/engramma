// SPDX-License-Identifier: Apache-2.0

//! Lazy embedder holder for `engramma serve`.
//!
//! `serve` often stays alive all day as a background service: a user who
//! reads or never accepts a proposal must not pay the RAM of loading the
//! embedding model. The embedder is therefore loaded lazily on first use
//! inside a blocking thread (`OnceLock`), never on the async runtime.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use engramma_core::Cell;
#[cfg(test)]
use engramma_core::EmbedError;
use engramma_core::embed::Embedder;

#[cfg(test)]
pub(super) type EmbedderLoader =
    Arc<dyn Fn(&Path) -> Result<Option<Arc<dyn Embedder>>, EmbedError> + Send + Sync>;

/// Lazily loaded embedder bound to a server's root and cell.
pub(super) struct BackgroundEmbed {
    root: PathBuf,
    #[allow(dead_code)]
    cell: Cell,
    embedder: OnceLock<Option<Arc<dyn Embedder>>>,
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
            loader: Some(loader),
        })
    }

    #[cfg_attr(not(test), allow(dead_code))]
    fn load_embedder(&self) -> Result<Option<Arc<dyn Embedder>>, engramma_core::EmbedError> {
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
    #[cfg_attr(not(test), allow(dead_code))]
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

    #[cfg(test)]
    pub(super) fn is_initialized(&self) -> bool {
        self.embedder.get().is_some()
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
