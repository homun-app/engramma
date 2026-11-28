// SPDX-License-Identifier: Apache-2.0

//! v0.6.22 (tappa 3): what the REBUILD of the projection costs. The
//! derived state of a cell is a cache of its log under the rules of a
//! version; the first open for writing after the rules change rebuilds
//! the notes the change touched (`Cell::catch_up`). This measures that
//! rebuild on a cell of N notes — the notes the shape names (one in a
//! hundred here: a lapide, then another operation on the same note) and,
//! for comparison, EVERY note of the cell — plus what the open pays when
//! the cell owes nothing (one read of `meta`).
//!
//! No embedding model: the vectors are nobody's here, as in `put_bench`.
//!
//! ```text
//! cargo run --release --locked -p engramma-bench --example catch_up_bench -- 10000
//! ```
//!
//! Options: the number of notes (default 10 000), `--dir PATH` (where the
//! cell lives; default: the temp folder). One JSON object on stdout, the
//! same numbers on stderr.

use std::time::{Duration, Instant};

use engramma_core::format::{At, Note, NoteType};
use engramma_core::{Cell, Confidence, NotePatch, Status};
use time::OffsetDateTime;
use ulid::Ulid;

/// The bench's fixed seed (`bench/src/main.rs`).
const SEED: u64 = 0x2026_1105;

/// The entries start here (ms): November 2023, like Homun's script.
const FIRST_AT_MS: i64 = 1_700_000_000_000;

const WORDS: [&str; 12] = [
    "progetto", "cliente", "riunione", "report", "fattura", "viaggio", "treno", "Milano", "Roma",
    "budget", "lunedì", "martedì",
];

const ACTOR: &str = "homun:story";

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

fn entry_id(i: usize, rng: &mut Rng) -> Ulid {
    let random = u128::from(rng.next()) | (u128::from(rng.next() & 0xffff) << 64);
    Ulid::from_parts((FIRST_AT_MS + i as i64 * 60_000) as u64, random)
}

fn note(i: usize, id: Ulid, rng: &mut Rng) -> Note {
    let mut body = String::new();
    for _ in 0..20 {
        body.push_str(WORDS[rng.next() as usize % WORDS.len()]);
        body.push(' ');
    }
    body.push_str(&format!("numero {}", i + 1));
    let at = At(OffsetDateTime::from_unix_timestamp_nanos(
        (FIRST_AT_MS + i as i64 * 60_000) as i128 * 1_000_000,
    )
    .expect(/* bench */ "a valid instant"));
    Note {
        id,
        note_type: NoteType::Event,
        title: None,
        body,
        tags: vec![format!("entry/{}", i + 1)],
        scope: None,
        lang: None,
        source: format!("homun:chat/{ACTOR}/{}", i + 1),
        confidence: Confidence::Stated,
        status: Status::Active,
        valid_from: None,
        valid_to: None,
        supersedes: vec![],
        created_at: at,
        updated_at: at,
        extensions: vec![],
    }
}

fn timed<T>(what: impl FnOnce() -> T) -> (T, Duration) {
    let started = Instant::now();
    let out = what();
    (out, started.elapsed())
}

/// The median of three runs.
fn median(runs: &[Duration]) -> Duration {
    let mut sorted = runs.to_vec();
    sorted.sort();
    sorted[sorted.len() / 2]
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1_000.0
}

fn main() {
    let mut n = 10_000_usize;
    let mut dir: Option<std::path::PathBuf> = None;
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--dir" => {
                dir = Some(
                    it.next()
                        .expect(/* bench */ "--dir PATH")
                        .parse()
                        .expect(/* bench */ "a folder"),
                );
            }
            other => n = other.parse().expect(/* bench */ "a number of notes"),
        }
    }
    let work = dir
        .unwrap_or_else(std::env::temp_dir)
        .join(format!("catch-up-bench-{}", std::process::id()));
    std::fs::create_dir_all(&work).expect(/* bench */ "the work folder");
    let path = work.join("cella.sqlite");

    // the corpus: N notes in lots of a thousand
    let mut rng = Rng(SEED);
    let ids: Vec<Ulid> = (0..n).map(|i| entry_id(i, &mut rng)).collect();
    let ((), built) = timed(|| {
        let cell = Cell::create(&path, "bench", ACTOR).expect(/* bench */ "the cell");
        for (first, lot) in ids.chunks(1_000).enumerate() {
            let base = first * 1_000;
            let notes: Vec<Note> = lot
                .iter()
                .enumerate()
                .map(|(k, &id)| note(base + k, id, &mut rng))
                .collect();
            cell.put_notes(&notes, ACTOR).expect(/* bench */ "the lot");
        }
        drop(cell);
    });
    // the shape: one note in a hundred gets a lapide, then another
    // operation on the same note (the writer holds the lapide: its patch
    // reopens the note — the selection reads the log, not the outcome)
    let under_a_lapide: Vec<Ulid> = ids.iter().step_by(100).copied().collect();
    let ((), shaped) = timed(|| {
        let cell = Cell::open(&path).expect(/* bench */ "the cell");
        for id in &under_a_lapide {
            cell.delete_note(id, ACTOR).expect(/* bench */ "the lapide");
            cell.patch_note(
                id,
                &NotePatch {
                    title: Some(Some("riaperto".into())),
                    ..Default::default()
                },
                ACTOR,
            )
            .expect(/* bench */ "the operation after it");
        }
    });

    // what the open pays when the cell owes nothing, and the one read it
    // gained
    let mut plain_opens = Vec::new();
    let mut probes = Vec::new();
    for _ in 0..5 {
        let (cell, took) = timed(|| Cell::open(&path).expect(/* bench */ "the cell"));
        plain_opens.push(took);
        // the read itself, a thousand times (the lock of the cell
        // included): per call
        let (_, probe) = timed(|| {
            for _ in 0..1_000 {
                cell.debug_column("SELECT value FROM meta WHERE key = 'derived_rules'")
                    .expect(/* bench */ "the row");
            }
        });
        probes.push(probe);
    }
    let probe_ns_per_call: u128 = median(&probes).as_nanos() / 1_000;

    // the rebuild of the notes the shape names — the first open for
    // writing after the rules changed: the row of `meta` goes, and the
    // cell is opened as it is (the rebuild is `catch_up`'s own, timed)
    let mut selected = Vec::new();
    let mut selected_count = 0;
    for _ in 0..3 {
        forget_the_row(&path);
        let cell = Cell::open_as_is(&path).expect(/* bench */ "as it is");
        let (count, took) = timed(|| cell.catch_up().expect(/* bench */ "the rebuild"));
        selected_count = count;
        selected.push(took);
        drop(cell);
    }
    // …and EVERY note of the cell, for comparison (the same walk, on all
    // of them: what a «rebuild everything» rule would cost)
    let mut every = Vec::new();
    for _ in 0..3 {
        let cell = Cell::open_as_is(&path).expect(/* bench */ "as it is");
        let (_, took) = timed(|| cell.rederive_notes(&ids).expect(/* bench */ "the walk"));
        every.push(took);
        drop(cell);
    }

    let the_cell = Cell::open(&path).expect(/* bench */ "the cell");
    let verified = the_cell.verify().expect(/* bench */ "verify").ok();
    drop(the_cell);
    let _ = std::fs::remove_dir_all(&work);

    let plain_median = median(&plain_opens);
    let selected_median = median(&selected);
    let every_median = median(&every);
    let line = serde_json::json!({
        "notes": n,
        "under_a_lapide": under_a_lapide.len(),
        "built_s": built.as_secs_f64(),
        "shaped_s": shaped.as_secs_f64(),
        "plain_open_ms": ms(plain_median),
        "meta_read_us": probe_ns_per_call as f64 / 1_000.0,
        "rebuild_selected_notes": selected_count,
        "rebuild_selected_ms": ms(selected_median),
        "rebuild_selected_us_per_note": selected_median.as_micros() as f64
            / selected_count.max(1) as f64,
        "rebuild_every_ms": ms(every_median),
        "rebuild_every_us_per_note": every_median.as_micros() as f64 / n as f64,
        "verify_ok": verified,
    });
    println!("{line}");
    eprintln!(
        "{} note ({} con una lapide seguita da un'altra operazione): la ricostruzione di quelle \
         {} prende {:.1} ms ({:.0} µs a nota), di TUTTE {:.0} ms ({:.0} µs a nota); \
         l'apertura che non deve nulla {:.2} ms, la lettura di `meta` {:.0} µs; verify {}",
        n,
        under_a_lapide.len(),
        selected_count,
        ms(selected_median),
        selected_median.as_micros() as f64 / selected_count.max(1) as f64,
        ms(every_median),
        every_median.as_micros() as f64 / n as f64,
        ms(plain_median),
        probe_ns_per_call as f64 / 1_000.0,
        if verified { "verde" } else { "ROSSO" },
    );
}

/// The cell as an older engine left it, as far as the row goes: no row
/// says under which rules its state was derived.
fn forget_the_row(path: &std::path::Path) {
    let conn = rusqlite::Connection::open(path).expect(/* bench */ "the file");
    conn.execute("DELETE FROM meta WHERE key = 'derived_rules'", [])
        .expect(/* bench */ "no row");
    drop(conn);
}
