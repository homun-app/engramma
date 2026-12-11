// SPDX-License-Identifier: Apache-2.0

//! Does a message ask to REMEMBER something? The one question the hook
//! `UserPromptSubmit` asks of every prompt, in the six languages of the
//! stemmer (it, en, fr, de, es, pt).
//!
//! A message asks to remember when one of its sentences carries one of the
//! [`PHRASES`] — whole words, whatever the case and the accents. A sentence
//! that ends with `?` does not count («do you remember the meeting?» asks to
//! recall), nor a phrase spoken of oneself («I remember that…» says what one
//! remembers): both mention the memory, neither asks to save anything in it.

/// The phrases that ask to remember, per language, in their normal form
/// ([`normal`]): lowercase, without accents, the words joined by one space.
/// Every phrase has a message of its own in the tests, and no language has
/// fewer than the others.
const PHRASES: [(&str, &[&str]); 6] = [
    (
        "it",
        &[
            "ricorda che",
            "ricordati che",
            "ricordatelo",
            "tieni a mente",
            "salva in memoria",
            "memorizza",
            "ricorda questo",
            "tieni presente",
            "non dimenticare",
        ],
    ),
    (
        "en",
        &[
            "remember that",
            "remember this",
            "save this",
            "keep in mind",
            "note that",
            "don't forget",
            "dont forget",
            "please remember",
            "make a note",
        ],
    ),
    (
        "fr",
        &[
            "souviens toi que",
            "rappelle toi que",
            "retiens que",
            "garde en memoire",
            "n'oublie pas",
            "retiens bien",
            "memorise que",
            "enregistre que",
            "note bien que",
        ],
    ),
    (
        "de",
        &[
            "merk dir",
            "merke dir",
            "denk daran",
            "speichere",
            "vergiss nicht",
            "behalte im kopf",
        ],
    ),
    (
        "es",
        &[
            "recuerda que",
            "acuerdate de que",
            "ten en cuenta",
            "guarda en memoria",
            "no olvides",
            "memoriza",
            "recuerda esto",
            "ten presente",
        ],
    ),
    (
        "pt",
        &[
            "lembra que",
            "lembre se que",
            "memoriza",
            "guarda na memoria",
            "nao esquecas",
            "nao esqueca",
            "lembra te que",
            "tem em mente",
            "lembra isso",
        ],
    ),
];

/// The subject pronouns that turn a phrase into a statement about oneself
/// («I remember that…», «Je retiens que…»): one says what one remembers,
/// one does not ask to save anything.
const FIRST_PERSON: [&str; 19] = [
    "i", "i'd", "i'll", "i've", "i'm", "we", "we'd", "we'll", "we've", "io", "noi", "je", "nous",
    "ich", "wir", "yo", "nosotros", "eu", "nos",
];

/// Does `prompt` ask to save something in the memory?
pub fn asks_to_remember(prompt: &str) -> bool {
    sentences(prompt).into_iter().any(asks_in)
}

/// Does this sentence ask to remember?
fn asks_in(sentence: &str) -> bool {
    // a question about the memory («do you remember the meeting?») asks to
    // recall, not to save
    if is_question(sentence) {
        return false;
    }
    let words = words_of(sentence);
    PHRASES
        .iter()
        .flat_map(|(_, phrases)| phrases.iter())
        .any(|phrase| is_said(&words, phrase))
}

/// Whether a sentence ends with `?`, however it is closed
/// (`(do you remember?)`, `«ti ricordi?»`).
fn is_question(sentence: &str) -> bool {
    sentence
        .trim_end()
        .trim_end_matches([')', ']', '}', '"', '\'', '»', '”', '’'])
        .ends_with('?')
}

/// Is `phrase` in `words`, and not spoken of oneself?
fn is_said(words: &[String], phrase: &str) -> bool {
    let phrase: Vec<&str> = phrase.split(' ').collect();
    words
        .windows(phrase.len())
        .enumerate()
        .any(|(i, window)| window == phrase.as_slice() && !is_first_person(words, i))
}

/// The words before `at` make the phrase a statement of the speaker.
fn is_first_person(words: &[String], at: usize) -> bool {
    at > 0 && FIRST_PERSON.contains(&words[at - 1].as_str())
}

/// The sentences of a text. A `.`, a `!` or a `?` ends one when a space
/// follows it or nothing does (the `?` of an address ends nothing); a `;`
/// and a new line end one always.
fn sentences(text: &str) -> Vec<&str> {
    let letters: Vec<(usize, char)> = text.char_indices().collect();
    let mut out = Vec::new();
    let mut start = 0;
    for (i, &(at, c)) in letters.iter().enumerate() {
        let ends = match c {
            ';' | '\n' => true,
            '.' | '!' | '?' => letters
                .get(i + 1)
                .is_none_or(|(_, next)| next.is_whitespace()),
            _ => false,
        };
        if ends {
            let end = at + c.len_utf8();
            out.push(&text[start..end]);
            start = end;
        }
    }
    if start < text.len() {
        out.push(&text[start..]);
    }
    out
}

/// The words of a text, in their normal form.
fn words_of(text: &str) -> Vec<String> {
    normal(text)
        .split(' ')
        .filter(|word| !word.is_empty())
        .map(str::to_string)
        .collect()
}

/// The normal form of a text: lowercase, without accents, the apostrophes
/// all the same, and a space for everything else that is not a word. An
/// apostrophe stays only inside a word (`don't`, `l'équipe`).
fn normal(text: &str) -> String {
    let letters: Vec<char> = text
        .chars()
        .flat_map(|c| c.to_lowercase())
        .map(|c| match c {
            '’' | '‘' | '′' | 'ʼ' => '\'',
            _ => unaccented(c),
        })
        .collect();
    let mut out = String::with_capacity(letters.len());
    let mut on_word = false;
    for (i, &c) in letters.iter().enumerate() {
        let inside = c == '\''
            && on_word
            && letters
                .get(i + 1)
                .is_some_and(|next| next.is_alphanumeric());
        if c.is_alphanumeric() || inside {
            out.push(c);
            on_word = true;
        } else {
            if on_word {
                out.push(' ');
            }
            on_word = false;
        }
    }
    out
}

/// The letter without its accent, for the letters of the six languages.
fn unaccented(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u',
        'ñ' => 'n',
        'ç' => 'c',
        _ => c,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `(language, message, asks to remember)`.
    const CASES: &[(&str, &str, bool)] = &[
        // Italian
        (
            "it",
            "Ricorda che Marta ha spostato il lancio al 3 febbraio 2027.",
            true,
        ),
        (
            "it",
            "Ricordati che la riunione di martedì è annullata.",
            true,
        ),
        ("it", "Ricordatelo: il deploy del venerdì è sospeso.", true),
        (
            "it",
            "Tieni a mente che il server va riavviato dopo l'aggiornamento.",
            true,
        ),
        (
            "it",
            "Salva in memoria che il cliente preferisce i report brevi.",
            true,
        ),
        (
            "it",
            "Memorizza questo: la sede di Milano chiude alle 18.",
            true,
        ),
        (
            "it",
            "Tieni presente che Jonas lavora da remoto il venerdì.",
            true,
        ),
        ("it", "Ricorda questo: la demo è il 20 gennaio.", true),
        (
            "it",
            "Non dimenticare che il backup notturno fallisce la domenica.",
            true,
        ),
        ("it", "RICORDA CHE LA DEMO È ALLE 15.", true),
        (
            "it",
            "Per favore, ricordati che domani c'è il dentista.",
            true,
        ),
        ("it", "Ti ricordi cosa ho detto ieri?", false),
        ("it", "Io ricordo che la riunione era di lunedì.", false),
        ("it", "Mi ricordo bene quel ristorante.", false),
        ("it", "Ricordati di comprare il latte.", false),
        ("it", "Quanto costa ricordare un fatto?", false),
        // English
        (
            "en",
            "Remember that Marta moved the Kite launch to 3 February 2027.",
            true,
        ),
        (
            "en",
            "Remember this: the harbor office closes at 4 on Fridays.",
            true,
        ),
        (
            "en",
            "Save this for later: the staging key rotates on Monday.",
            true,
        ),
        (
            "en",
            "Keep in mind that the reviewer rejects inferred facts.",
            true,
        ),
        (
            "en",
            "Note that the release is signed with the new key from now on.",
            true,
        ),
        ("en", "Don't forget that the demo is on 20 January.", true),
        ("en", "Dont forget the demo is on Tuesday.", true),
        ("en", "Please remember the standup moved to 9:30.", true),
        (
            "en",
            "Make a note: the API rate limit is 60 requests a minute.",
            true,
        ),
        ("en", "Don’t forget to tell the team.", true),
        ("en", "Remember this: https://example.test/a?b=1", true),
        ("en", "do you remember the meeting?", false),
        ("en", "I remember when we…", false),
        ("en", "I remember that the demo was on Tuesday.", false),
        ("en", "I'd note that this fails only on weekends.", false),
        ("en", "Remember that we met in Rome?", false),
        // French
        ("fr", "Souviens-toi que Marta a déménagé à Lyon.", true),
        (
            "fr",
            "Rappelle-toi que la réunion du lundi est annulée.",
            true,
        ),
        ("fr", "Rappelle toi que la réunion est annulée.", true),
        ("fr", "Retiens que le serveur redémarre à midi.", true),
        (
            "fr",
            "Garde en mémoire que le client préfère les rapports courts.",
            true,
        ),
        ("fr", "N'oublie pas que la démo est le 20 janvier.", true),
        ("fr", "N’oublie pas de prévenir l’équipe.", true),
        ("fr", "Retiens bien : la bibliothèque ferme à 18 h.", true),
        ("fr", "Mémorise que le bureau de Lyon ferme en août.", true),
        ("fr", "Enregistre que la bibliothèque ferme en août.", true),
        ("fr", "Note bien que la démo a changé de jour.", true),
        ("fr", "te souviens-tu de…?", false),
        ("fr", "Je me souviens que la réunion était lundi.", false),
        ("fr", "Je retiens que le serveur redémarre à midi.", false),
        ("fr", "Tu te rappelles de notre voyage ?", false),
        ("fr", "Peux-tu me rappeler ce qu'on a décidé ?", false),
        // German
        (
            "de",
            "Merk dir, dass Marta den Launch auf Februar verschoben hat.",
            true,
        ),
        ("de", "Merke dir, dass die Demo am 20. Januar ist.", true),
        (
            "de",
            "Denk daran, dass der Server nach dem Update neu startet.",
            true,
        ),
        (
            "de",
            "Speichere, dass der Kunde kurze Berichte bevorzugt.",
            true,
        ),
        (
            "de",
            "Vergiss nicht, dass die Demo am 20. Januar ist.",
            true,
        ),
        (
            "de",
            "Behalte im Kopf, dass der Reviewer inferierte Fakten ablehnt.",
            true,
        ),
        (
            "de",
            "Speichere dir, dass das Büro freitags um 16 Uhr schließt.",
            true,
        ),
        ("de", "Speichere das: der Server startet um 8 neu.", true),
        ("de", "Merk dir, ich trink keinen Kaffee.", true),
        ("de", "Vergiss nicht, das Team zu informieren.", true),
        ("de", "VERGISS NICHT, DIE DEMO VORZUBEREITEN.", true),
        ("de", "erinnerst du dich…?", false),
        (
            "de",
            "Ich erinnere mich, dass die Demo am Dienstag war.",
            false,
        ),
        ("de", "Der Speicher ist voll.", false),
        ("de", "Ich merke mir, dass du lieber Kaffee trinkst.", false),
        ("de", "Kannst du dich daran erinnern?", false),
        // Spanish
        (
            "es",
            "Recuerda que Marta cambió el lanzamiento al 3 de febrero de 2027.",
            true,
        ),
        (
            "es",
            "Acuérdate de que la reunión del lunes se cancela.",
            true,
        ),
        (
            "es",
            "Ten en cuenta que el revisor rechaza los hechos inferidos.",
            true,
        ),
        (
            "es",
            "Guarda en memoria que el cliente prefiere informes breves.",
            true,
        ),
        ("es", "No olvides que la demo es el 20 de enero.", true),
        ("es", "Memoriza esto: la oficina cierra a las 18.", true),
        (
            "es",
            "Ten presente que Jonas trabaja en remoto los viernes.",
            true,
        ),
        ("es", "Recuerda esto: la demo es el 20 de enero.", true),
        ("es", "acuérdate de que la demo es el 20 de enero", true),
        ("es", "No olvides avisar al equipo.", true),
        ("es", "Memoriza que la oficina cierra a las 18.", true),
        ("es", "¿recuerdas…?", false),
        ("es", "Yo recuerdo que la reunión era el lunes.", false),
        ("es", "Me acuerdo de ese restaurante.", false),
        ("es", "¿Te acuerdas de la reunión?", false),
        ("es", "¿Puedes recordarme lo que decidimos?", false),
        // Portuguese
        (
            "pt",
            "Lembra que a Marta mudou o lançamento para 3 de fevereiro de 2027.",
            true,
        ),
        (
            "pt",
            "Lembre-se que a reunião de segunda é cancelada.",
            true,
        ),
        ("pt", "Memoriza isto: o escritório fecha às 18.", true),
        (
            "pt",
            "Guarda na memória que o cliente prefere relatórios curtos.",
            true,
        ),
        ("pt", "Não esqueças que a demo é dia 20 de janeiro.", true),
        ("pt", "Não esqueça que a demo é dia 20 de janeiro.", true),
        ("pt", "Lembra-te que o servidor reinicia ao meio-dia.", true),
        (
            "pt",
            "Tem em mente que o revisor rejeita fatos inferidos.",
            true,
        ),
        ("pt", "Lembra isso: a demo é dia 20 de janeiro.", true),
        ("pt", "Memoriza: o escritório fecha às 18.", true),
        ("pt", "Não esqueças de avisar a equipa.", true),
        ("pt", "você lembra…?", false),
        ("pt", "Você lembra que a reunião era segunda?", false),
        ("pt", "Eu lembro que a reunião era segunda.", false),
        ("pt", "Eu me lembro muito bem desse restaurante.", false),
        ("pt", "Lembra-te de comprar leite.", false),
    ];

    #[test]
    fn the_table_says_what_asks_to_remember_and_what_does_not() {
        for (lang, text, asks) in CASES {
            assert_eq!(asks_to_remember(text), *asks, "{lang}: {text:?}");
        }
    }

    #[test]
    fn no_language_has_fewer_cases_than_the_others() {
        // the languages are the ones of the phrases, no other
        let languages: Vec<&str> = PHRASES.iter().map(|(lang, _)| *lang).collect();
        assert!(
            CASES.iter().all(|(lang, ..)| languages.contains(lang)),
            "a case speaks a language that has no phrases"
        );
        let count = |lang: &str, asks: bool| {
            CASES
                .iter()
                .filter(|(l, _, a)| *l == lang && *a == asks)
                .count()
        };
        let first = (count(languages[0], true), count(languages[0], false));
        assert!(first.0 >= 4 && first.1 >= 2, "{}: {first:?}", languages[0]);
        for lang in languages {
            assert_eq!((count(lang, true), count(lang, false)), first, "{lang}");
        }
    }

    #[test]
    fn every_phrase_has_a_message_of_its_own() {
        for (lang, phrases) in PHRASES {
            for phrase in phrases {
                let said = CASES.iter().any(|(l, text, asks)| {
                    *l == lang
                        && *asks
                        && words_of(text)
                            .windows(phrase.split(' ').count())
                            .any(|w| w.join(" ") == *phrase)
                });
                assert!(said, "`{lang}`: the phrase `{phrase}` asks in no message");
            }
        }
    }

    #[test]
    fn a_message_without_those_words_asks_nothing() {
        for text in [
            "",
            "   ",
            "what did Marta say?",
            "Fix the failing test in search.rs and run cargo test.",
            "Ricordami cosa abbiamo deciso.",
        ] {
            assert!(!asks_to_remember(text), "{text:?}");
        }
    }

    #[test]
    fn a_question_beside_a_request_does_not_hide_it() {
        assert!(asks_to_remember(
            "Tutto bene?\nRicorda che la demo è il 20 gennaio."
        ));
        assert!(asks_to_remember(
            "Do you remember the meeting? Please remember that the demo moved."
        ));
    }

    #[test]
    fn a_question_is_one_however_it_is_closed() {
        for text in [
            "(Do you remember the meeting?)",
            "«Ti ricordi cosa ho detto?»",
            "[Você lembra que a reunião era segunda?]",
            "  Remember that we met in Rome?  ",
        ] {
            assert!(!asks_to_remember(text), "{text:?}");
        }
    }

    #[test]
    fn the_words_are_whole_words() {
        // «ricordatelo» is a phrase; a longer word is not
        assert!(asks_to_remember("Ricordatelo: la demo è il 20 gennaio."));
        assert!(!asks_to_remember(
            "Ricordatelolooo: la demo è il 20 gennaio."
        ));
        // the verb of a phrase is not its verb: «Speicher» (the noun) is not «speichere»
        assert!(!asks_to_remember("Speicher das ist voll."));
    }

    #[test]
    fn the_normal_form_folds_the_case_the_accents_and_the_punctuation() {
        assert_eq!(
            normal("  N’OUBLIE PAS, l’équipe ! "),
            "n'oublie pas l'equipe "
        );
        assert_eq!(normal("Souviens—toi\tque"), "souviens toi que");
        assert_eq!(normal("“„Note” that"), "note that");
        assert_eq!(words_of("Rappelle-toi que…").join(" "), "rappelle toi que");
    }
}
