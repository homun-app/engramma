// SPDX-License-Identifier: Apache-2.0

//! The question of one search over several cells: its vector is computed
//! once, by the first cell that does not have it already, and an embedder
//! that does not answer is asked once.

use std::sync::{Arc, Mutex, PoisonError};

use engramma_core::EmbedError;
use engramma_core::embed::{Embedder, TextKind};

pub(crate) struct Question {
    embedder: Arc<dyn Embedder>,
    answer: Mutex<Option<Result<Vec<Vec<f32>>, ()>>>,
}

impl Question {
    pub(crate) fn new(embedder: Arc<dyn Embedder>) -> Self {
        Self {
            embedder,
            answer: Mutex::new(None),
        }
    }

    /// The embedder was asked, and did not answer.
    pub(crate) fn failed(&self) -> bool {
        matches!(
            *self.answer.lock().unwrap_or_else(PoisonError::into_inner),
            Some(Err(_))
        )
    }
}

impl Embedder for Question {
    fn model_id(&self) -> &str {
        self.embedder.model_id()
    }

    fn dim(&self) -> usize {
        self.embedder.dim()
    }

    fn max_tokens(&self) -> usize {
        self.embedder.max_tokens()
    }

    /// `texts` is the question, the same at every call.
    fn embed(&self, texts: &[&str], kind: TextKind) -> Result<Vec<Vec<f32>>, EmbedError> {
        self.answer
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_or_insert_with(|| {
                self.embedder.embed(texts, kind).map_err(|_| {
                    // Not the error: it may carry what the endpoint
                    // answered, the question with it, and the assistants
                    // keep what is written here in their logs.
                    eprintln!("engramma: searching by words alone, the embedder failed");
                })
            })
            .clone()
            .map_err(|()| EmbedError::Remote("the embedder failed".into()))
    }

    fn approx_tokens(&self, text: &str) -> usize {
        self.embedder.approx_tokens(text)
    }
}
