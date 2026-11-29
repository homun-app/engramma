// SPDX-License-Identifier: Apache-2.0

//! v0.6.23: THE STRONGEST LINE WINS — the order the rule of the winner
//! makes among the heads of a note, held where it can be seen whole: on
//! bare forests of writes, with no cell and no log.
//!
//! The rule (`cell/conflicts.rs`): two heads are compared at their fork —
//! the nearest common ancestor of their `base` chains, or nothing when
//! they share no past — and the head whose line, strictly below the fork,
//! carries the greatest key `(class of the author, hlc, op_id)` among the
//! note's words beats the other. A head that leans on the human's word
//! carries it: it does not lose to a hand that word had already beaten.
//!
//! The order has to be TOTAL for the winner to be one head: a relation
//! that turns in a circle (three heads, each beating the next) has no
//! maximum, and whoever computes it one pair at a time would answer a
//! different head for every order of comparison. In a forest of bases
//! every three heads are in order (the proof is in the module's comment:
//! two of their three forks coincide and the third lies below, or one head
//! shares no past with the others) — and a tournament where every three
//! players are in order is an order.
//!
//! So this file holds three demands on generated forests, against a
//! REFERENCE of the rule written from scratch here (naive, quadratic: one
//! head against every other, as `common`'s reference witness does for the
//! copies):
//!
//! 1. the engine's winner is the one head that beats every other head —
//!    that head exists, and there is one;
//! 2. it does not depend on the order the heads are compared in (the
//!    reference folds the relation in three orders);
//! 3. it does not depend on the order the rows arrive in (the forest is
//!    dealt into another order, parents and all, and asked again).
//!
//! Then the shapes that break the tree, as fixed cases, each with what
//! the rule does there: a base that is nowhere in the set, a double root
//! (the same note imported twice), three heads where an inherited CLASS
//! would turn in a circle.

use engramma_core::cell::conflicts::{ForestWord, winner_of_the_forest_for_test};
use proptest::prelude::*;

// ---------------------------------------------------------------------------
// the reference
// ---------------------------------------------------------------------------

/// The op id the engine reads for a word: a ULID of its id.
fn ulid_of(id: usize) -> ulid::Ulid {
    ulid::Ulid::from_parts(0, id as u128)
}

/// One word as the reference reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Word {
    /// `None`, or an index the forest does not hold: a root.
    parent: Option<usize>,
    /// Its identity — the op id, the last tie of a key: it travels with
    /// the word when the rows are dealt into another order.
    id: usize,
    human: bool,
    hlc: u64,
    /// An applied body write: a head when no body write descends from it.
    body: bool,
}

/// The key of a row: the class, the clock, the op id (a ULID of the word's
/// id — the same order as the number).
type Key = (u8, u64, usize);

fn key(words: &[Word], i: usize) -> Key {
    let w = &words[i];
    (u8::from(w.human), w.hlc, w.id)
}

/// The line of a word: itself, then its ancestors while the set holds
/// them. A parent out of range is a base that is nowhere: the line stops
/// one step below it, the missing word is nobody's.
fn line(words: &[Word], from: usize) -> Vec<usize> {
    let mut out = vec![from];
    let mut seen = vec![false; words.len()];
    seen[from] = true;
    let mut cur = words[from].parent;
    while let Some(i) = cur {
        if i >= words.len() || seen[i] {
            break;
        }
        seen[i] = true;
        out.push(i);
        cur = words[i].parent;
    }
    out
}

/// The fork of two words: the first of `a`'s STRICT chain that `b`'s line
/// holds, or `None` when they share no past.
fn fork(words: &[Word], a: usize, b: usize) -> Option<usize> {
    let b_line = line(words, b);
    line(words, a)
        .into_iter()
        .skip(1)
        .find(|h| b_line.contains(h))
}

/// The greatest key of `x`'s line strictly below the fork — of its whole
/// line when there is none.
fn side(words: &[Word], x: usize, fork: Option<usize>) -> Key {
    let mut best: Option<Key> = None;
    for i in line(words, x) {
        if Some(i) == fork {
            break;
        }
        let k = key(words, i);
        if best.is_none_or(|b| b < k) {
            best = Some(k);
        }
    }
    best.expect(/* reference */ "a head is a word: its side has one")
}

/// Does `x` beat `y`?
fn beats(words: &[Word], x: usize, y: usize) -> bool {
    let f = fork(words, x, y);
    side(words, x, f) > side(words, y, f)
}

/// The heads: applied body writes no body write descends from.
fn heads(words: &[Word]) -> Vec<usize> {
    let mut head = vec![true; words.len()];
    for (i, w) in words.iter().enumerate() {
        if !w.body {
            head[i] = false;
            continue;
        }
        for a in line(words, i).into_iter().skip(1) {
            head[a] = false;
        }
    }
    (0..words.len())
        .filter(|&i| words[i].body && head[i])
        .collect()
}

/// The reference's winner: the one head that beats every other head.
fn the_head_that_beats_all(words: &[Word]) -> Option<usize> {
    let hs = heads(words);
    hs.iter()
        .copied()
        .find(|&x| hs.iter().all(|&y| y == x || beats(words, x, y)))
}

/// The winner computed one pair at a time, in the order `deal` gives the
/// heads: with a relation that turns in a circle this answer follows the
/// order — the demand is that it never does.
fn folded(words: &[Word], deal: impl FnOnce(&[usize]) -> Vec<usize>) -> Option<usize> {
    deal(&heads(words))
        .into_iter()
        .reduce(|acc, t| if beats(words, t, acc) { t } else { acc })
}

/// The forest as the engine's function reads it.
fn to_engine(words: &[Word]) -> Vec<ForestWord> {
    words
        .iter()
        .map(|w| ForestWord {
            parent: w.parent,
            op_id: ulid_of(w.id),
            actor: if w.human {
                "user".into()
            } else {
                "device-7".into()
            },
            hlc: format!("{:012x}", w.hlc),
            body: w.body,
        })
        .collect()
}

// ---------------------------------------------------------------------------
// the generator
// ---------------------------------------------------------------------------

/// A small deterministic generator, keyed on the property's seed: every
/// input of a case derives from it, so a failing seed replays in one case.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
}

/// A forest of 1 to 14 words. One in five is a root; one in ten leans on
/// a base the forest does not hold (a write that waits: a word, never an
/// applied one); the rest lean on an earlier row, so no line turns back on
/// itself. Half the hands are human; the clock is drawn from a small
/// range, so ties are broken by the op id; one word in ten is no body
/// write (a header-only patch: a word without being a head).
fn forest_of(seed: u64) -> Vec<Word> {
    let mut rng = Rng(seed | 1);
    let n = 1 + rng.below(14) as usize;
    (0..n)
        .map(|i| {
            let r = rng.below(10);
            let missing = r == 2;
            let parent = match r {
                0 | 1 => None,
                2 => Some(1000 + i),
                _ if i == 0 => None,
                _ => Some(rng.below(i as u64) as usize),
            };
            let human = rng.below(2) == 0;
            let hlc = rng.below(3000);
            let body = !missing && rng.below(10) != 0;
            Word {
                parent,
                id: i,
                human,
                hlc,
                body,
            }
        })
        .collect()
}

/// Another order for the rows of a forest. Back come the dealt forest and
/// `was`: `was[position]` is the index the row there had.
fn deal_again(words: &[Word], rng: &mut Rng) -> (Vec<Word>, Vec<usize>) {
    let mut at: Vec<usize> = (0..words.len()).collect();
    for i in (1..at.len()).rev() {
        let j = rng.below((i + 1) as u64) as usize;
        at.swap(i, j);
    }
    let mut was = vec![0_usize; words.len()];
    let mut moved = vec![
        Word {
            parent: None,
            id: 0,
            human: false,
            hlc: 0,
            body: false,
        };
        words.len()
    ];
    for (i, w) in words.iter().enumerate() {
        let mut w = *w;
        w.parent = w.parent.map(|p| at.get(p).copied().unwrap_or(1000 + p));
        was[at[i]] = i;
        moved[at[i]] = w;
    }
    (moved, was)
}

// ---------------------------------------------------------------------------
// the property
// ---------------------------------------------------------------------------

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]
    #[test]
    fn the_strongest_line_wins_whatever_the_order(seed in any::<u64>()) {
        the_strongest_line_wins_whatever_the_order_body(seed)?;
    }
}

/// v0.6.23 (N3): the body of `the_strongest_line_wins_whatever_the_order`
/// in ONE case — the seed derives the forest, the orders and the deal.
fn the_strongest_line_wins_whatever_the_order_body(
    seed: u64,
) -> Result<(), proptest::test_runner::TestCaseError> {
    let words = forest_of(seed);
    let shown = format!("{words:?}");
    let engine = winner_of_the_forest_for_test(&to_engine(&words));
    // 1. the head that beats every other exists, and it is the engine's
    prop_assert_eq!(
        engine,
        the_head_that_beats_all(&words),
        "the engine's winner is not the one head that beats all: {shown}",
        shown = shown
    );
    // 2. whichever order the heads are compared in
    for (what, won) in [
        ("as they come", folded(&words, |h| h.to_vec())),
        (
            "reversed",
            folded(&words, |h| h.iter().rev().copied().collect()),
        ),
        (
            "shuffled",
            folded(&words, |h| {
                let mut h = h.to_vec();
                let mut rng = Rng(seed ^ 0x5eed);
                for i in (1..h.len()).rev() {
                    let j = rng.below((i + 1) as u64) as usize;
                    h.swap(i, j);
                }
                h
            }),
        ),
    ] {
        prop_assert_eq!(
            engine,
            won,
            "the winner depends on the order of comparison ({what}): {shown}",
            what = what,
            shown = shown
        );
    }
    // 3. whichever order the rows arrive in
    let mut rng = Rng(seed ^ 0xd_ea1);
    let (moved, was) = deal_again(&words, &mut rng);
    prop_assert_eq!(
        winner_of_the_forest_for_test(&to_engine(&moved)).map(|w| was[w]),
        engine,
        "the winner depends on the order of the rows: {shown}",
        shown = shown
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// the fixed cases
// ---------------------------------------------------------------------------

/// A forest written as a list of words: the id is the position, and every
/// word is an applied body write unless said otherwise.
fn forest<const N: usize>(words: [(Option<usize>, bool, u64); N]) -> Vec<Word> {
    words
        .into_iter()
        .enumerate()
        .map(|(i, (parent, human, hlc))| Word {
            parent,
            id: i,
            human,
            hlc,
            body: true,
        })
        .collect()
}

fn agent(parent: Option<usize>, hlc: u64) -> (Option<usize>, bool, u64) {
    (parent, false, hlc)
}

fn human(parent: Option<usize>, hlc: u64) -> (Option<usize>, bool, u64) {
    (parent, true, hlc)
}

/// The declared defect of the v0.6.22 (`13103449842763331214`): the note is
/// born from an agent's proposal; two HUMAN hands write on it, the later
/// wins; an agent rewrites the body over the later one. The rewrite beats
/// the hand its base had beaten. On the engine of the v0.6.22 the key read
/// the head's author alone, and the older human hand won.
#[test]
fn a_follow_up_carries_the_word_it_leans_on() {
    let words = forest([
        agent(None, 1),    // the birth
        human(Some(0), 2), // R: the older human hand
        human(Some(0), 3), // H: the later human hand — the winner
        agent(Some(2), 4), // N: the agent, over H
    ]);
    assert_eq!(
        winner_of_the_forest_for_test(&to_engine(&words)),
        Some(3),
        "N beats R because H beats R"
    );
    assert_eq!(the_head_that_beats_all(&words), Some(3));
}

/// The case that rules out a class inherited up to the fork (rule (A) of
/// the tappa 1): an agent leans on an OLDER human word while a newer human
/// word is concurrent. D2 stands — the human hand wins, even when the
/// agent's write is later by the clock: a head is as strong as the
/// STRONGEST word of its line, never stronger than the one it leans on.
#[test]
fn a_newer_human_word_still_wins() {
    let words = forest([
        human(None, 1),    // H2
        human(Some(0), 2), // H: the human, again
        human(Some(0), 4), // Y: another human hand, newer than H, blind to it
        agent(Some(1), 5), // X: the agent, over H
    ]);
    assert_eq!(
        winner_of_the_forest_for_test(&to_engine(&words)),
        Some(2),
        "Y beats X: H does not beat Y"
    );
}

/// Three heads where an inherited CLASS turns in a circle: X beats Y (both
/// human by inheritance, X later), Y beats Z (later), Z beats X (Z
/// inherits human below the fork with X, X is an agent there). The
/// strongest-word rule gives one winner: Z — its line carries h′, the
/// newest human word of the three lines. On the engine of the v0.6.22 the
/// newest agent won (X).
#[test]
fn three_heads_are_always_in_order() {
    let words = forest([
        agent(None, 5),     // r: the root
        human(Some(0), 10), // b
        human(Some(0), 11), // a
        agent(Some(1), 25), // Y, over b
        agent(Some(2), 30), // X, over a
        human(Some(2), 20), // h′, over a
        agent(Some(5), 21), // Z, over h′
    ]);
    assert_eq!(
        winner_of_the_forest_for_test(&to_engine(&words)),
        Some(6),
        "Z: its side of the fork with X is h′"
    );
    assert_eq!(the_head_that_beats_all(&words), Some(6));
    // and in every order of comparison, the same head
    for won in [
        folded(&words, |h| h.to_vec()),
        folded(&words, |h| h.iter().rev().copied().collect()),
        folded(&words, |h| vec![h[2], h[0], h[1]]),
    ] {
        assert_eq!(won, Some(6));
    }
}

/// A base that is nowhere in the set: the operation that leans on it waits
/// (it is not applied, so it is never a head), but it is a WORD — and the
/// line of whatever leans on IT starts there: the word counts, what it
/// leaned on does not, because it is not here. When its base arrives the
/// line grows upwards, and the set is another.
#[test]
fn a_base_that_is_nowhere_starts_the_line_there() {
    // the waiting word is newer than Y: X, over it, wins
    let mut words = forest([
        human(Some(1000), 50), // waits: nobody's head
        agent(Some(0), 55),    // X, over the waiting word
        human(None, 45),       // Y: a human hand, concurrent
    ]);
    words[0].body = false;
    assert_eq!(heads(&words), vec![1, 2], "the waiting word is no head");
    assert_eq!(
        winner_of_the_forest_for_test(&to_engine(&words)),
        Some(1),
        "X beats Y: the waiting word (50) beats Y (45)"
    );
    // with the waiting word older than Y, Y wins
    let mut words = forest([human(Some(1000), 40), agent(Some(0), 55), human(None, 45)]);
    words[0].body = false;
    assert_eq!(
        winner_of_the_forest_for_test(&to_engine(&words)),
        Some(2),
        "Y beats X: the waiting word (40) does not beat Y (45)"
    );
}

/// A double root — the same note imported twice, by two hands: the lines
/// share no past, so each is compared whole, its root included. The newer
/// human word of the two lines decides.
#[test]
fn a_double_import_compares_whole_lines() {
    // the imports are older than the edits: the human's edit wins
    let words = forest([
        human(None, 10),    // the user's import
        agent(None, 11),    // the bot's import of the same note
        agent(Some(0), 20), // X: the agent edits the user's line
        human(Some(1), 15), // Y: the user edits the bot's line
    ]);
    assert_eq!(
        winner_of_the_forest_for_test(&to_engine(&words)),
        Some(3),
        "Y (human, 15) beats the user's import (human, 10)"
    );
    // the declared boundary: the import is NEWER than the other edit —
    // the agent's edit on it wins, root included in its line
    let words = forest([
        human(None, 30),
        agent(None, 11),
        agent(Some(0), 35),
        human(Some(1), 15),
    ]);
    assert_eq!(
        winner_of_the_forest_for_test(&to_engine(&words)),
        Some(2),
        "the user's import (human, 30) beats Y (human, 15)"
    );
}

/// A header-only patch is a word without being a head — under the cut a
/// patch does not say whether it carried a body, and the state must not
/// depend on the cut: every patch is a word. With no head there is no
/// winner.
#[test]
fn a_word_that_is_no_head_counts_and_never_wins() {
    let mut words = forest([
        human(None, 10),    // a header-only patch: a word
        agent(Some(0), 12), // X, under it
        human(None, 7),     // Y: a human hand on another root, older than the title
    ]);
    words[0].body = false;
    assert_eq!(heads(&words), vec![1, 2], "the title is no head");
    assert_eq!(
        winner_of_the_forest_for_test(&to_engine(&words)),
        Some(1),
        "X beats Y: the title over it (human, 10) beats Y (7)"
    );
    assert_eq!(
        winner_of_the_forest_for_test(&to_engine(&words[..1])),
        None,
        "no applied body write, no head"
    );
}

/// The seed that bites under the dente `riga` — the key of today (the
/// head's own) back in `winner_and_candidates`: the first forest, with
/// the CI generator's seed, where the strongest line and the greatest
/// head part ways (the minimum of that run, read from the dente's
/// output). A fixed case, as the fleet's.
#[test]
fn the_seed_of_the_dente_riga_stays_green() {
    the_strongest_line_wins_whatever_the_order_body(2_015_967_044_096_290_590)
        .expect(/* t */ "the dente «riga» bites on this seed");
}
