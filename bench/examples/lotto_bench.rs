// SPDX-License-Identifier: Apache-2.0

//! v0.6.21 (F3): the LOT against the single `put` — `Cell::put_notes` on
//! the notes `put_bench` writes, so the two measures compare note for
//! note. It exists only where `put_notes` does (from this phase): it is
//! not one of the scenarios that run on every tag.
//!
//! Three cells, as in `put_bench`:
//!
//! - `nuove`: N fresh notes through `put_notes`, in lots;
//! - `riindice`: N fresh notes, then the same notes again (same id, same
//!   body, the edit time moved) — the re-index of a history;
//! - `riscritture`: N fresh notes, then the same ids with another body.
//!
//! The corpus is `put_bench`'s, copied: the two examples cannot share a
//! module without `put_bench` losing what makes it run alone on every tag
//! since `fase-v0.4.3` (it is copied into a worktree as one file).
//!
//! ```text
//! cargo run --release --locked -p engramma-bench --example lotto_bench -- 10000
//! ```
//!
//! Options: the number of notes (default 10 000), `--lotto M` (how many
//! notes per lot; default: all of them), `--solo nuove|riindice|riscritture`,
//! `--dir PATH` (where the cells live; default: the temp folder).
//! One JSON object per line on stdout, the same numbers on stderr.

use std::time::Instant;

use engramma_core::format::yaml::YamlValue;
use engramma_core::format::{At, Note, NoteType};
use engramma_core::{Cell, Confidence, PutReport, Status};
use time::OffsetDateTime;
use ulid::Ulid;

/// The bench's fixed seed (`bench/src/main.rs`).
const SEED: u64 = 0x2026_1105;

/// The vocabulary of Homun's own measurement
/// (`scripts/misura-memoria-engramma.ts`).
const WORDS: [&str; 39] = [
    "progetto",
    "cliente",
    "riunione",
    "report",
    "fattura",
    "viaggio",
    "treno",
    "Milano",
    "Roma",
    "budget",
    "lunedì",
    "martedì",
    "preferenza",
    "caffè",
    "tè",
    "vegetariano",
    "palestra",
    "libro",
    "film",
    "musica",
    "scadenza",
    "contratto",
    "avvocato",
    "medico",
    "dentista",
    "banca",
    "mutuo",
    "assicurazione",
    "auto",
    "bici",
    "gatto",
    "cane",
    "figlio",
    "scuola",
    "compleanno",
    "regalo",
    "ristorante",
    "pizza",
    "sushi",
];

/// The actor of the story writes (`history-store.ts`).
const ACTOR: &str = "homun:story";

/// One agent's story: the longest path a user with 10 000 messages sees.
const AGENT: &str = "01HOMUNAGENT000000000000A";

/// The entries start here (ms): November 2023, like Homun's script.
const FIRST_AT_MS: i64 = 1_700_000_000_000;

struct Rng(u64);

impl Rng {
    /// The bench's generator (xorshift64).
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

/// The id of an entry: its creation time and 80 random bits.
fn entry_id(i: usize, rng: &mut Rng) -> Ulid {
    let random = u128::from(rng.next()) | (u128::from(rng.next() & 0xffff) << 64);
    Ulid::from_parts((FIRST_AT_MS + i as i64 * 60_000) as u64, random)
}

/// The note of entry `i`: `version` 0 as first written, 2 as rewritten
/// (same id, same header, another body).
fn note(i: usize, version: u8, id: Ulid, rng: &mut Rng) -> Note {
    let words = if i.is_multiple_of(2) { 18 } else { 22 };
    let mut body = String::new();
    for _ in 0..words {
        body.push_str(WORDS[rng.next() as usize % WORDS.len()]);
        body.push(' ');
    }
    body.push_str(&format!("numero {}", i + 1));
    let created_ms = FIRST_AT_MS + i as i64 * 60_000;
    let at = |ms: i64| {
        At(
            OffsetDateTime::from_unix_timestamp_nanos(ms as i128 * 1_000_000)
                .expect(/* bench */ "a valid instant"),
        )
    };
    Note {
        id,
        note_type: NoteType::Event,
        title: None,
        body,
        tags: vec![format!("entry/{}", i + 1)],
        scope: None,
        lang: None,
        source: format!("homun:chat/{AGENT}/{}", i + 1),
        confidence: if i.is_multiple_of(2) {
            Confidence::Stated
        } else {
            Confidence::Inferred
        },
        status: Status::Active,
        valid_from: None,
        valid_to: None,
        supersedes: vec![],
        created_at: at(created_ms),
        updated_at: at(created_ms + i64::from(version) * 3_600_000),
        extensions: vec![(
            "x-homun".to_string(),
            YamlValue::Map(vec![
                ("entryId".to_string(), YamlValue::Int(i as i64 + 1)),
                (
                    "kind".to_string(),
                    YamlValue::Str(
                        if i.is_multiple_of(2) {
                            "user"
                        } else {
                            "assistant"
                        }
                        .to_string(),
                    ),
                ),
            ]),
        )],
    }
}

/// The same note at its re-index: the edit time moved, everything else as
/// it was.
fn moved(note: &Note) -> Note {
    let mut again = note.clone();
    again.updated_at = At(note.updated_at.0 + time::Duration::hours(1));
    again
}

struct Args {
    n: usize,
    lotto: Option<usize>,
    solo: Option<&'static str>,
    dir: Option<std::path::PathBuf>,
}

fn parse_args() -> Args {
    let mut args = Args {
        n: 10_000,
        lotto: None,
        solo: None,
        dir: None,
    };
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--lotto" => {
                args.lotto = Some(
                    it.next()
                        .expect(/* bench */ "--lotto M")
                        .parse()
                        .expect(/* bench */ "a number of notes"),
                )
            }
            "--dir" => {
                args.dir = Some(
                    it.next()
                        .expect(/* bench */ "--dir PATH")
                        .parse()
                        .expect(/* bench */ "a folder"),
                )
            }
            "--solo" => {
                args.solo = Some(match it.next().expect(/* bench */ "--solo NOME").as_str() {
                    "nuove" => "nuove",
                    "riindice" => "riindice",
                    "riscritture" => "riscritture",
                    other => panic!("--solo: «{other}» is not a scenario"),
                });
            }
            other => args.n = other.parse().expect(/* bench */ "a number of notes"),
        }
    }
    args
}

/// Nearest-rank percentile of sorted durations.
fn pct(sorted: &[u128], p: f64) -> u128 {
    let rank = ((p / 100.0) * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

/// The figures of one pass made of lots: note/s over the whole pass, the
/// single LOT at p50 and p95 (its duration: `put`'s own time is the
/// pass's), and what the lots reported put together.
fn figures(scenario: &str, lot_nanos: &[u128], report: PutReport) -> serde_json::Value {
    let total: u128 = lot_nanos.iter().sum();
    let mut sorted = lot_nanos.to_vec();
    sorted.sort_unstable();
    serde_json::json!({
        "scenario": scenario,
        "lots": lot_nanos.len(),
        "notes": report.notes,
        "created": report.created,
        "rewritten": report.rewritten,
        "secs": total as f64 / 1e9,
        "note_s": report.notes as f64 / (total as f64 / 1e9),
        "lot_p50_ms": pct(&sorted, 50.0) as f64 / 1e6,
        "lot_p95_ms": pct(&sorted, 95.0) as f64 / 1e6,
    })
}

/// The cell's files at the end: the main file, the WAL, and the total.
fn files(cell: &str, db: &std::path::Path, schema: &str) -> serde_json::Value {
    let len = |suffix: &str| {
        std::fs::metadata(format!("{}{suffix}", db.display()))
            .map(|m| m.len())
            .unwrap_or(0)
    };
    serde_json::json!({
        "cell": cell,
        "file_bytes": len(""),
        "wal_bytes": len("-wal"),
        "total_bytes": len("") + len("-wal") + len("-shm"),
        "schema": schema,
    })
}

fn eprintln_pass(line: &serde_json::Value) {
    eprintln!(
        "{}: {} note in {} lot, {:.2} s → {:.0} note/s (lotto: p50 {:.1} ms, p95 {:.1} ms); create {}, riscritte {}",
        line["scenario"].as_str().unwrap_or("?"),
        line["notes"],
        line["lots"],
        line["secs"].as_f64().unwrap_or(0.0),
        line["note_s"].as_f64().unwrap_or(0.0),
        line["lot_p50_ms"].as_f64().unwrap_or(0.0),
        line["lot_p95_ms"].as_f64().unwrap_or(0.0),
        line["created"],
        line["rewritten"],
    );
}

fn main() {
    let args = parse_args();
    let n = args.n;
    let lot = args.lotto.unwrap_or(n).max(1);
    let base = args.dir.clone().unwrap_or_else(std::env::temp_dir);
    let work = base.join(format!("lotto-bench-{}", std::process::id()));
    std::fs::create_dir_all(&work).expect(/* bench */ "the work folder");

    // the corpus, before any clock runs (the stream of `put_bench`: the
    // ids, the first index, then the rewrites — the same bytes)
    let mut rng = Rng(SEED);
    let ids: Vec<Ulid> = (0..n).map(|i| entry_id(i, &mut rng)).collect();
    let first: Vec<Note> = (0..n).map(|i| note(i, 0, ids[i], &mut rng)).collect();
    let again: Vec<Note> = first.iter().map(moved).collect();
    let other: Vec<Note> = (0..n).map(|i| note(i, 2, ids[i], &mut rng)).collect();

    // the lots of a pass, and the put-together of what they reported
    let lots = |cell: &Cell, notes: &[Note]| -> (Vec<u128>, PutReport) {
        let mut nanos = Vec::new();
        let mut whole = PutReport::default();
        for chunk in notes.chunks(lot) {
            let one = Instant::now();
            let report = cell.put_notes(chunk, ACTOR).expect(/* bench */ "the lot");
            nanos.push(one.elapsed().as_nanos());
            whole.notes += report.notes;
            whole.created += report.created;
            whole.rewritten += report.rewritten;
        }
        (nanos, whole)
    };

    let scenario = |name: &str, passes: &[(&str, &[Note])]| {
        if args.solo.is_some_and(|solo| solo != name) {
            return;
        }
        let db = work.join(format!("{name}.sqlite"));
        let cell = Cell::create_unjudged(&db, name, ACTOR).expect(/* bench */ "create");
        let schema = cell
            .debug_column("SELECT value FROM meta WHERE key = 'schema_version'")
            .expect(/* bench */ "the schema")
            .first()
            .cloned()
            .unwrap_or_default();
        for (pass, notes) in passes {
            let (nanos, whole) = lots(&cell, notes);
            let line = figures(pass, &nanos, whole);
            println!("{line}");
            eprintln_pass(&line);
        }
        drop(cell);
        let line = files(name, &db, &schema);
        println!("{line}");
        eprintln!(
            "file alla fine ({name}): {} MB, wal {} MB",
            line["file_bytes"].as_u64().unwrap_or(0) / 1_000_000,
            line["wal_bytes"].as_u64().unwrap_or(0) / 1_000_000,
        );
    };

    scenario("nuove", &[("nuove", &first)]);
    scenario(
        "riindice",
        &[("riindice_primo", &first), ("riindice", &again)],
    );
    scenario(
        "riscritture",
        &[("riscritture_primo", &first), ("riscritture", &other)],
    );

    if let Err(e) = std::fs::remove_dir_all(&work) {
        eprintln!("cannot remove {}: {e}", work.display());
    }
}
