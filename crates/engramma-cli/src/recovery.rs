// SPDX-License-Identifier: Apache-2.0
//! Offline recovery from a trusted, stopped backup. Never run the original
//! configuration. Publish only after closing the staged SQLite connections.
pub mod migration;
pub mod upgrade;
use crate::{Cli, grantscli, output::CliError};
use engramma_core::{ActBody, blobs};
use engramma_sync::device::DeviceKey;
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

fn file(p: &Path) -> Result<(), CliError> {
    if !p.symlink_metadata()?.is_file() {
        return Err(CliError::usage(format!(
            "expected a regular file: {}",
            p.display()
        )));
    }
    Ok(())
}

// A stopped cell can retain its shared index after a complete checkpoint.
// No WAL frames exist. Preserve both files in the manifest and backup, but
// open only a verified copy of the main database in a fresh directory.
fn empty_cell_wal(p: &Path) -> bool {
    if p.extension().is_none_or(|e| e != "sqlite") {
        return false;
    }
    let regular = |ext: &str, len| {
        p.with_extension(ext)
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && m.len() == len)
    };
    regular("sqlite-wal", 0)
        && regular("sqlite-shm", 32768)
        && p.with_extension("sqlite-journal")
            .symlink_metadata()
            .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
}

fn cold_cell(p: &Path, allow_empty: bool) -> Result<(), CliError> {
    if allow_empty && empty_cell_wal(p) {
        file(p)
    } else {
        cold(p)
    }
}

fn cold(p: &Path) -> Result<(), CliError> {
    file(p)?;
    for suffix in ["-wal", "-journal", "-shm"] {
        let mut name = p.as_os_str().to_os_string();
        name.push(suffix);
        match fs::symlink_metadata(name) {
            Ok(_) => {
                return Err(CliError::usage(format!(
                    "close the archive and use a clean, checkpointed copy of {}",
                    p.display()
                )));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

#[derive(Default)]
struct Review {
    agents: Vec<String>,
    reads: Vec<(String, String, String)>,
    stamp: String,
}

impl Review {
    // Offer only permanent reads held by local agents at backup time.
    // These are hints, never a claim about intervening revocations.
    fn offer(&self, dest: &Path) -> Result<(), CliError> {
        use std::io::IsTerminal;
        if self.reads.is_empty()
            || !std::io::stdin().is_terminal()
            || !std::io::stderr().is_terminal()
        {
            return Ok(());
        }
        let items: Vec<_> = self
            .reads
            .iter()
            .map(|(agent, cell, id)| crate::ui::Choice {
                label: format!("{agent} → {cell}"),
                hint: Some(format!("{} · including future content", id)),
                picked: false,
            })
            .collect();
        let Some(selected) = crate::ui::multiselect(
            "Backup may predate revocations. Grant read access until revoked? Enter skips.",
            &items,
        )?
        else {
            return Ok(());
        };
        if selected.is_empty() {
            return Ok(());
        }
        let key = DeviceKey::load_or_create(dest).map_err(|e| CliError::internal(e.to_string()))?;
        let grants = grantscli::open_root_grants(dest, &key)?;
        let mut reg = grants
            .registry
            .lock()
            .map_err(|_| CliError::internal("registry locked"))?;
        let mut changes = Vec::new();
        for index in selected {
            let (label, cell, id) = &self.reads[index];
            if !reg
                .has_local_actor(&format!("mcp:{label}"))
                .map_err(CliError::from_registry)?
            {
                return Err(CliError::usage("identity changed"));
            }
            changes.push(ActBody::Concedi {
                subject: id.clone(),
                cell: Some(cell.clone()),
                actions: vec![engramma_core::grants::Action::Leggi],
                until_ms: None,
                seen: vec![],
                answers: None,
                note: "owner reviewed after recovery".into(),
            });
        }
        reg.append_batch(Some(&self.stamp), changes, grants.signer.as_ref())
            .map_err(CliError::from_registry)?;
        println!(
            "Read choices saved. No clients connected. Use connect or agent-key to provision new credentials."
        );
        Ok(())
    }
}

fn isolate(
    dir: &Path,
    cells: &[String],
    folder: &Path,
    originals: &Path,
) -> Result<Review, CliError> {
    let key = DeviceKey::load_or_create(dir).map_err(|e| CliError::internal(e.to_string()))?;
    let grants = grantscli::open_root_grants(dir, &key)?;
    let mut reg = grants
        .registry
        .lock()
        .map_err(|_| CliError::internal("registry locked"))?;
    reg.verify_chain().map_err(CliError::from_registry)?;
    let set = reg.set().map_err(CliError::from_registry)?;
    let wall = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    if set.last_ms.is_some_and(|time| time > wall) {
        return Err(CliError::usage(
            "backup is ahead of the local clock; check the clock before recovery",
        ));
    }
    let mut review = Review::default();
    let now = wall;
    let tools = reg.tools().map_err(CliError::from_registry)?;
    for b in &set.bindings {
        if set.tool_of(&b.actor, u64::MAX) != Some(b) {
            continue;
        }
        review.agents.push(b.actor.clone());
        if !tools.iter().any(|t| {
            t.id == b.tool && t.client.is_none() && matches!(t.source.as_str(), "manual" | "stdio")
        }) {
            continue;
        }
        for cell in cells {
            use engramma_core::grants::Action;
            if set.permits(&b.actor, cell, Action::Leggi, now)
                && set.grants.iter().any(|g| {
                    g.subject.wire() == b.tool
                        && !g.local_mode().is_some_and(|mode| mode.ends_with("once"))
                        && g.segments.iter().any(|t| {
                            t.start <= now
                                && t.end.is_none()
                                && t.scope.covers(cell)
                                && t.actions.contains(&Action::Leggi)
                        })
                })
            {
                review
                    .reads
                    .push((b.label.clone(), cell.clone(), b.tool.clone()));
            }
        }
    }
    let subjects: BTreeSet<_> = set.grants.iter().map(|g| g.subject.wire()).collect();
    let note = "offline recovery".to_string();
    let mut changes: Vec<_> = subjects
        .into_iter()
        .map(|subject| ActBody::Revoca {
            subject,
            cell: None,
            grant: None,
            note: note.clone(),
        })
        .collect();
    changes.extend(
        set.asks
            .iter()
            .filter(|q| q.closed.is_none())
            .map(|q| ActBody::Nega {
                grant: q.id.clone(),
                note: note.clone(),
            }),
    );
    reg.append_batch(None, changes, grants.signer.as_ref())
        .map_err(CliError::from_registry)?;
    reg.verify_chain().map_err(CliError::from_registry)?;
    let after = reg.set().map_err(CliError::from_registry)?;
    if after.grants.iter().any(|g| {
        g.segments.iter().any(|s| {
            s.end
                .is_none_or(|end| end > after.last_ms.unwrap_or_default())
        })
    }) || after.asks.iter().any(|q| q.closed.is_none())
    {
        return Err(CliError::internal("cannot suspend all permissions"));
    }
    review.stamp = reg.fingerprint().map_err(CliError::from_registry)?;
    drop(reg);
    grants.handle.mark_dirty();
    fs::create_dir(dir.join("cells"))?;
    fs::create_dir(dir.join("blobs"))?;
    for name in cells {
        let rel = PathBuf::from("cells").join(format!("{name}.sqlite"));
        let target = dir.join(&rel);
        let origin = folder.join(format!("{name}.sqlite"));
        cold_cell(&origin, folder.ends_with("saved-cells"))?;
        migration::copy_checked(&origin, &target)?;
        cold_cell(&origin, folder.ends_with("saved-cells"))?;
        migration::integrity(&target)?;
        let cell = grants.open_cell(dir, &target)?;
        for hash in cell.referenced_blob_hashes()? {
            if !blobs::is_valid_hash(&hash) || !originals.symlink_metadata()?.is_dir() {
                return Err(CliError::usage("invalid blob store"));
            }
            let origin = originals.join(&hash);
            let dest = blobs::blob_path(dir, &hash);
            if !dest.try_exists()? {
                file(&origin)?;
                fs::copy(origin, &dest)?;
                if blobs::hash_file(&dest)
                    .map_err(|e| CliError::internal(e.to_string()))?
                    .0
                    != hash
                {
                    return Err(CliError::usage("damaged original"));
                }
            }
        }
        if !cell.verify()?.ok() {
            return Err(CliError::usage(format!("verification failed for {name}")));
        }
    }
    Ok(review)
}

fn inspect(src: &Path, prefix: &str, allow_empty: bool) -> Result<Vec<String>, CliError> {
    let db = src.join(format!("{prefix}grants.db"));
    cold(&db)?;
    let folder = src.join(format!("{prefix}cells"));
    if !folder.symlink_metadata()?.is_dir() {
        return Err(CliError::usage("invalid cells directory"));
    }
    let mut cells = Vec::new();
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.extension().is_none_or(|e| e != "sqlite") {
            continue;
        }
        let name = path
            .file_stem()
            .and_then(|n| n.to_str())
            .filter(|n| engramma_core::grants::is_cell_name(n))
            .ok_or_else(|| CliError::usage("invalid cell name"))?;
        cold_cell(&path, allow_empty)?;
        cells.push(name.to_string());
    }
    cells.sort();
    if cells.is_empty() {
        return Err(CliError::usage("no cells to recover"));
    }
    Ok(cells)
}

fn restore(src: &Path, prefix: &str, dir: &Path, cells: &[String]) -> Result<Review, CliError> {
    let db = src.join(format!("{prefix}grants.db"));
    let target = dir.join("grants.db");
    migration::copy_checked(&db, &target)?;
    cold(&db)?;
    migration::upgrade_copy(&target)?;
    isolate(
        dir,
        cells,
        &src.join(format!("{prefix}cells")),
        &src.join(format!("{prefix}blobs")),
    )
}

pub fn run(cli: &Cli, backup: &Path, apply: bool) -> Result<(), CliError> {
    let dest = cli
        .root
        .as_ref()
        .ok_or_else(|| CliError::usage("choose a new destination with --root"))?;
    let src = backup.canonicalize()?;
    let parent = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .canonicalize()?;
    let dest = parent.join(
        dest.file_name()
            .ok_or_else(|| CliError::usage("choose a new directory"))?,
    );
    if dest.starts_with(&src) || dest.try_exists()? || dest.is_symlink() {
        return Err(CliError::usage(
            "choose a new destination outside the backup",
        ));
    }
    let prefix = migration::backup_prefix(&src)?;
    let cells = inspect(&src, prefix, !prefix.is_empty())?;
    let mut review = Review::default();
    if apply {
        let stage = tempfile::Builder::new()
            .prefix(".recover-")
            .tempdir_in(&parent)?;
        // WINDOWS-ACL: inherits the folder's access list; stage 2 sets an explicit one.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(stage.path(), fs::Permissions::from_mode(0o700))?;
        }
        review = restore(&src, prefix, stage.path(), &cells)?;
        if dest.try_exists()? || dest.is_symlink() {
            return Err(CliError::usage("destination already exists"));
        }
        fs::rename(stage.path(), &dest)?;
        let _ = stage.keep();
    }
    if cli.json {
        crate::print_json(
            &serde_json::json!({"root":dest,"cells":cells,"restored":apply,"access":"suspended","previous_agents":review.agents}),
        );
    } else {
        println!(
            "{} → {}\nCells: {}\nLocal data only. Access suspended. No connections, tokens, folders, services or remote settings copied.",
            src.display(),
            dest.display(),
            cells.join(", ")
        );
        if apply {
            println!(
                "Ready offline. Previous agents: {}. Review permissions when ready in the app (Permissions → Tools). Configure a new launch key for each approved agent.",
                review.agents.join(", ")
            );
            review.offer(&dest)?;
        } else {
            println!(
                "Nothing written. Close all writers and repeat with --apply to verify and restore."
            );
        }
    }
    Ok(())
}
