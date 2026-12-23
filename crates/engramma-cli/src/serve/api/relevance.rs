// SPDX-License-Identifier: Apache-2.0

//! Presentation policy for one calibrated model. Keep every candidate
//! available for inspection, including when a heuristic is wrong.

pub(super) const MODEL: &str = "granite-embedding-97m-multilingual-r2@835ad140";

pub(super) fn in_window(score: f64, best: f64) -> bool {
    score >= 0.78 && score + 0.05 + f64::EPSILON >= best
}

// A weak vector-only match has less support if the best candidate is
// clearly ahead. Use the same gap as the engine's weak-margin test.
pub(super) fn trailing(score: Option<f64>, best: f64, lexical: bool) -> bool {
    !lexical && score.is_some_and(|s| s < 0.82 && best - s > 0.03)
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
}

// A close topic is not necessarily an answer. Look for independent
// evidence of requested amounts, times and explicit identifiers. Never
// require a lexical overlap for a strong cross-language paraphrase.
pub(super) fn supported(
    query: &str,
    content: &str,
    cosine: Option<f64>,
    lexical: bool,
    corroborated: bool,
) -> bool {
    let q = query.trim().to_lowercase();
    let body = content.to_lowercase();
    let tokens: std::collections::HashSet<_> = words(&body).collect();
    let has = |choices: &[&str]| choices.iter().any(|w| tokens.contains(w));
    let mut previous = "";
    let mut overlap = false;
    for w in words(query) {
        let term = w.to_lowercase();
        if tokens.contains(term.as_str()) {
            overlap |= term.chars().count() >= 4
                && !matches!(
                    term.as_str(),
                    "quanto"
                        | "costa"
                        | "prezzo"
                        | "quando"
                        | "dove"
                        | "come"
                        | "what"
                        | "does"
                        | "when"
                        | "where"
                        | "price"
                );
        } else {
            let code = w.chars().any(|c| c.is_ascii_digit()) && w.chars().any(char::is_alphabetic);
            // Avoid treating English names translated in Italian as exact IDs.
            let name = matches!(previous, "a" | "di" | "per" | "da")
                && w.starts_with(char::is_uppercase)
                && w.chars().count() > 2
                && w.chars().skip(1).all(char::is_lowercase);
            if code || name {
                return false;
            }
        }
        previous = w;
    }
    // Preserve short exploratory queries and inflected lexical matches.
    if !lexical
        && !overlap
        && cosine.is_some_and(|score| score < 0.82 && (corroborated || score < 0.80))
    {
        return false;
    }
    if words(&q).any(|term| term == "password") && !tokens.contains("password") {
        return false;
    }
    if q.contains("quanto costa")
        || q.starts_with("prezzo ")
        || q.contains("how much does")
        || q.contains("price of")
    {
        return (overlap
            || cosine.is_some_and(|score| score >= 0.86)
            || q.contains("how much")
            || q.contains("price of"))
            && (body.contains(['€', '$', '£'])
                || has(&[
                    "euro", "euros", "eur", "dollari", "dollars", "gratis", "gratuito", "gratuita",
                    "free",
                ]));
    }
    // House numbers, prices and reference codes are not dates.
    if q.starts_with("quando ")
        || q.contains("che ora")
        || q.starts_with("when ")
        || q.contains("what time")
    {
        let calendar = "oggi domani ieri lunedì martedì mercoledì giovedì venerdì sabato domenica gennaio febbraio marzo aprile maggio giugno luglio agosto settembre ottobre novembre dicembre ore alle mezzogiorno mezzanotte giorni mesi anni today tomorrow yesterday monday tuesday wednesday thursday friday saturday sunday january february march april may june july august september october november december am pm days months years";
        return calendar.split_whitespace().any(|w| tokens.contains(w))
            || tokens
                .iter()
                .any(|w| w.parse::<u16>().is_ok_and(|n| (1000..=2999).contains(&n)))
            || body.as_bytes().windows(3).any(|s| {
                s[0].is_ascii_digit() && matches!(s[1], b':' | b'/') && s[2].is_ascii_digit()
            });
    }
    if q.starts_with("dove ") || q.starts_with("where ") {
        // Only ask for a location cue if this is a location question.
        return has(&[
            "a", "al", "ai", "alla", "alle", "all", "allo", "agli", "in", "nel", "nella", "nello",
            "sul", "sulla", "dal", "dalla", "presso", "vicino", "dietro", "davanti", "sotto",
            "sopra", "via", "piazza", "at", "on", "near", "behind", "under", "inside",
        ]);
    }
    if q.starts_with("quanti ") || q.starts_with("quante ") || q.starts_with("how many ") {
        return tokens.iter().any(|w| w.parse::<u32>().is_ok())
            || has(&[
                "zero", "uno", "una", "due", "tre", "quattro", "cinque", "sei", "sette", "otto",
                "nove", "dieci", "one", "two", "three", "four", "five", "six", "seven", "eight",
                "nine", "ten",
            ]);
    }
    // A short nominal query with a specified subject needs more than
    // just the generic head noun ("password del ...", "prezzo del ...").
    if let [head, "del" | "della" | "dello", subject] = words(&q).collect::<Vec<_>>().as_slice()
        && tokens.contains(head)
        && !tokens.contains(subject)
    {
        return false;
    }
    true
}
#[cfg(test)]
mod tests {
    use super::in_window;
    fn supported(query: &str, content: &str, score: f64) -> bool {
        super::supported(query, content, Some(score), false, false)
    }

    #[test]
    fn lexical_time_match_still_needs_a_date() {
        assert!(!super::supported(
            "quando si terrà la mostra",
            "Piano terra",
            None,
            true,
            true
        ));
    }
    #[test]
    fn lexical_evidence_beats_a_weak_vector_cluster() {
        assert!(!super::supported(
            "contratto medico",
            "Inventario",
            Some(0.81),
            false,
            true
        ));
        assert!(super::supported(
            "progetti",
            "Progetto estivo",
            Some(0.79),
            true,
            true
        ));
        assert!(super::supported(
            "notice periods",
            "Preavviso",
            Some(0.81),
            false,
            false
        ));
    }
    #[test]
    fn only_demote_isolated_low_semantic_matches() {
        assert!(super::trailing(Some(0.815), 0.855, false));
        assert!(!super::trailing(Some(0.815), 0.83, false));
        assert!(!super::trailing(Some(0.815), 0.855, true));
        assert!(!super::trailing(None, 0.855, false));
    }
    #[test]
    fn calibrated_window() {
        assert!(in_window(0.83, 0.88));
        assert!(!in_window(0.829, 0.88));
        assert!(!in_window(0.77, 0.77));
    }
    #[test]
    fn translated_names_and_weak_paraphrases() {
        assert!(supported("train to Rome", "Treno per Roma", 0.89));
        assert!(supported("notice periods", "Preavviso", 0.81));
        assert!(!supported(
            "quanto costa il biglietto",
            "Il corso costa 190 euro",
            0.83
        ));
    }
    #[test]
    fn question_evidence() {
        for (q, b) in [
            (
                "quando parte il bus",
                "Biglietto 12 euro, fermata via Po 37",
            ),
            ("where is the office", "Office closed"),
            ("quanti ospiti", "Ospiti ammessi"),
        ] {
            assert!(!supported(q, b, 0.93), "{q}");
        }
        for (q, b) in [
            ("when does the bus leave", "Bus 17:30"),
            ("where is my bag", "Borsa sotto il tavolo"),
            ("quanti ospiti", "Tre ospiti"),
        ] {
            assert!(supported(q, b, 0.93), "{q}");
        }
    }

    #[test]
    fn specific_questions_need_evidence() {
        for (q, b) in [
            ("quanto costa il treno", "Il treno parte alle 8."),
            ("quando scade la garanzia", "Garanzia inclusa."),
            ("dentista di Luca", "Marta va dal dentista."),
            (
                "password del wifi",
                "La password del computer è sul foglio.",
            ),
            ("ordine AX42", "Ordine AX41 confermato"),
        ] {
            assert!(!supported(q, b, 0.89), "{q}");
        }
    }
    #[test]
    fn keeps_paraphrases_and_actual_answers() {
        for (q, b) in [
            ("doctor for sick animals", "Il veterinario cura il cucciolo"),
            ("where is my car", "La vettura è nel garage"),
            ("quanto costa il treno", "Biglietto ferroviario 34 €"),
            ("quando parte il treno", "Partenza domani alle 8"),
            ("treno per Roma", "Partenza per Roma"),
        ] {
            assert!(supported(q, b, 0.86), "{q}");
        }
    }
}
