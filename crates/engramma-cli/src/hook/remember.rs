//! Does a message ask to REMEMBER something? The one question the hook
//! `UserPromptSubmit` asks of every prompt, in the six languages of the
//! stemmer (it, en, fr, de, es, pt).
//!
//! A message asks to remember when one of its sentences carries one of the
//! [`PHRASES`] — whole words, whatever the case and the accents. Only the
//! phrases that speak of the MEMORY are phrases: an instruction about the
//! work in hand is not a fact to remember, whatever its words. «Save this
//! file», «don't forget the tests», «note that this fails» are a session of
//! code, and give no reminder — so `save this`, `don't forget`, `note that`
//! and the like are not in the table.
//!
//! Two more things mention the memory without asking to save anything in
//! it, and do not count: a sentence that ends with `?` («do you remember the
//! meeting?» asks to recall), and a phrase spoken of oneself («I remember
//! that…» says what one remembers).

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
        ],
    ),
    (
        "en",
        &[
            "remember that",
            "remember this",
            "keep in mind",
            "please remember",
        ],
    ),
    (
        "fr",
        &[
            "souviens toi que",
            "rappelle toi que",
            "retiens que",
            "garde en memoire",
            "retiens bien",
            "memorise que",
            "enregistre que",
        ],
    ),
    (
        "de",
        &[
            // «speichere» is how one saves a file: not here
            "merk dir",
            "merke dir",
            "denk daran",
        ],
    ),
    (
        "es",
        &[
            "recuerda que",
            "acuerdate de que",
            "ten en cuenta",
            "guarda en memoria",
            "memoriza",
            "recuerda esto",
        ],
    ),
    (
        "pt",
        &[
            "lembra que",
            "lembre se que",
            "memoriza",
            "guarda na memoria",
            "lembra te que",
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

    /// Where a message comes from: a chat, or a session of code — where
    /// most of the words of the phrases are instructions about the work.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Origin {
        Chat,
        Code,
    }

    /// `(language, message, asks to remember, where it comes from)`.
    const CASES: &[(&str, &str, bool, Origin)] = &[
        // Italian
        (
            "it",
            "Ricorda che Marta ha spostato il lancio al 3 febbraio 2027.",
            true,
            Origin::Chat,
        ),
        (
            "it",
            "Ricordati che la riunione di martedì è annullata.",
            true,
            Origin::Chat,
        ),
        (
            "it",
            "Ricordatelo: il deploy del venerdì è sospeso.",
            true,
            Origin::Chat,
        ),
        (
            "it",
            "Tieni a mente che il server va riavviato dopo l'aggiornamento.",
            true,
            Origin::Chat,
        ),
        (
            "it",
            "Salva in memoria che il cliente preferisce i report brevi.",
            true,
            Origin::Chat,
        ),
        (
            "it",
            "Memorizza questo: la sede di Milano chiude alle 18.",
            true,
            Origin::Chat,
        ),
        (
            "it",
            "Ricorda questo: la demo è il 20 gennaio.",
            true,
            Origin::Chat,
        ),
        ("it", "RICORDA CHE LA DEMO È ALLE 15.", true, Origin::Chat),
        (
            "it",
            "Per favore, ricordati che domani c'è il dentista.",
            true,
            Origin::Chat,
        ),
        ("it", "Ti ricordi cosa ho detto ieri?", false, Origin::Chat),
        (
            "it",
            "Io ricordo che la riunione era di lunedì.",
            false,
            Origin::Chat,
        ),
        ("it", "Ricordati di comprare il latte.", false, Origin::Chat),
        (
            "it",
            "Salva questo file ed esegui i test.",
            false,
            Origin::Code,
        ),
        (
            "it",
            "Non dimenticare di far girare clippy.",
            false,
            Origin::Code,
        ),
        ("it", "Nota che su Linux fallisce.", false, Origin::Code),
        (
            "it",
            "Tieni presente il limite dell'API se lo tieni.",
            false,
            Origin::Code,
        ),
        ("it", "Ricordami cosa abbiamo deciso.", false, Origin::Chat),
        (
            "it",
            "Quanto costa ricordare un fatto?",
            false,
            Origin::Chat,
        ),
        // English
        (
            "en",
            "Remember that Marta moved the Kite launch to 3 February 2027.",
            true,
            Origin::Chat,
        ),
        (
            "en",
            "Remember this: the harbor office closes at 4 on Fridays.",
            true,
            Origin::Chat,
        ),
        (
            "en",
            "Remember this: https://example.test/a?b=1",
            true,
            Origin::Chat,
        ),
        (
            "en",
            "Keep in mind that the reviewer rejects inferred facts.",
            true,
            Origin::Chat,
        ),
        (
            "en",
            "Please remember the standup moved to 9:30.",
            true,
            Origin::Chat,
        ),
        (
            "en",
            "REMEMBER THAT the demo is on Tuesday.",
            true,
            Origin::Chat,
        ),
        (
            "en",
            "I know, just remember that the standup moved.",
            true,
            Origin::Chat,
        ),
        (
            "en",
            "Remember this one thing: the demo is on Tuesday.",
            true,
            Origin::Chat,
        ),
        (
            "en",
            "It's settled: keep in mind the demo is on Tuesday.",
            true,
            Origin::Chat,
        ),
        ("en", "do you remember the meeting?", false, Origin::Chat),
        ("en", "I remember when we…", false, Origin::Chat),
        (
            "en",
            "I remember that the demo was on Tuesday.",
            false,
            Origin::Chat,
        ),
        (
            "en",
            "Save this file and run the tests.",
            false,
            Origin::Code,
        ),
        ("en", "Don't forget to run clippy.", false, Origin::Code),
        ("en", "Note that this fails on Linux.", false, Origin::Code),
        (
            "en",
            "Remind me to call Marta tomorrow.",
            false,
            Origin::Chat,
        ),
        ("en", "Remember that we met in Rome?", false, Origin::Chat),
        (
            "en",
            "The function remembers that value between calls.",
            false,
            Origin::Code,
        ),
        // French
        (
            "fr",
            "Souviens-toi que Marta a déménagé à Lyon.",
            true,
            Origin::Chat,
        ),
        (
            "fr",
            "Rappelle-toi que la réunion du lundi est annulée.",
            true,
            Origin::Chat,
        ),
        (
            "fr",
            "Retiens que le serveur redémarre à midi.",
            true,
            Origin::Chat,
        ),
        (
            "fr",
            "Garde en mémoire que le client préfère les rapports courts.",
            true,
            Origin::Chat,
        ),
        (
            "fr",
            "Retiens bien : la bibliothèque ferme à 18 h.",
            true,
            Origin::Chat,
        ),
        (
            "fr",
            "Mémorise que le bureau de Lyon ferme en août.",
            true,
            Origin::Chat,
        ),
        (
            "fr",
            "Enregistre que la bibliothèque ferme en août.",
            true,
            Origin::Chat,
        ),
        (
            "fr",
            "SOUVIENS-TOI QUE la démo est le 20 janvier.",
            true,
            Origin::Chat,
        ),
        (
            "fr",
            "Rappelle toi que la réunion est annulée.",
            true,
            Origin::Chat,
        ),
        ("fr", "te souviens-tu de…?", false, Origin::Chat),
        (
            "fr",
            "Je me souviens que la réunion était lundi.",
            false,
            Origin::Chat,
        ),
        (
            "fr",
            "Je retiens que le serveur redémarre à midi.",
            false,
            Origin::Chat,
        ),
        (
            "fr",
            "Enregistre ce fichier et lance les tests.",
            false,
            Origin::Code,
        ),
        ("fr", "N'oublie pas de lancer clippy.", false, Origin::Code),
        ("fr", "Note que ça échoue sous Linux.", false, Origin::Code),
        (
            "fr",
            "Garde à l'esprit la limite de l'API si tu la gardes.",
            false,
            Origin::Code,
        ),
        (
            "fr",
            "Tu te rappelles de notre voyage ?",
            false,
            Origin::Chat,
        ),
        (
            "fr",
            "Peux-tu me rappeler ce qu'on a décidé ?",
            false,
            Origin::Chat,
        ),
        // German
        (
            "de",
            "Merk dir, dass Marta den Launch auf Februar verschoben hat.",
            true,
            Origin::Chat,
        ),
        (
            "de",
            "Merke dir, dass die Demo am 20. Januar ist.",
            true,
            Origin::Chat,
        ),
        (
            "de",
            "Denk daran, dass der Server nach dem Update neu startet.",
            true,
            Origin::Chat,
        ),
        (
            "de",
            "Merk dir, ich trink keinen Kaffee.",
            true,
            Origin::Chat,
        ),
        (
            "de",
            "Denk daran, das Team zu informieren.",
            true,
            Origin::Chat,
        ),
        (
            "de",
            "MERKE DIR: die Demo ist am 20. Januar.",
            true,
            Origin::Chat,
        ),
        (
            "de",
            "Merk dir das für später: der Server startet um 8 neu.",
            true,
            Origin::Chat,
        ),
        (
            "de",
            "Merke dir gut, die Demo ist am Dienstag.",
            true,
            Origin::Chat,
        ),
        (
            "de",
            "Denk daran, den Reviewer zu fragen.",
            true,
            Origin::Chat,
        ),
        ("de", "erinnerst du dich…?", false, Origin::Chat),
        (
            "de",
            "Ich erinnere mich, dass die Demo am Dienstag war.",
            false,
            Origin::Chat,
        ),
        ("de", "Speichere die Datei.", false, Origin::Code),
        (
            "de",
            "Vergiss nicht, clippy auszuführen.",
            false,
            Origin::Code,
        ),
        (
            "de",
            "Beachte, dass es unter Linux fehlschlägt.",
            false,
            Origin::Code,
        ),
        (
            "de",
            "Behalte das API-Limit im Kopf, wenn du es behältst.",
            false,
            Origin::Code,
        ),
        ("de", "Der Speicher ist voll.", false, Origin::Code),
        (
            "de",
            "Ich merke mir, dass du lieber Kaffee trinkst.",
            false,
            Origin::Chat,
        ),
        ("de", "Kannst du dich daran erinnern?", false, Origin::Chat),
        // Spanish
        (
            "es",
            "Recuerda que Marta cambió el lanzamiento al 3 de febrero de 2027.",
            true,
            Origin::Chat,
        ),
        (
            "es",
            "Acuérdate de que la reunión del lunes se cancela.",
            true,
            Origin::Chat,
        ),
        (
            "es",
            "Ten en cuenta que el revisor rechaza los hechos inferidos.",
            true,
            Origin::Chat,
        ),
        (
            "es",
            "Guarda en memoria que el cliente prefiere informes breves.",
            true,
            Origin::Chat,
        ),
        (
            "es",
            "Memoriza esto: la oficina cierra a las 18.",
            true,
            Origin::Chat,
        ),
        (
            "es",
            "Recuerda esto: la demo es el 20 de enero.",
            true,
            Origin::Chat,
        ),
        (
            "es",
            "acuérdate de que la demo es el 20 de enero",
            true,
            Origin::Chat,
        ),
        (
            "es",
            "RECUERDA QUE la demo es el 20 de enero.",
            true,
            Origin::Chat,
        ),
        (
            "es",
            "Memoriza: la oficina cierra a las 18.",
            true,
            Origin::Chat,
        ),
        ("es", "¿recuerdas…?", false, Origin::Chat),
        (
            "es",
            "Yo recuerdo que la reunión era el lunes.",
            false,
            Origin::Chat,
        ),
        ("es", "Me acuerdo de ese restaurante.", false, Origin::Chat),
        (
            "es",
            "Guarda este archivo y ejecuta las pruebas.",
            false,
            Origin::Code,
        ),
        ("es", "No olvides ejecutar clippy.", false, Origin::Code),
        ("es", "Observa que falla en Linux.", false, Origin::Code),
        (
            "es",
            "Ten presente el límite de la API si lo mantienes.",
            false,
            Origin::Code,
        ),
        ("es", "¿Te acuerdas de la reunión?", false, Origin::Chat),
        (
            "es",
            "¿Puedes recordarme lo que decidimos?",
            false,
            Origin::Chat,
        ),
        // Portuguese
        (
            "pt",
            "Lembra que a Marta mudou o lançamento para 3 de fevereiro de 2027.",
            true,
            Origin::Chat,
        ),
        (
            "pt",
            "Lembre-se que a reunião de segunda é cancelada.",
            true,
            Origin::Chat,
        ),
        (
            "pt",
            "Memoriza isto: o escritório fecha às 18.",
            true,
            Origin::Chat,
        ),
        (
            "pt",
            "Guarda na memória que o cliente prefere relatórios curtos.",
            true,
            Origin::Chat,
        ),
        (
            "pt",
            "Lembra-te que o servidor reinicia ao meio-dia.",
            true,
            Origin::Chat,
        ),
        (
            "pt",
            "Lembra isso: a demo é dia 20 de janeiro.",
            true,
            Origin::Chat,
        ),
        (
            "pt",
            "LEMBRA QUE a demo é dia 20 de janeiro.",
            true,
            Origin::Chat,
        ),
        (
            "pt",
            "Memoriza: o escritório fecha às 18.",
            true,
            Origin::Chat,
        ),
        (
            "pt",
            "Lembra isso para a próxima: a demo é dia 20 de janeiro.",
            true,
            Origin::Chat,
        ),
        ("pt", "você lembra…?", false, Origin::Chat),
        (
            "pt",
            "Você lembra que a reunião era segunda?",
            false,
            Origin::Chat,
        ),
        (
            "pt",
            "Eu lembro que a reunião era segunda.",
            false,
            Origin::Chat,
        ),
        (
            "pt",
            "Salva este ficheiro e executa os testes.",
            false,
            Origin::Code,
        ),
        (
            "pt",
            "Não esqueças de correr o clippy.",
            false,
            Origin::Code,
        ),
        ("pt", "Repara que falha no Linux.", false, Origin::Code),
        (
            "pt",
            "Tem em mente o limite da API se o mantiveres.",
            false,
            Origin::Code,
        ),
        (
            "pt",
            "Eu me lembro muito bem desse restaurante.",
            false,
            Origin::Chat,
        ),
        ("pt", "Lembra-te de comprar leite.", false, Origin::Chat),
    ];

    #[test]
    fn the_table_says_what_asks_to_remember_and_what_does_not() {
        for (lang, text, asks, _) in CASES {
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
                .filter(|(l, _, a, _)| *l == lang && *a == asks)
                .count()
        };
        let first = (count(languages[0], true), count(languages[0], false));
        assert!(first.0 >= 4 && first.1 >= 2, "{}: {first:?}", languages[0]);
        for lang in languages {
            assert_eq!((count(lang, true), count(lang, false)), first, "{lang}");
        }
    }

    /// A session of code is where the words of the phrases are mostly
    /// instructions about the work: every language has its negatives there.
    #[test]
    fn every_language_hears_a_session_of_code() {
        for (lang, _) in PHRASES {
            let from_code = CASES
                .iter()
                .filter(|(l, _, asks, from)| *l == lang && !*asks && *from == Origin::Code)
                .count();
            assert!(
                from_code >= 3,
                "{lang}: {from_code} negatives from a session of code"
            );
        }
    }

    #[test]
    fn every_phrase_has_a_message_of_its_own() {
        for (lang, phrases) in PHRASES {
            for phrase in phrases {
                let said = CASES.iter().any(|(l, text, asks, _)| {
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

    /// An instruction about the work is not a fact to remember, whatever
    /// its words: these were phrases once, and gave the reminder on
    /// «save this file», «don't forget the tests», «note that it fails».
    #[test]
    fn an_instruction_about_the_work_is_no_phrase() {
        for gone in [
            "save this",
            "note that",
            "make a note",
            "don't forget",
            "dont forget",
            "non dimenticare",
            "n'oublie pas",
            "speichere",
            "vergiss nicht",
            "no olvides",
            "nao esquecas",
            "nao esqueca",
            // «bear in mind» of no spec: the same words about the work
            "tieni presente",
            "ten presente",
            "behalte im kopf",
            "tem em mente",
            "note bien que",
        ] {
            assert!(
                PHRASES.iter().all(|(_, phrases)| !phrases.contains(&gone)),
                "`{gone}` speaks of the work, not of the memory"
            );
        }
    }

    #[test]
    fn the_four_that_asked_for_a_reminder_on_the_binary_ask_no_longer() {
        for text in [
            "Save this file and run the tests",
            "Speichere die Datei",
            "Don't forget to run clippy",
            "Note that this fails on Linux",
        ] {
            assert!(!asks_to_remember(text), "{text:?}");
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
        // «ricordati che» is a phrase; «ricordati di» is an errand
        assert!(!asks_to_remember("Ricordati di comprare il latte."));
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
