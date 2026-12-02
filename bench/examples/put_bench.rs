// SPDX-License-Identifier: Apache-2.0

//! v0.6.21 (F1): the insert scenarios, measured TAG BY TAG. The same file
//! — byte for byte — runs in a worktree of every tag since `fase-v0.4.3`,
//! with the bench's fixed seed: the data never changes, only the engine
//! under it. No embedding.
//!
//! - `nuove`: N `put_note` of fresh notes into a new cell;
//! - `riscritture`: N fresh notes, then a second `put_note` of each — same
//!   id, changed body;
//! - `riindice`: N fresh notes, then the same note again — same id, same
//!   body, the edit time moved. This is Homun's re-index of a history
//!   (`backfillStory`: one `put` at a time, a deterministic id, the same
//!   text read again); `riscritture` is what an edit costs.
//!
//! The second pass of `riscritture` and of `riindice` stops at N puts or
//! when `--max-secs` (default 60) have gone, whichever comes first: a tag
//! on which a rewrite takes seconds still gets its rate, in a minute.
//!
//! The notes have Homun's shape: `event`, no title, a short chat body, one
//! `entry/<n>` tag, the `x-homun` extension, the actor `homun:story`. Per
//! pass: note/s, p50 and p95 of the single `put`, the rhythm window by
//! window; the cell's files at the end. The code uses only
//! [`Cell::create`], [`Cell::put_note`] and [`Cell::get`]: it has to build
//! on every tag.
//!
//! ```text
//! cargo run --release --locked -p engramma-bench --example put_bench -- 10000
//! ```
//!
//! Options: the number of notes (default 10 000), `--max-secs S`,
//! `--solo nuove|riscritture|riindice`, `--dir DIR` (where the cells go; a
//! fresh folder is made and removed inside it), `--keep` (leave the cells
//! on disk), `--binding-shape` (every `put` also reads the note before and
//! after, as the Node binding's `put` does). One JSON object per line on
//! stdout, a pass at a time; the same numbers on stderr.

use std::path::Path;
use std::time::{Duration, Instant};

use engramma_core::format::yaml::YamlValue;
use engramma_core::format::{At, Note, NoteType};
use engramma_core::{Cell, Confidence, Status};
use time::OffsetDateTime;
use ulid::Ulid;

/// The bench's fixed seed (`bench/src/main.rs`): same corpus on every run,
/// on every tag, on every machine.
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

/// The id of an entry: its creation time and 80 random bits (Homun derives
/// them from a hash of the entry).
fn entry_id(i: usize, rng: &mut Rng) -> Ulid {
    let random = u128::from(rng.next()) | (u128::from(rng.next() & 0xffff) << 64);
    Ulid::from_parts((FIRST_AT_MS + i as i64 * 60_000) as u64, random)
}

/// The note of entry `i`, as first written (`version` 0) or as rewritten
/// (`version` 2: same id, same header, another body). The re-index is
/// [`moved`]: the same note, the edit time moved.
fn note(i: usize, version: u8, id: Ulid, rng: &mut Rng) -> Note {
    // the user writes 18 words, the assistant 22 — as in Homun's script;
    // here the words are drawn, there they repeat three by three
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
        // the edit time moves at every rewrite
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

/// The same note at its re-index: the edit time moved (the binding stamps
/// it), everything else as it was — the text is read again, and it is the
/// same text.
fn moved(note: &Note) -> Note {
    let mut again = note.clone();
    again.updated_at = At(note.updated_at.0 + time::Duration::hours(1));
    again
}

struct Args {
    n: usize,
    max_secs: f64,
    solo: Option<&'static str>,
    dir: Option<std::path::PathBuf>,
    keep: bool,
    binding_shape: bool,
}

fn parse_args() -> Args {
    let mut args = Args {
        n: 10_000,
        max_secs: 60.0,
        solo: None,
        dir: None,
        keep: false,
        binding_shape: false,
    };
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--max-secs" => {
                args.max_secs = it
                    .next()
                    .expect(/* bench */ "--max-secs S")
                    .parse()
                    .expect(/* bench */ "a number of seconds")
            }
            "--solo" => {
                args.solo = Some(match it.next().expect(/* bench */ "--solo NOME").as_str() {
                    "nuove" => "nuove",
                    "riscritture" => "riscritture",
                    "riindice" => "riindice",
                    other => panic!("--solo: «{other}» is not a scenario"),
                });
            }
            "--dir" => {
                args.dir = Some(std::path::PathBuf::from(
                    it.next().expect(/* bench */ "--dir DIR"),
                ))
            }
            "--keep" => args.keep = true,
            "--binding-shape" => args.binding_shape = true,
            other => args.n = other.parse().expect(/* bench */ "a number of notes"),
        }
    }
    args
}

/// The write as it is timed. With the binding's shape a `put` reads the
/// note before (does it exist? what state does it keep?) and after (the
/// view the caller gets back), as the Node binding's `put` does.
struct Put<'a> {
    cell: &'a Cell,
    binding_shape: bool,
}

impl Put<'_> {
    fn one(&self, id: &Ulid, note: &Note) {
        if self.binding_shape {
            let _ = self.cell.get(id);
        }
        self.cell.put_note(note, ACTOR).expect(/* bench */ "put");
        if self.binding_shape {
            let _ = self.cell.get(id);
        }
    }
}

/// `n` steps, the time of each one (nanoseconds), and whether the pass
/// stopped at the time budget before the end.
fn timed<F: FnMut(usize)>(n: usize, budget: Option<Duration>, mut step: F) -> (Vec<u128>, bool) {
    let start = Instant::now();
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        if let Some(budget) = budget
            && i > 0
            && start.elapsed() >= budget
        {
            return (out, true);
        }
        let one = Instant::now();
        step(i);
        out.push(one.elapsed().as_nanos());
    }
    (out, false)
}

/// Nearest-rank percentile of sorted durations.
fn pct(sorted: &[u128], p: f64) -> u128 {
    let rank = ((p / 100.0) * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

/// The figures of one pass: note/s over the whole pass, the single `put`
/// at p50 and p95 (and p99, the max, the mean), and the rate window by
/// window — a cost that grows with the cell shows here. With few puts the
/// single durations travel too (the pass stopped at its budget).
fn figures(scenario: &str, nanos: &[u128], window: usize, stopped: bool) -> serde_json::Value {
    let n = nanos.len();
    let total: u128 = nanos.iter().sum();
    let mut sorted = nanos.to_vec();
    sorted.sort_unstable();
    let per_window: Vec<f64> = nanos
        .chunks(window)
        .map(|w| w.len() as f64 / (w.iter().sum::<u128>() as f64 / 1e9))
        .collect();
    let mut out = serde_json::json!({
        "scenario": scenario,
        "n": n,
        "secs": total as f64 / 1e9,
        "note_s": n as f64 / (total as f64 / 1e9),
        "p50_us": pct(&sorted, 50.0) as f64 / 1e3,
        "p95_us": pct(&sorted, 95.0) as f64 / 1e3,
        "p99_us": pct(&sorted, 99.0) as f64 / 1e3,
        "max_us": sorted[n - 1] as f64 / 1e3,
        "mean_us": total as f64 / n as f64 / 1e3,
        "window": window,
        "note_s_per_window": per_window,
        "stopped_at_budget": stopped,
    });
    if n <= 200 {
        out["nanos"] = serde_json::json!(nanos);
    }
    out
}

/// The cell's files at the end: the main file, the WAL, and the total.
fn files(cell: &str, db: &Path, schema: &str) -> serde_json::Value {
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

fn schema_of(cell: &Cell) -> String {
    cell.debug_column("SELECT value FROM meta WHERE key = 'schema_version'")
        .expect(/* bench */ "the schema")
        .first()
        .cloned()
        .unwrap_or_default()
}

fn eprintln_pass(line: &serde_json::Value) {
    eprintln!(
        "{}: {} put in {:.2} s → {:.0} note/s, p50 {:.0} µs, p95 {:.0} µs, p99 {:.0} µs, max {:.1} ms{}",
        line["scenario"].as_str().unwrap_or("?"),
        line["n"],
        line["secs"].as_f64().unwrap_or(0.0),
        line["note_s"].as_f64().unwrap_or(0.0),
        line["p50_us"].as_f64().unwrap_or(0.0),
        line["p95_us"].as_f64().unwrap_or(0.0),
        line["p99_us"].as_f64().unwrap_or(0.0),
        line["max_us"].as_f64().unwrap_or(0.0) / 1e3,
        if line["stopped_at_budget"] == serde_json::Value::Bool(true) {
            " (fermatasi al tetto di tempo)"
        } else {
            ""
        },
    );
}

/// One scenario: a new cell, and its passes in order — the first index of
/// the corpus, then (if any) the second pass over the same notes. Every
/// pass prints its line as soon as it is measured.
fn scenario(
    dir: &Path,
    name: &str,
    ids: &[Ulid],
    passes: &[(&str, &[Note])],
    budget: Option<Duration>,
    args: &Args,
) {
    let db = dir.join(format!("{name}.sqlite"));
    let cell = Cell::create_unjudged(&db, name, ACTOR).expect(/* bench */ "create");
    let schema = schema_of(&cell);
    let put = Put {
        cell: &cell,
        binding_shape: args.binding_shape,
    };
    let window = 1_000;
    for (pass, notes) in passes {
        // the budget is for the second pass: the first index is the whole
        // corpus, always
        let (nanos, stopped) = timed(notes.len(), budget, |i| put.one(&ids[i], &notes[i]));
        let line = figures(pass, &nanos, window, stopped);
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
}

fn main() {
    let args = parse_args();
    let n = args.n;
    let base = args.dir.clone().unwrap_or_else(std::env::temp_dir);
    let work = base.join(format!("put-bench-{}", std::process::id()));
    std::fs::create_dir_all(&work).expect(/* bench */ "the work folder");

    // the corpus, before any clock runs: the ids, the first index of
    // every note, its re-index (the same body) and its rewrite (another
    // body)
    let mut rng = Rng(SEED);
    let ids: Vec<Ulid> = (0..n).map(|i| entry_id(i, &mut rng)).collect();
    let first: Vec<Note> = (0..n).map(|i| note(i, 0, ids[i], &mut rng)).collect();
    let again: Vec<Note> = first.iter().map(moved).collect();
    let other: Vec<Note> = (0..n).map(|i| note(i, 2, ids[i], &mut rng)).collect();

    let budget = Duration::from_secs_f64(args.max_secs);
    let run = |name: &str, passes: &[(&str, &[Note])]| {
        if args.solo.is_none_or(|solo| solo == name) {
            // only a second pass can meet the budget
            let budget = if passes.len() > 1 { Some(budget) } else { None };
            scenario(&work, name, &ids, passes, budget, &args);
        }
    };
    let first = first.as_slice();

    // --- nuove: N puts of fresh notes into a new cell
    run("nuove", &[("nuove", first)]);

    // --- riscritture: N fresh notes, then each one again (same id,
    // another body)
    run(
        "riscritture",
        &[("riscritture_primo", first), ("riscritture", &other)],
    );

    // --- riindice: N fresh notes, then the same note again (same id,
    // same body, the edit time moved): Homun's re-index
    run(
        "riindice",
        &[("riindice_primo", first), ("riindice", &again)],
    );

    if !args.keep
        && let Err(e) = std::fs::remove_dir_all(&work)
    {
        eprintln!("cannot remove {}: {e}", work.display());
    }
}
