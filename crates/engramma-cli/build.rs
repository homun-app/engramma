// SPDX-License-Identifier: Apache-2.0

//! v0.6.10 (J3): the binary says WHICH sources built it. The commit (and
//! the `-dirty` mark when the tree was not clean) is baked at compile
//! time, next to the schema the binary supports, so a test bench — or a
//! human — can refuse a stale binary instead of measuring it. The same
//! env is baked into the Node addon (its own build.rs): the bench
//! compares the two and refuses to start when they disagree.
//!
//! v0.7.1: the interface of the app goes INSIDE the binary. `npm run
//! build` in `app/` writes `app/dist/`; this script walks that folder and
//! bakes every file into `$OUT_DIR/ui_assets.rs` — the table `ASSETS` of
//! `src/serve/ui.rs`: the path of a file, its bytes and its MIME type,
//! decided HERE, from the extension (`src/serve/ui/mime.rs`, compiled by
//! this script too: the decision and its tests are one file). The binary
//! needs no file beside it, and nothing of the interface is read at
//! runtime. A binary built WITHOUT the folder — `cargo build` alone —
//! carries an empty table, says it carries no interface
//! (`ENGRAMMA_APP_UI=0`), and a build after `npm run build` carries it:
//! the folder is watched, present or not.

use std::path::{Path, PathBuf};
use std::process::Command;

/// The MIME type of a file of the interface: the table this script
/// decides with, and the tests of the binary hold (`serve::ui::mime`).
#[path = "src/serve/ui/mime.rs"]
mod mime;

fn main() {
    // The stack of the main thread is decided by the linker on Windows, and
    // is 1 MiB by default: the command line overflowed it before its first
    // word (seen on a runner). Unix gives 8 MiB; so does this.
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
            println!("cargo:rustc-link-arg-bins=/STACK:8388608");
        } else {
            println!("cargo:rustc-link-arg-bins=-Wl,--stack,8388608");
        }
    }
    // rebuild when the commit moves: HEAD covers checkouts, the ref file
    // covers new commits on the same branch (a path that does not exist
    // — a tarball build — simply never triggers, and the env falls back
    // to "unknown")
    println!("cargo:rerun-if-changed=.git/HEAD");
    println!("cargo:rerun-if-changed=.git/refs/heads/main");
    let commit = || -> String {
        let head = Command::new("git")
            .args(["rev-parse", "HEAD"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
        let Some(head) = head.filter(|h| h.len() >= 7) else {
            return "unknown".into();
        };
        let dirty = Command::new("git")
            .args(["diff-index", "--quiet", "HEAD", "--"])
            .output()
            .map(|o| !o.status.success())
            .unwrap_or(false);
        if dirty {
            format!("{}-dirty", &head[..7])
        } else {
            head[..7].to_string()
        }
    }();
    println!("cargo:rustc-env=ENGRAMMA_BUILD_COMMIT={commit}");
    // the schema the binary supports, read from the one source of truth
    // (core's schema.rs — the same line the code's own const comes
    // from; a missing or moved line fails the build, not the silence)
    let schema_src = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../engramma-core/src/cell/schema.rs");
    let src = std::fs::read_to_string(&schema_src)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", schema_src.display()));
    let schema = src
        .lines()
        .find_map(|l| l.trim().strip_prefix("pub const SCHEMA_VERSION: i64 = "))
        .and_then(|rest| rest.trim_end_matches(';').trim().parse::<i64>().ok())
        .unwrap_or_else(|| panic!("SCHEMA_VERSION not found in {}", schema_src.display()));
    println!("cargo:rustc-env=ENGRAMMA_SCHEMA={schema}");

    the_interface();
}

// ---------------------------------------------------------------------------
// v0.7.1: the interface of the app, baked into the binary
// ---------------------------------------------------------------------------

/// A file of the interface as the walk finds it: its path under the root
/// of the interface (`assets/index-<hash>.js`), where it is, its mime.
type Baked = (String, PathBuf, &'static str);

/// v0.7.1: bake `app/dist/` into the table `ui.rs` includes, and say
/// whether there was one to bake. The folder is watched whether it is
/// there or not: cargo re-runs this script when it appears (checked on
/// cargo 1.95), so the build after `npm run build` carries the interface
/// without a `clean`.
fn the_interface() {
    // the repository is two levels above the package (`crates/<name>`),
    // and `app/` is at its root: no `..` reaches the table
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dist = manifest
        .parent()
        .and_then(Path::parent)
        .unwrap_or_else(|| {
            panic!(
                "{}: the package is not two levels under its repository",
                manifest.display()
            )
        })
        .join("app/dist");
    // watched by the path that is walked — cargo takes an absolute one —
    // so the watch and the walk cannot spell the folder two ways
    println!("cargo:rerun-if-changed={}", dist.display());
    let mut files = Vec::new();
    if dist.is_dir() {
        walk(&dist, "", &mut files);
    }
    // by path: the same folder bakes the same binary, whoever walks it
    files.sort_unstable();
    let carried = files.iter().any(|(path, ..)| path == "index.html");
    if dist.is_dir() && !carried {
        // said, not failed: an empty leftover folder must not block a
        // build — but the folder is the intent to carry the interface,
        // and a binary that carries none should never come as a surprise
        println!(
            "cargo:warning=app/dist is there and holds no index.html: this binary will carry \
             no app interface, and `engramma app` will say so. The folder is what an \
             interrupted `npm run build` leaves, or one made by hand: `npm run build` in \
             app/ writes the interface again, and the next build carries it"
        );
    }
    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR: cargo sets it"));
    write_table(&out_dir.join("ui_assets.rs"), &files);
    // what the suites read to know which binary they are testing
    println!("cargo:rustc-env=ENGRAMMA_APP_UI={}", u8::from(carried));
}

/// Every plain file under `dir`, with the path it has under the root of
/// the interface. A file this script cannot type fails the build, named:
/// under `nosniff` a wrong type breaks a file silently in the browser,
/// and a new kind of file is a decision, not a default.
fn walk(dir: &Path, under: &str, files: &mut Vec<Baked>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .and_then(|read| read.collect::<Result<Vec<_>, _>>())
        .unwrap_or_else(|e| panic!("{}: cannot be read: {e}", dir.display()));
    // in the order of the names: the sort below makes the table the same,
    // and this makes a failure name the same file, every time
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        let name = entry
            .file_name()
            .into_string()
            .unwrap_or_else(|name| panic!("{}: its name is not UTF-8 ({name:?})", path.display()));
        let kind = entry
            .file_type()
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        if kind.is_dir() {
            walk(&path, &format!("{under}{name}/"), files);
        } else if kind.is_file() {
            let mime = mime::of(&name).unwrap_or_else(|why| {
                panic!(
                    "{}: {why} — a new kind of file in the interface is a decision: add the \
                     extension to the table of src/serve/ui/mime.rs, or take the file out of \
                     app/dist",
                    path.display()
                )
            });
            files.push((format!("{under}{name}"), path, mime));
        } else {
            panic!(
                "{}: not a plain file — nothing else is baked into the binary",
                path.display()
            );
        }
    }
}

/// The table as `ui.rs` includes it: a row per file, its path, its bytes
/// and its mime — the shape the plan gives,
/// `static ASSETS: &[(&str, &[u8], &str)]`.
fn write_table(to: &Path, files: &[Baked]) {
    let mut text = String::from(
        "// Written by build.rs: the files of app/dist, baked into the binary.\n\
         static ASSETS: &[(&str, &[u8], &str)] = &[\n",
    );
    for (path, file, mime) in files {
        let file = file
            .to_str()
            .unwrap_or_else(|| panic!("{}: its path is not UTF-8", file.display()));
        text.push_str(&format!(
            "    ({path:?}, include_bytes!({file:?}), {mime:?}),\n"
        ));
    }
    text.push_str("];\n");
    std::fs::write(to, text).unwrap_or_else(|e| panic!("{}: cannot be written: {e}", to.display()));
}
