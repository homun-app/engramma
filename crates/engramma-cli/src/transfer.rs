// SPDX-License-Identifier: Apache-2.0

//! The whole memory in one file, to carry it to another Engramma: what the
//! Settings of the app call «Export» and «Import».
//!
//! **What travels:** every cell of the root as it stands — notes, versions,
//! the queue, the decisions, the vectors — with the original files of its
//! documents. **What stays:** everything that belongs to this computer: the
//! key of the device, the permissions of the assistants and their launch
//! keys, the shared devices, the folders, the configuration. What an
//! assistant wrote keeps its name and the effect it had. Whoever opens the file reads
//! the memory: it is not encrypted, and the app says so.
//!
//! The file is a zip: `cells/<name>.sqlite`, `blobs/<blake3>` and
//! [`MANIFEST`], which names every other entry with its length and digest.
//!
//! An import goes into a NEW Engramma: a cell is created, or takes the place
//! of one nobody wrote in ([`Cell::replace_untouched`]). It never mixes two
//! memories and never writes over one: a cell that holds something else stops
//! the whole import before the first byte moves.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use engramma_core::cell::transfer::{copy_snapshot, foreign_matter};
use engramma_core::{Cell, blobs, grants::is_cell_name, private, snapshot_of};
use serde::{Deserialize, Serialize};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::output::CliError;

/// The entry that says what the file is and lists the others.
const MANIFEST: &str = "engramma-memory.json";
/// The mark of the format, and the one version this binary writes and reads.
const FORMAT: &str = "engramma-memory";
const VERSION: u32 = 1;
/// The manifest of a memory is small: more than this is not one of ours.
const MAX_MANIFEST: u64 = 64 * 1024 * 1024;
/// Where the files of a transfer live while it lasts, under the root.
const DESK: &str = "transfer";

/// A cell, as the file tells of it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CellInfo {
    pub name: String,
    /// `memory` or `documents`.
    pub kind: String,
    /// Its living notes, or its documents.
    pub count: u64,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    bytes: u64,
    blake3: String,
}

#[derive(Serialize, Deserialize)]
struct Manifest {
    format: String,
    version: u32,
    /// The version of Engramma that wrote the file.
    engramma: String,
    made_at: String,
    /// What the computer of origin is called.
    device: String,
    /// The cell its app was showing.
    primary: String,
    cells: Vec<CellInfo>,
    files: BTreeMap<String, Entry>,
}

/// A memory ready to be downloaded. The file goes away with this value.
pub struct Export {
    file: tempfile::NamedTempFile,
    pub bytes: u64,
    pub cells: Vec<CellInfo>,
    /// Originals the documents name and this computer does not have.
    pub missing_originals: usize,
}

impl Export {
    /// The file, to be read from its beginning; its name on disk lasts as
    /// long as the value it comes with.
    pub fn into_parts(self) -> std::io::Result<(File, tempfile::TempPath)> {
        let file = self.file.reopen()?;
        Ok((file, self.file.into_temp_path()))
    }
}

/// What an import would do to one cell of this root.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// There is no such cell here, or nobody wrote in it: it goes in.
    Free,
    /// The very same content is already here.
    Same,
    /// Something else is here: nothing is imported.
    Taken,
}

/// A file that was read and checked, and waits for the person's word.
pub struct Import {
    stage: tempfile::TempDir,
    pub made_at: String,
    pub device: String,
    pub cells: Vec<(CellInfo, Place)>,
    blobs: Vec<String>,
}

fn bad(what: &str) -> CliError {
    CliError::usage(format!("this is not a whole Engramma memory file: {what}"))
}

fn zip_error(e: zip::result::ZipError) -> CliError {
    match e {
        zip::result::ZipError::Io(e) => CliError::from(e),
        _ => bad("the archive cannot be read"),
    }
}

/// The private folder where the files of a transfer live, made if missing.
pub fn desk(root: &Path) -> Result<PathBuf, CliError> {
    let dir = root.join(DESK);
    private::create_dir_all(&dir)?;
    Ok(dir)
}

/// Take away what a transfer interrupted by the end of the process left
/// behind: a copy of the memory must not stay there unseen. Called when the
/// one server of a root starts.
pub fn clear_desk(root: &Path) {
    let dir = root.join(DESK);
    if dir
        .symlink_metadata()
        .is_ok_and(|m| m.is_dir() && !m.is_symlink())
    {
        let _ = fs::remove_dir_all(dir);
    }
}

/// Room for `bytes` more on the drive of the root.
pub fn check_room(root: &Path, bytes: u128) -> Result<(), CliError> {
    crate::local_source::check_capacity(root, bytes).map_err(|why| {
        if why == "no_space" {
            CliError::usage("there is not enough free space on the disk of this computer")
        } else {
            CliError::internal("the free space of the disk cannot be read")
        }
    })
}

/// Open a staged cell, and accept it only if its whole audit passes. The
/// originals are not beside it: they travel with digests of their own, and
/// one this computer never had is counted, not refused.
fn audited(path: &Path, name: &str) -> Result<Cell, CliError> {
    let cell = Cell::open_unjudged(path).map_err(|e| crate::open_cell_error(path, e))?;
    let mut report = cell.verify()?;
    report.bad_blobs.clear();
    if !report.ok() {
        return Err(CliError::usage(format!(
            "the memory `{name}` does not pass its integrity check"
        )));
    }
    Ok(cell)
}

fn copy_in(
    zip: &mut ZipWriter<&File>,
    files: &mut BTreeMap<String, Entry>,
    name: String,
    from: &Path,
    method: CompressionMethod,
) -> Result<(), CliError> {
    let options = SimpleFileOptions::default()
        .compression_method(method)
        .large_file(true);
    zip.start_file(name.as_str(), options).map_err(zip_error)?;
    let (bytes, blake3) = copy_hashed(&mut File::open(from)?, zip, u64::MAX)?;
    files.insert(name, Entry { bytes, blake3 });
    Ok(())
}

/// Copy at most `limit` bytes, and say how many they were and their digest.
fn copy_hashed(
    from: &mut impl Read,
    to: &mut impl Write,
    limit: u64,
) -> Result<(u64, String), CliError> {
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0_u8; 256 * 1024];
    let mut total = 0_u64;
    loop {
        let n = from.read(&mut buf)?;
        if n == 0 {
            return Ok((total, hasher.finalize().to_hex().to_string()));
        }
        total += n as u64;
        if total > limit {
            return Err(bad("a part is longer than it says"));
        }
        hasher.update(&buf[..n]);
        to.write_all(&buf[..n])?;
    }
}

/// Write the whole memory of `root` in one file. `primary` is the cell the
/// app shows, open; the others are opened one at a time.
///
/// Each cell is copied while it may be in use and its copy is audited: a
/// file that could not be imported is never handed over.
pub fn export(
    root: &Path,
    primary: (&str, &Cell),
    device: &str,
    made_at: String,
) -> Result<Export, CliError> {
    let desk = desk(root)?;
    let stage = tempfile::Builder::new()
        .prefix("export-")
        .tempdir_in(&desk)?;
    let cells_dir = root.join("cells");
    let mut names: BTreeSet<String> = engramma_core::root::cell_names(root)?.into_iter().collect();
    names.insert(primary.0.to_string());
    let mut snapshots: Vec<(String, String)> = Vec::new();
    for entry in fs::read_dir(&cells_dir).into_iter().flatten().flatten() {
        let file = entry.file_name().to_string_lossy().into_owned();
        if let Some((cell, _)) = snapshot_of(&file) {
            snapshots.push((cell.to_string(), file.clone()));
        }
    }

    let mut out = tempfile::Builder::new()
        .prefix("memory-")
        .suffix(".engramma")
        .tempfile_in(&desk)?;
    let mut zip = ZipWriter::new(out.as_file());
    let mut files = BTreeMap::new();
    let mut cells = Vec::new();
    let mut originals = BTreeSet::new();
    for name in names {
        let source = if name == primary.0 {
            primary.1.clone()
        } else {
            let path = cells_dir.join(format!("{name}.sqlite"));
            Cell::open_as_is(&path).map_err(|e| crate::open_cell_error(&path, e))?
        };
        let size = fs::metadata(source.file_path()).map_or(0, |m| m.len());
        check_room(root, 2 * u128::from(size))?;
        let copy = stage.path().join(format!("{name}.sqlite"));
        source.copy_to(&copy)?;
        let mut parts = vec![format!("{name}.sqlite")];
        for (_, file) in snapshots.iter().filter(|(cell, _)| *cell == name) {
            copy_snapshot(&cells_dir.join(file), &stage.path().join(file))?;
            parts.push(file.clone());
        }
        {
            let cell = audited(&copy, &name)?;
            cells.push(CellInfo {
                name: name.clone(),
                kind: cell.kind()?.as_str().to_string(),
                count: cell.living_count()?,
            });
            originals.extend(cell.referenced_blob_hashes()?);
            // the last connection closes here, and the copy is one file again
            cell.checkpoint()?;
            cell.retire()?;
        }
        for part in parts {
            let staged = stage.path().join(&part);
            copy_in(
                &mut zip,
                &mut files,
                format!("cells/{part}"),
                &staged,
                CompressionMethod::Deflated,
            )?;
            fs::remove_file(staged)?;
        }
    }
    let mut missing_originals = 0;
    for hash in originals {
        let path = blobs::blob_path(root, &hash);
        let Ok(meta) = fs::metadata(&path) else {
            missing_originals += 1;
            continue;
        };
        check_room(root, u128::from(meta.len()))?;
        // PDFs and Office files are compressed already
        let name = format!("blobs/{hash}");
        copy_in(
            &mut zip,
            &mut files,
            name.clone(),
            &path,
            CompressionMethod::Stored,
        )?;
        if files[&name].blake3 != hash {
            return Err(CliError::internal(
                "the original file of a document is damaged on this computer",
            ));
        }
    }
    let manifest = Manifest {
        format: FORMAT.into(),
        version: VERSION,
        engramma: env!("CARGO_PKG_VERSION").into(),
        made_at,
        device: device.into(),
        primary: primary.0.into(),
        cells: cells.clone(),
        files,
    };
    zip.start_file(
        MANIFEST,
        SimpleFileOptions::default().compression_method(CompressionMethod::Deflated),
    )
    .map_err(zip_error)?;
    zip.write_all(&serde_json::to_vec(&manifest).map_err(|e| CliError::internal(e.to_string()))?)?;
    zip.finish().map_err(zip_error)?;
    out.flush()?;
    let bytes = out.as_file().metadata()?.len();
    Ok(Export {
        file: out,
        bytes,
        cells,
        missing_originals,
    })
}

/// The manifest of a file, refused unless it is one this binary knows.
fn manifest_of(zip: &mut ZipArchive<File>) -> Result<Manifest, CliError> {
    let entry = zip
        .by_name(MANIFEST)
        .map_err(|_| bad("it was not made by «Export»"))?;
    let mut text = Vec::new();
    entry.take(MAX_MANIFEST).read_to_end(&mut text)?;
    // the mark first: a later version may have another shape
    #[derive(Deserialize)]
    struct Mark {
        format: String,
        version: u32,
    }
    let mark: Mark = serde_json::from_slice(&text).map_err(|_| bad("its list is damaged"))?;
    if mark.format != FORMAT {
        return Err(bad("it was not made by «Export»"));
    }
    if mark.version != VERSION {
        return Err(CliError::usage(
            "this file was made by a newer Engramma: update this one first",
        ));
    }
    serde_json::from_slice(&text).map_err(|_| bad("its list is damaged"))
}

/// Refuse a database [`export`] did not write, before the engine opens it.
fn refuse_foreign(path: &Path, cell: &str) -> Result<(), CliError> {
    match foreign_matter(path, cell) {
        Err(_) => Err(bad("a memory cannot be opened")),
        Ok(Some(what)) => Err(bad(&format!("a memory holds {what}"))),
        Ok(None) => Ok(()),
    }
}

/// The place of each cell in this root. `open` hands over a cell that exists.
fn place(
    staged: &Cell,
    name: &str,
    open: &dyn Fn(&str) -> Result<Option<Cell>, CliError>,
) -> Result<Place, CliError> {
    let Some(here) = open(name)? else {
        return Ok(Place::Free);
    };
    if here.untouched()? {
        // a cell of the other kind is not its place, empty as it may be
        return Ok(if here.kind()? == staged.kind()? {
            Place::Free
        } else {
            Place::Taken
        });
    }
    let same = here.ops_marker()? == staged.ops_marker()?
        && here.state_digest()? == staged.state_digest()?;
    Ok(if same { Place::Same } else { Place::Taken })
}

/// Read a file made by [`export`], check every part of it, and say what
/// importing it would do. Nothing of the memory is touched.
///
/// `primary` is the cell the app of this root shows; `open` hands over a
/// cell of this root when there is one.
pub fn inspect(
    root: &Path,
    file: &Path,
    primary: &str,
    open: &dyn Fn(&str) -> Result<Option<Cell>, CliError>,
) -> Result<Import, CliError> {
    let mut zip =
        ZipArchive::new(File::open(file)?).map_err(|_| bad("the archive cannot be read"))?;
    let manifest = manifest_of(&mut zip)?;
    if manifest.primary != primary {
        return Err(CliError::usage(format!(
            "that app was showing the memory `{}` and this one shows `{primary}`: \
             start Engramma with `--cell {}` and import again",
            manifest.primary, manifest.primary
        )));
    }
    let listed: BTreeSet<&str> = manifest.cells.iter().map(|c| c.name.as_str()).collect();
    if listed.len() != manifest.cells.len()
        || !listed.contains(primary)
        || !listed.iter().all(|name| {
            is_cell_name(name)
                && snapshot_of(&format!("{name}.sqlite")).is_none()
                && manifest.files.contains_key(&format!("cells/{name}.sqlite"))
        })
    {
        return Err(bad("its list is damaged"));
    }
    let total: u128 = manifest.files.values().map(|e| u128::from(e.bytes)).sum();
    // the parts out of the file, then their place in the memory
    check_room(root, total.saturating_mul(2))?;

    let stage = tempfile::Builder::new()
        .prefix("import-")
        .tempdir_in(desk(root)?)?;
    private::create_dir_all(&stage.path().join("cells"))?;
    private::create_dir_all(&stage.path().join("blobs"))?;
    let mut blobs = Vec::new();
    for (name, entry) in &manifest.files {
        // the three names a part may have: none of them leaves the folder
        let known = if let Some(hash) = name.strip_prefix("blobs/") {
            blobs.push(hash.to_string());
            blobs::is_valid_hash(hash) && hash == entry.blake3
        } else if let Some(file) = name.strip_prefix("cells/") {
            match snapshot_of(file) {
                Some((cell, _)) => listed.contains(cell),
                None => file
                    .strip_suffix(".sqlite")
                    .is_some_and(|cell| listed.contains(cell)),
            }
        } else {
            false
        };
        if !known {
            return Err(bad("its list names a part that does not belong there"));
        }
        let mut part = zip.by_name(name).map_err(|_| bad("a part is missing"))?;
        let mut to = private::create_new(&stage.path().join(name))?;
        let (bytes, blake3) = copy_hashed(&mut part, &mut to, entry.bytes)?;
        to.sync_all()?;
        if bytes != entry.bytes || blake3 != entry.blake3 {
            return Err(bad("a part is damaged"));
        }
    }
    for file in manifest.files.keys() {
        if let Some(file) = file.strip_prefix("cells/")
            && let Some((cell, _)) = snapshot_of(file)
        {
            refuse_foreign(&stage.path().join("cells").join(file), cell)?;
        }
    }
    let mut cells = Vec::new();
    for said in &manifest.cells {
        let path = stage
            .path()
            .join("cells")
            .join(format!("{}.sqlite", said.name));
        refuse_foreign(&path, &said.name)?;
        let cell = audited(&path, &said.name)?;
        // the numbers the person reads are counted, not believed
        let info = CellInfo {
            name: said.name.clone(),
            kind: cell.kind()?.as_str().to_string(),
            count: cell.living_count()?,
        };
        let place = place(&cell, &said.name, open)?;
        cells.push((info, place));
        cell.checkpoint()?;
        cell.retire()?;
    }
    Ok(Import {
        stage,
        made_at: manifest.made_at,
        device: manifest.device,
        cells,
        blobs,
    })
}

impl Import {
    /// Whether nothing stands in the way, and there is something to do.
    pub fn ready(&self) -> bool {
        self.cells.iter().all(|(_, place)| *place != Place::Taken)
            && self.cells.iter().any(|(_, place)| *place == Place::Free)
    }

    /// Put the memory in its place. The look of [`inspect`] is taken again,
    /// for all the cells, before the first one moves. Stopped half way — a
    /// disk that fills up — it can be run again: what is already in its
    /// place is found to be the same, and left there.
    pub fn apply(
        &self,
        root: &Path,
        open: &dyn Fn(&str) -> Result<Option<Cell>, CliError>,
    ) -> Result<Vec<CellInfo>, CliError> {
        let staged = self.stage.path();
        let mut moves = Vec::new();
        for (info, _) in &self.cells {
            let path = staged.join("cells").join(format!("{}.sqlite", info.name));
            let cell = Cell::open_as_is(&path)?;
            let now = place(&cell, &info.name, open)?;
            cell.checkpoint()?;
            cell.retire()?;
            match now {
                Place::Taken => {
                    return Err(CliError::usage(format!(
                        "the memory `{}` is not empty here: nothing was imported",
                        info.name
                    )));
                }
                Place::Same => {}
                Place::Free => moves.push((info.clone(), path)),
            }
        }
        // the originals first: a document never names one that is not there
        for hash in &self.blobs {
            let stored = blobs::put_blob(root, &staged.join("blobs").join(hash))
                .map_err(|e| CliError::internal(e.to_string()))?;
            if stored.hash != *hash {
                return Err(CliError::internal(
                    "an original changed while it was copied",
                ));
            }
        }
        let cells_dir = root.join("cells");
        fs::create_dir_all(&cells_dir)?;
        let mut done = Vec::new();
        for (info, path) in moves {
            for entry in fs::read_dir(staged.join("cells"))? {
                let entry = entry?;
                let file = entry.file_name().to_string_lossy().into_owned();
                if snapshot_of(&file).is_some_and(|(cell, _)| cell == info.name) {
                    install(&entry.path(), &cells_dir.join(&file))?;
                }
            }
            match open(&info.name)? {
                Some(here) => here.replace_untouched(&path)?,
                None => install(&path, &cells_dir.join(format!("{}.sqlite", info.name)))?,
            }
            done.push(info);
        }
        Ok(done)
    }
}

/// A file in its place, whole or not at all, and never over another: one
/// with the same content is the one a stopped import had put there.
fn install(from: &Path, to: &Path) -> Result<(), CliError> {
    let dir = to
        .parent()
        .ok_or_else(|| CliError::internal("a cell without a folder"))?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    std::io::copy(&mut File::open(from)?, tmp.as_file_mut())?;
    tmp.as_file().sync_all()?;
    match tmp.persist_noclobber(to) {
        Ok(_) => Ok(()),
        Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => {
            let hash = |p: &Path| {
                blobs::hash_file(p)
                    .map(|(hash, _)| hash)
                    .map_err(|e| CliError::internal(e.to_string()))
            };
            if hash(from)? == hash(to)? {
                Ok(())
            } else {
                Err(CliError::usage(
                    "a memory with that name appeared here: nothing was written over it",
                ))
            }
        }
        Err(e) => Err(e.error.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engramma_core::format::{Note, ParseMode, parse};

    fn test_dir() -> tempfile::TempDir {
        tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .unwrap(/* t */)
    }

    fn note(n: u32, body: &str) -> Note {
        let id = ulid::Ulid::from_parts(1_700_000_000_000 + u64::from(n), u128::from(n));
        let text = format!(
            "---\nid: {id}\ntype: fact\ntitle: {body}\ncreated_at: 2026-01-01T00:00:00Z\n\
             updated_at: 2026-01-01T00:00:00Z\nsource: user\nconfidence: stated\nstatus: active\n\
             ---\n{body}\n"
        );
        parse(&text, ParseMode::Import).unwrap(/* t */).note
    }

    /// A root with its `default` memory, and how it hands over its cells.
    fn root() -> (tempfile::TempDir, Cell) {
        let dir = test_dir();
        let path = dir.path().join("cells").join("default.sqlite");
        let cell = Cell::create_unjudged(&path, "default", "user").unwrap(/* t */);
        (dir, cell)
    }

    fn opener<'a>(
        root: &'a Path,
        primary: &'a Cell,
    ) -> impl Fn(&str) -> Result<Option<Cell>, CliError> + 'a {
        move |name| {
            let path = root.join("cells").join(format!("{name}.sqlite"));
            if name == "default" {
                Ok(Some(primary.clone()))
            } else if path.exists() {
                Ok(Some(Cell::open_unjudged(&path)?))
            } else {
                Ok(None)
            }
        }
    }

    fn exported(root: &Path, cell: &Cell, to: &Path) -> Export {
        let out = export(root, ("default", cell), "Mac", "2027-01-01T00:00:00Z".into())
            .unwrap(/* t */);
        fs::copy(out.file.path(), to).unwrap(/* t */);
        out
    }

    /// The names and the bytes of every part of a file, to write it again
    /// with one thing changed.
    fn rewritten(from: &Path, to: &Path, change: impl Fn(&str, Vec<u8>) -> Option<Vec<u8>>) {
        let mut zip = ZipArchive::new(File::open(from).unwrap(/* t */)).unwrap(/* t */);
        let file = File::create(to).unwrap(/* t */);
        let mut out = ZipWriter::new(&file);
        for i in 0..zip.len() {
            let mut part = zip.by_index(i).unwrap(/* t */);
            let name = part.name().unwrap(/* t */).to_string();
            let mut bytes = Vec::new();
            part.read_to_end(&mut bytes).unwrap(/* t */);
            if let Some(bytes) = change(&name, bytes) {
                out.start_file(name, SimpleFileOptions::default()).unwrap(/* t */);
                out.write_all(&bytes).unwrap(/* t */);
            }
        }
        out.finish().unwrap(/* t */);
    }

    #[test]
    fn the_whole_memory_goes_to_a_new_root_and_no_secret_goes_with_it() {
        let (a, old) = root();
        old.put_note(&note(1, "uno"), "user").unwrap(/* t */);
        // a second memory, and the things of this computer
        let work = a.path().join("cells").join("work.sqlite");
        let work = Cell::create_unjudged(&work, "work", "user").unwrap(/* t */);
        work.put_note(&note(2, "due"), "user").unwrap(/* t */);
        fs::write(a.path().join("device.key"), [7_u8; 32]).unwrap(/* t */);
        fs::write(a.path().join("config.json"), "{}").unwrap(/* t */);
        let file = a.path().join("out.engramma");
        let out = exported(a.path(), &old, &file);
        assert_eq!(out.cells.iter().map(|c| c.count).sum::<u64>(), 2);

        let zip = ZipArchive::new(File::open(&file).unwrap(/* t */)).unwrap(/* t */);
        let mut names: Vec<_> = zip
            .file_names()
            .map(|name| name.unwrap(/* t */).into_owned())
            .collect();
        names.sort_unstable();
        assert_eq!(
            names,
            ["cells/default.sqlite", "cells/work.sqlite", MANIFEST],
            "the memories and the list, and nothing else of the root"
        );

        let (b, new) = root();
        let open = opener(b.path(), &new);
        let import = inspect(b.path(), &file, "default", &open).unwrap(/* t */);
        assert!(import.ready());
        assert!(new.untouched().unwrap(/* t */), "looking touches nothing");
        assert_eq!(import.apply(b.path(), &open).unwrap(/* t */).len(), 2);
        assert_eq!(
            new.state_digest().unwrap(/* t */),
            old.state_digest().unwrap(/* t */)
        );
        let moved = open("work").unwrap(/* t */).unwrap(/* t */);
        assert_eq!(moved.living_count().unwrap(/* t */), 1);

        // once more: everything is there already, and there is nothing to do
        let again = inspect(b.path(), &file, "default", &open).unwrap(/* t */);
        assert!(!again.ready());
        assert!(again.cells.iter().all(|(_, place)| *place == Place::Same));
        // nothing of the two is left on the desk
        drop((out, import, again));
        for dir in [a.path(), b.path()] {
            assert_eq!(fs::read_dir(dir.join(DESK)).unwrap(/* t */).count(), 0);
        }
    }

    #[test]
    fn the_originals_travel_and_the_ones_that_are_not_here_are_counted() {
        let (a, old) = root();
        let docs = a.path().join("cells").join("docs.sqlite");
        let docs = Cell::create_documents(&docs, "docs", "user").unwrap(/* t */);
        let original = a.path().join("contratto.txt");
        fs::write(&original, "Trenta giorni di preavviso").unwrap(/* t */);
        let blob = blobs::put_blob(a.path(), &original).unwrap(/* t */);
        for (n, hash) in [(1, blob.hash.clone()), (2, "0".repeat(64))] {
            let mut document = note(n, "contratto");
            document.note_type = engramma_core::NoteType::Document;
            document.extensions = vec![(
                "x-blob".into(),
                engramma_core::format::yaml::YamlValue::Str(hash),
            )];
            docs.put_note(&document, "user").unwrap(/* t */);
        }
        let file = a.path().join("out.engramma");
        let out = exported(a.path(), &old, &file);
        assert_eq!(out.missing_originals, 1);

        let (b, new) = root();
        let open = opener(b.path(), &new);
        let import = inspect(b.path(), &file, "default", &open).unwrap(/* t */);
        import.apply(b.path(), &open).unwrap(/* t */);
        assert_eq!(
            fs::read(blobs::blob_path(b.path(), &blob.hash)).unwrap(/* t */),
            fs::read(&original).unwrap(/* t */)
        );
    }

    #[test]
    fn one_memory_that_is_not_empty_stops_them_all() {
        let (a, old) = root();
        old.put_note(&note(1, "uno"), "user").unwrap(/* t */);
        let work = a.path().join("cells").join("work.sqlite");
        let work = Cell::create_unjudged(&work, "work", "user").unwrap(/* t */);
        work.put_note(&note(2, "due"), "user").unwrap(/* t */);
        let file = a.path().join("out.engramma");
        exported(a.path(), &old, &file);

        let (b, new) = root();
        let open = opener(b.path(), &new);
        let import = inspect(b.path(), &file, "default", &open).unwrap(/* t */);
        // ready — and then somebody writes in the second one
        assert!(import.ready());
        let here = b.path().join("cells").join("work.sqlite");
        let here = Cell::create_unjudged(&here, "work", "user").unwrap(/* t */);
        here.put_note(&note(3, "tre"), "user").unwrap(/* t */);
        assert!(import.apply(b.path(), &open).is_err());
        assert!(new.untouched().unwrap(/* t */), "the first did not move");
        assert_eq!(here.living_count().unwrap(/* t */), 1);
        let again = inspect(b.path(), &file, "default", &open).unwrap(/* t */);
        assert!(!again.ready());
    }

    #[test]
    fn a_file_that_is_not_whole_or_not_ours_is_refused() {
        let (a, old) = root();
        old.put_note(&note(1, "uno"), "user").unwrap(/* t */);
        let file = a.path().join("out.engramma");
        exported(a.path(), &old, &file);
        let (b, new) = root();
        let open = opener(b.path(), &new);
        let said = |path: &Path| match inspect(b.path(), path, "default", &open) {
            Ok(_) => panic!("{} was taken", path.display()),
            Err(e) => e.message,
        };
        let changed = b.path().join("changed");

        fs::write(&changed, b"not a zip").unwrap(/* t */);
        assert!(said(&changed).contains("cannot be read"));
        // one byte of the memory
        rewritten(&file, &changed, |name, mut bytes| {
            if name.starts_with("cells/") {
                let middle = bytes.len() / 2;
                bytes[middle] ^= 1;
            }
            Some(bytes)
        });
        assert!(said(&changed).contains("a part is damaged"));
        rewritten(&file, &changed, |name, bytes| {
            (!name.starts_with("cells/")).then_some(bytes)
        });
        assert!(said(&changed).contains("a part is missing"));
        // the list, written by somebody else
        let edited = |from: &str, to: &str| {
            rewritten(&file, &changed, |name, bytes| {
                Some(if name == MANIFEST {
                    String::from_utf8(bytes).unwrap(/* t */).replace(from, to).into_bytes()
                } else {
                    bytes
                })
            });
            said(&changed)
        };
        assert!(edited("\"version\":1", "\"version\":2").contains("newer Engramma"));
        assert!(
            edited(
                "\"files\":{",
                "\"files\":{\"../x\":{\"bytes\":0,\"blake3\":\"\"},"
            )
            .contains("does not belong")
        );
        assert!(new.untouched().unwrap(/* t */));
        // a memory the engine would trust too much: statements of its own, a
        // snapshot that is a file of somebody else, the grants of a computer
        let trap = b.path().join("trap.sqlite");
        for (statements, word) in [
            (
                "CREATE TRIGGER g AFTER INSERT ON tags BEGIN DELETE FROM notes; END;",
                "statements of its own",
            ),
            (
                "INSERT INTO snapshots (seq, head_hash, state_digest, file, redacted_by, created_at)
                 VALUES (1, '', '', '../../other.sqlite', '[]', '');",
                "a file that is not its own",
            ),
            (
                "INSERT INTO snapshots (seq, head_hash, state_digest, file, redacted_by, created_at)
                 VALUES (1, '', '', '../default-snap-1.sqlite', '[]', '');",
                "a file that is not its own",
            ),
            (
                "INSERT INTO meta (key, value) VALUES ('grants_set', 'x');",
                "the permissions",
            ),
        ] {
            rewritten(&file, &changed, |name, bytes| {
                if name != "cells/default.sqlite" {
                    return Some(bytes);
                }
                fs::write(&trap, bytes).unwrap(/* t */);
                let conn = rusqlite::Connection::open(&trap).unwrap(/* t */);
                conn.execute_batch(statements).unwrap(/* t */);
                conn.close().unwrap(/* t */);
                Some(fs::read(&trap).unwrap(/* t */))
            });
            // the list follows the changed part, as who forges a file would do
            let bytes = fs::read(&trap).unwrap(/* t */);
            let signed = b.path().join("signed");
            rewritten(&changed, &signed, |name, part| {
                if name != MANIFEST {
                    return Some(part);
                }
                let mut list: Manifest = serde_json::from_slice(&part).unwrap(/* t */);
                list.files.insert(
                    "cells/default.sqlite".into(),
                    Entry {
                        bytes: bytes.len() as u64,
                        blake3: blake3::hash(&bytes).to_hex().to_string(),
                    },
                );
                Some(serde_json::to_vec(&list).unwrap(/* t */))
            });
            let words = said(&signed);
            assert!(words.contains(word), "{words}");
        }
        assert!(new.untouched().unwrap(/* t */));
    }
}
