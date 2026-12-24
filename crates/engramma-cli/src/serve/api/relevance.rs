// SPDX-License-Identifier: Apache-2.0

//! Which results the app shows first, for one calibrated model. It only
//! compares scores, never the words of a question, so every language gets
//! the same treatment. The other candidates stay available for inspection.

pub(super) const MODEL: &str = "granite-embedding-97m-multilingual-r2@835ad140";

/// Below this cosine two texts are not related for this model.
const FLOOR: f64 = 0.78;
/// Largest distance from the best cosine when the text search found it too.
const CONFIRMED: f64 = 0.05;
/// The same distance for a result close in meaning only.
const MEANING_ONLY: f64 = 0.025;

/// Whether a result is shown at once. `text_rank` is its place in the text
/// search of its cell, when it has one.
pub(super) fn is_primary(cosine: Option<f64>, best: f64, text_rank: Option<usize>) -> bool {
    let Some(cosine) = cosine else {
        // Outside the vector shortlist there is no distance to compare.
        // Keep the best text match: it may be an exact code or name.
        return text_rank == Some(1);
    };
    let gap = if text_rank.is_some() {
        CONFIRMED
    } else {
        MEANING_ONLY
    };
    cosine >= FLOOR && cosine + gap + f64::EPSILON >= best
}

#[cfg(test)]
mod tests {
    use super::is_primary;

    #[test]
    fn a_text_match_may_be_further_from_the_best() {
        assert!(is_primary(Some(0.83), 0.88, Some(4)));
        assert!(!is_primary(Some(0.829), 0.88, Some(1)));
        assert!(!is_primary(Some(0.83), 0.88, None));
    }

    #[test]
    fn meaning_alone_must_be_near_the_best() {
        assert!(is_primary(Some(0.855), 0.88, None));
        assert!(!is_primary(Some(0.854), 0.88, None));
    }

    #[test]
    fn nothing_is_shown_below_the_floor() {
        assert!(is_primary(Some(0.78), 0.78, None));
        assert!(!is_primary(Some(0.779), 0.779, Some(1)));
    }

    #[test]
    fn only_the_best_text_match_needs_no_distance() {
        assert!(is_primary(None, 0.88, Some(1)));
        assert!(!is_primary(None, 0.88, Some(2)));
        assert!(!is_primary(None, 0.88, None));
    }
}
