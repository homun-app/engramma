// SPDX-License-Identifier: Apache-2.0

//! Stage an inert identity before writing the entry. Only activate a
//! successful connection, without restoring revoked rights on reconnect.

use std::collections::BTreeMap;
use std::path::Path;

use engramma_core::grants::{ActBody, Action, Subject};
use engramma_core::{GrantRegistry, Set};

use crate::grantscli::RootGrants;
use crate::output::CliError;

use super::entry::Wanted;

/// What an actor holds on each cell, as the judge answers now.
pub type Holds = BTreeMap<String, Vec<&'static str>>;

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// The actions a tool may hold, by their English names.
pub const AGENT_ACTIONS: [Action; 11] = [
    Action::Leggi,
    Action::Proponi,
    Action::Scrivi,
    Action::Cancella,
    Action::Aggiungi,
    Action::Aggiorna,
    Action::Importapdf,
    Action::Leggiuna,
    Action::Cestina,
    Action::Creacella,
    Action::Importadocumenti,
];

/// What `actor` holds on `cells`. For an entry that `follows` the grants,
/// also on every other cell a grant names (`*`: a grant on all of them):
/// it serves those too, and the words must not hide them.
pub fn holds(set: &Set, actor: &str, cells: &[String], follows: bool) -> Holds {
    // the instant of the judge: never before the last act, or a clock left
    // behind would hide what the server already allows
    let now = now_ms().max(set.last_ms.unwrap_or_default());
    let given = follows
        .then(|| set.tool_of(actor, now))
        .flatten()
        .and_then(|b| Subject::parse(&b.tool))
        .map(|who| set.in_force_at(&who, None, now))
        .unwrap_or_default()
        .into_iter()
        .map(|g| g.cell.clone().unwrap_or_else(|| "*".to_string()));
    let mut cells: Vec<String> = cells.iter().cloned().chain(given).collect();
    cells.sort();
    cells.dedup();
    cells
        .iter()
        .map(|cell| {
            let actions: Vec<&'static str> = AGENT_ACTIONS
                .iter()
                .filter(|a| set.permits(actor, cell, **a, now))
                .map(|a| a.english())
                .collect();
            (cell.clone(), actions)
        })
        .collect()
}

/// The cells `actor` may use beyond `cells`: what an entry that did not
/// follow the grants starts to serve when it is replaced by one that does.
pub fn beyond(set: &Set, actor: &str, cells: &[String]) -> Vec<String> {
    holds(set, actor, &[], true)
        .into_iter()
        .filter(|(cell, actions)| {
            !cells.contains(cell) && actions.iter().any(|a| *a != Action::Creacella.english())
        })
        .map(|(cell, _)| cell)
        .collect()
}

/// The registry of a root, read: `None` when the root has none yet (no
/// registry is born from a look).
fn registry_of(root: &Path) -> Result<Option<GrantRegistry>, CliError> {
    if !root.join("grants.db").exists() {
        return Ok(None);
    }
    GrantRegistry::open(root)
        .map(Some)
        .map_err(CliError::from_registry)
}

/// What a tool holds, for the words: `None` when there is no registry to
/// ask.
pub fn read_holds(
    root: &Path,
    actor: &str,
    cells: &[String],
    follows: bool,
) -> Result<Option<Holds>, CliError> {
    let Some(registry) = registry_of(root)? else {
        return Ok(None);
    };
    let set = registry.set().map_err(CliError::from_registry)?;
    Ok(Some(holds(&set, actor, cells, follows)))
}

/// [`beyond`] on the registry of a root; nothing when there is none.
pub fn read_beyond(root: &Path, actor: &str, cells: &[String]) -> Result<Vec<String>, CliError> {
    let Some(registry) = registry_of(root)? else {
        return Ok(Vec::new());
    };
    let set = registry.set().map_err(CliError::from_registry)?;
    Ok(beyond(&set, actor, cells))
}

/// A client linked, with what its tool holds now.
#[derive(Clone, Debug)]
pub struct Identity {
    /// `mcp:<id>`.
    pub actor: String,
    pub holds: Holds,
    /// The cells the tool ASKED for, in the preset «gestisci i permessi»:
    /// nothing is granted until a person answers.
    pub asked: Vec<String>,
}

/// What a tool holds, for the words: `read, propose`; `read, propose on
/// default; write on lavoro` when the cells differ; `holds nothing`.
pub fn summary(holds: &Holds) -> String {
    let mut words: Vec<String> = Vec::new();
    for (cell, actions) in holds {
        if actions.is_empty() {
            continue;
        }
        let actions = actions.join(", ");
        if holds.len() == 1 {
            words.push(actions);
        } else {
            words.push(format!("{actions} on {cell}"));
        }
    }
    if words.is_empty() {
        "holds nothing".to_string()
    } else {
        words.join("; ")
    }
}

pub struct Pending {
    actor: String,
    stamp: String,
    changes: Vec<ActBody>,
    cells: Vec<String>,
}

pub fn prepare(
    grants: &RootGrants,
    client: &str,
    wanted: &Wanted,
    previous: &[String],
    explicit: bool,
) -> Result<Pending, CliError> {
    let actor = format!("mcp:{client}");
    let mut reg = grants
        .registry
        .lock()
        .map_err(|_| CliError::internal("grants lock poisoned"))?;
    let before = reg.set().map_err(CliError::from_registry)?;
    if let Some(binding) = before.tool_of(&actor, u64::MAX)
        && !reg
            .tools()
            .map_err(CliError::from_registry)?
            .iter()
            .any(|t| t.id == binding.tool && t.client.is_none() && t.source == "stdio")
    {
        return Err(CliError::usage("identity belongs to a different client"));
    }
    let fresh = before.tool_of(&actor, u64::MAX).is_none();
    // A client CLI can start stdio before returning an error. Reserve its
    // label without permissions so that first start cannot bootstrap access.
    let key = reg
        .link_tool(client, "stdio", None, None, grants.signer.as_ref())
        .map_err(CliError::from_registry)?;
    let stamp = reg.fingerprint().map_err(CliError::from_registry)?;
    let set = reg.set().map_err(CliError::from_registry)?;
    let now = now_ms().max(set.last_ms.unwrap_or_default());
    let subject = Subject::parse(&key.id).ok_or_else(|| CliError::internal("invalid tool"))?;
    let mut changes = Vec::new();
    let cells = wanted.all_cells();
    let note = format!("engramma connect --client {client}");
    let write = wanted.write_cells();
    if set
        .tool_of(&actor, u64::MAX)
        .is_none_or(|binding| binding.tool != key.id)
    {
        return Err(CliError::usage("identity changed, review permissions"));
    }
    if fresh
        && !reg
            .acts()
            .map_err(CliError::from_registry)?
            .iter()
            .any(|a| {
                a.body.subject() == Some(key.id.as_str())
                    && !matches!(a.body, ActBody::Collega { .. })
            })
    {
        for cell in &cells {
            let mut actions = vec![Action::Leggi];
            if write.contains(cell) {
                actions.push(Action::Proponi);
            }
            changes.push(if explicit && set.is_libero_at(now) {
                ActBody::Concedi {
                    subject: key.id.clone(),
                    cell: Some(cell.clone()),
                    actions,
                    until_ms: None,
                    seen: vec![],
                    answers: None,
                    note: note.clone(),
                }
            } else {
                ActBody::Richiedi {
                    subject: key.id.clone(),
                    cell: cell.clone(),
                    actions,
                    until_ms: None,
                    note: note.clone(),
                }
            });
        }
    } else {
        for cell in previous {
            let held = |action| set.permits(&actor, cell, action, now);
            if !cells.contains(cell) && AGENT_ACTIONS.iter().any(|a| held(*a)) {
                changes.push(ActBody::Revoca {
                    subject: key.id.clone(),
                    cell: Some(cell.clone()),
                    grant: None,
                    note: note.clone(),
                });
            } else if cells.contains(cell) && !write.contains(cell) && held(Action::Proponi) {
                for grant in set.in_force_at(&subject, Some(cell), now) {
                    let Some(actions) = grant.actions_at(now, Some(cell)) else {
                        continue;
                    };
                    if !actions.contains(&Action::Proponi) {
                        continue;
                    }
                    let keep: Vec<_> = actions
                        .iter()
                        .copied()
                        .filter(|a| *a != Action::Proponi)
                        .collect();
                    let id = Some(grant.id.clone());
                    changes.push(if keep.is_empty() {
                        ActBody::Revoca {
                            subject: key.id.clone(),
                            cell: Some(cell.clone()),
                            grant: id,
                            note: note.clone(),
                        }
                    } else {
                        ActBody::Restringi {
                            subject: key.id.clone(),
                            cell: Some(cell.clone()),
                            grant: id,
                            actions: keep,
                            until_ms: None,
                            note: note.clone(),
                        }
                    });
                }
            }
        }
        for ask in &set.asks {
            if ask.subject == subject
                && ask.closed.is_none()
                && previous.contains(&ask.cell)
                && (!cells.contains(&ask.cell)
                    || (!write.contains(&ask.cell) && ask.actions.contains(&Action::Proponi)))
            {
                changes.push(ActBody::Nega {
                    grant: ask.id.clone(),
                    note: note.clone(),
                });
            }
        }
    }
    Ok(Pending {
        actor,
        stamp,
        changes,
        cells,
    })
}

impl Pending {
    /// The same without what it would give, for an entry that was written
    /// and could not be read back: what it takes away stays, and so does
    /// what it asks, which a person answers. Back too, cell by cell, what
    /// was held.
    pub fn without_giving(mut self) -> (Self, Vec<(String, Vec<Action>)>) {
        let mut held = Vec::new();
        self.changes.retain(|act| match act {
            ActBody::Concedi {
                cell: Some(cell),
                actions,
                ..
            } => {
                held.push((cell.clone(), actions.clone()));
                false
            }
            ActBody::Concedi { .. } => false,
            _ => true,
        });
        (self, held)
    }

    pub fn finish(self, grants: &RootGrants) -> Result<Identity, CliError> {
        let mut reg = grants
            .registry
            .lock()
            .map_err(|_| CliError::internal("grants lock poisoned"))?;
        let acts = reg
            .append_batch(Some(&self.stamp), self.changes, grants.signer.as_ref())
            .map_err(CliError::from_registry)?;
        grants.handle.mark_dirty();
        let asked = acts
            .into_iter()
            .filter_map(|a| match a.body {
                ActBody::Richiedi { cell, .. } => Some(cell),
                _ => None,
            })
            .collect();
        let set = reg.set().map_err(CliError::from_registry)?;
        Ok(Identity {
            holds: holds(&set, &self.actor, &self.cells, true),
            actor: self.actor,
            asked,
        })
    }
}

/// What a revocation did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Revoked {
    /// There was nothing to revoke.
    Nothing,
    /// The tool's concessions are without effect, its open requests closed.
    Yes,
}

/// Revoke everything the client's tool holds, on every cell.
pub fn revoke(grants: &RootGrants, client: &str) -> Result<Revoked, CliError> {
    revoke_reviewed(grants, client, None)
}

pub(super) fn revoke_reviewed(
    grants: &RootGrants,
    client: &str,
    stamp: Option<&str>,
) -> Result<Revoked, CliError> {
    let actor = format!("{}{client}", engramma_core::grants::MCP_PREFIX);
    let mut reg = grants
        .registry
        .lock()
        .map_err(|_| CliError::internal("grants lock poisoned"))?;
    let set = reg.set().map_err(CliError::from_registry)?;
    let now = now_ms().max(set.last_ms.unwrap_or_default());
    let Some(binding) = set.tool_of(&actor, set.last_ms.unwrap_or(u64::MAX)) else {
        return Ok(Revoked::Nothing);
    };
    let Some(subject) = Subject::parse(&binding.tool) else {
        return Ok(Revoked::Nothing);
    };
    let holds = !set.in_force_at(&subject, None, now).is_empty();
    let asks: Vec<String> = set
        .asks
        .iter()
        .filter(|q| q.closed.is_none() && q.subject == subject)
        .map(|q| q.id.clone())
        .collect();
    let had_access = holds || !asks.is_empty();
    let note = format!("disconnected: `engramma disconnect {client}`");
    let mut changes = vec![ActBody::Revoca {
        subject: binding.tool.clone(),
        cell: None,
        grant: None,
        note: note.clone(),
    }];
    for id in asks {
        changes.push(ActBody::Nega {
            grant: id,
            note: note.clone(),
        });
    }
    reg.append_batch(stamp, changes, grants.signer.as_ref())
        .map_err(CliError::from_registry)?;
    drop(reg);
    grants.handle.mark_dirty();
    Ok(if had_access {
        Revoked::Yes
    } else {
        Revoked::Nothing
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use engramma_sync::{arrival::DeviceSigner, device::DeviceKey};

    /// The act was written a day ahead of this clock: the server allows it
    /// already, and the words of `connect` must say so.
    #[test]
    fn a_clock_left_behind_hides_no_permission() {
        let root = tempfile::Builder::new().prefix("engramma-test-").tempdir().unwrap(/* t */);
        let signer = DeviceSigner::new(&DeviceKey::from_seed([7; 32]));
        let mut reg =
            GrantRegistry::open_with_clock(root.path(), || now_ms() + 86_400_000).unwrap(/* t */);
        let tool = reg
            .link_tool("cursor", "stdio", None, None, &signer)
            .unwrap(/* t */);
        reg.append(
            ActBody::Concedi {
                subject: tool.id,
                cell: Some("lavoro".into()),
                actions: vec![Action::Leggi],
                until_ms: None,
                seen: vec![],
                answers: None,
                note: String::new(),
            },
            &signer,
        )
        .unwrap(/* t */);
        let set = reg.set().unwrap(/* t */);
        assert_eq!(
            beyond(&set, "mcp:cursor", &["default".into()]),
            vec!["lavoro".to_string()]
        );
        assert_eq!(holds(&set, "mcp:cursor", &[], true)["lavoro"], ["read"]);
    }
}
