// SPDX-License-Identifier: Apache-2.0

//! Shared post-write embedding pass for the CLI and `engramma serve`.

use engramma_core::embed::Embedder;
use engramma_core::{Cell, CellError, EmbedPendingReport, ModelRow, ModelState};

/// A shared local model can be registered without opening weights. Never
/// expand a remote provider's scope to additional cells.
pub(crate) fn local_spec(root: &std::path::Path) -> Option<engramma_embed::ModelSpec> {
    let cfg = engramma_embed::config::load_config(root).ok()??;
    if cfg.kind != "builtin" {
        return None;
    }
    engramma_embed::resolve(&engramma_embed::model_root(), &cfg.model)
        .ok()
        .map(|(spec, _)| spec)
}

pub(crate) fn archive_names(root: &std::path::Path) -> Vec<String> {
    let mut names = Vec::new();
    if let Ok(files) = std::fs::read_dir(root.join("cells")) {
        for entry in files.flatten() {
            let file = entry.file_name();
            if entry.file_type().is_ok_and(|t| t.is_file())
                && let Some(file) = file.to_str()
                && let Some(name) = file.strip_suffix(".sqlite")
                && engramma_core::snapshot_of(file).is_none()
                && engramma_core::grants::is_cell_name(name)
            {
                names.push(name.to_owned());
            }
        }
    }
    names.sort();
    names
}

pub(crate) fn align(cell: &Cell, spec: &engramma_embed::ModelSpec) -> Result<(), CellError> {
    if target_model(cell)?.is_none_or(|m| m.model != spec.model_id()) {
        cell.align_local_model(&spec.model_id(), spec.dim)?;
    }
    Ok(())
}

/// Maximum notes embedded in a single post-write pass.
pub(crate) const WRITE_EMBED_BATCH: usize = 512;

/// The cell's target embedding model: the `building` model if one exists,
/// otherwise the `ready` model. Matches `Cell::embed_pending`'s own target
/// selection.
pub(crate) fn target_model(cell: &Cell) -> Result<Option<ModelRow>, CellError> {
    let models = cell.models()?;
    Ok(models
        .iter()
        .find(|m| m.state == ModelState::Building)
        .or_else(|| models.iter().find(|m| m.state == ModelState::Ready))
        .cloned())
}

/// Embed up to `max` pending notes when an embedder is present and matches
/// the cell's target model.
///
/// - No embedder (`None`) → `Ok(None)`.
/// - No target model, or the embedder's model id differs from the cell's
///   target → `Ok(None)` silently (notes stay pending for `engramma embed`).
/// - Otherwise runs `cell.embed_pending(embedder, max)`.
pub(crate) fn embed_pending_if_target(
    cell: &Cell,
    embedder: Option<&dyn Embedder>,
    max: usize,
) -> Result<Option<EmbedPendingReport>, CellError> {
    let Some(embedder) = embedder else {
        return Ok(None);
    };
    let target_ok = target_model(cell)
        .ok()
        .flatten()
        .is_some_and(|m| m.model == embedder.model_id());
    if !target_ok {
        return Ok(None);
    }
    cell.embed_pending(embedder, max).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    use engramma_core::format::{At, Note, NoteType};
    use engramma_core::{Confidence, EmbedError, Status, TextKind};

    struct FakeEmbedder {
        id: &'static str,
        dim: usize,
    }

    impl Embedder for FakeEmbedder {
        fn model_id(&self) -> &str {
            self.id
        }

        fn dim(&self) -> usize {
            self.dim
        }

        fn max_tokens(&self) -> usize {
            8_192
        }

        fn embed(&self, texts: &[&str], _kind: TextKind) -> Result<Vec<Vec<f32>>, EmbedError> {
            Ok(texts.iter().map(|_| vec![0.25_f32; self.dim]).collect())
        }
    }

    fn test_cell() -> (tempfile::TempDir, Cell) {
        let dir = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .unwrap(/* t */);
        let cell = Cell::create_unjudged(&dir.path().join("default.sqlite"), "default", "t").unwrap(/* t */);
        (dir, cell)
    }

    fn put_fact(cell: &Cell, body: &str) {
        let now = At(time::OffsetDateTime::now_utc());
        let note = Note {
            id: engramma_core::id::new_ulid().unwrap(/* t */),
            note_type: NoteType::Fact,
            title: None,
            body: body.to_string(),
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
    }

    #[test]
    fn none_embedder_and_wrong_target_are_silent_noops() {
        let (_dir, cell) = test_cell();
        put_fact(&cell, "Claudio lives in Milan.");

        // No embedder.
        assert_eq!(
            embed_pending_if_target(&cell, None, WRITE_EMBED_BATCH).unwrap(/* t */),
            None
        );

        let fake = FakeEmbedder {
            id: "fake@1",
            dim: 8,
        };
        // No target model registered on the cell yet.
        assert_eq!(
            embed_pending_if_target(&cell, Some(&fake), WRITE_EMBED_BATCH).unwrap(/* t */),
            None
        );

        // Cell targets a different model.
        cell.add_model("other@2", 8).unwrap(/* t */);
        assert_eq!(
            embed_pending_if_target(&cell, Some(&fake), WRITE_EMBED_BATCH).unwrap(/* t */),
            None
        );
        let vectors = cell
            .debug_column("SELECT CAST(COUNT(*) AS TEXT) FROM note_vectors")
            .unwrap(/* t */);
        assert_eq!(vectors, vec!["0"]);
    }

    #[test]
    fn matching_target_embeds_and_promotes_building_model() {
        let (_dir, cell) = test_cell();
        put_fact(&cell, "Gaia works in Turin.");
        cell.add_model("fake@1", 8).unwrap(/* t */);

        let fake = FakeEmbedder {
            id: "fake@1",
            dim: 8,
        };
        let report = embed_pending_if_target(&cell, Some(&fake), WRITE_EMBED_BATCH)
            .unwrap(/* t */)
            .expect(/* t */ "embed ran");
        assert_eq!(report.done, 1);
        assert_eq!(report.remaining, 0);
        assert_eq!(report.promoted.as_deref(), Some("fake@1"));
    }

    #[test]
    fn blue_green_prefers_building_model_over_ready() {
        let (_dir, cell) = test_cell();
        put_fact(&cell, "Orion orbits.");
        let old = FakeEmbedder { id: "a@1", dim: 8 };
        let next = FakeEmbedder { id: "b@2", dim: 8 };

        cell.add_model("a@1", 8).unwrap(/* t */);
        embed_pending_if_target(&cell, Some(&old), WRITE_EMBED_BATCH).unwrap(/* t */);
        // Start blue/green swap to b@2 while a@1 is Ready.
        cell.add_model("b@2", 8).unwrap(/* t */);

        // Old model is no longer the embed target → silent noop.
        assert_eq!(
            embed_pending_if_target(&cell, Some(&old), WRITE_EMBED_BATCH).unwrap(/* t */),
            None
        );
        // Building model IS the target → embeds and promotes.
        let report = embed_pending_if_target(&cell, Some(&next), WRITE_EMBED_BATCH)
            .unwrap(/* t */)
            .expect(/* t */ "building model embeds");
        assert_eq!(report.done, 1);
        assert_eq!(report.promoted.as_deref(), Some("b@2"));
    }
}
