// SPDX-License-Identifier: Apache-2.0

//! v0.7.0.1: the identity `connect` gives a client. Every client is a tool
//! (`mcp:<id>`, the `--actor` of its entry) linked with the initial set the
//! server would write at its first start — `read` on the cells, `propose`
//! where it may propose, never `write` — by the same function, so the two
//! roads cannot drift. `disconnect` revokes what the tool holds.
//!
//! When connect links: when the tool is not linked, or when it holds
//! nothing (it was disconnected). A tool that holds something is the
//! person's business — what they changed with `engramma grants` stays.

use std::collections::BTreeMap;
use std::path::Path;

use engramma_core::grants::{ActBody, Action, Subject};
use engramma_core::{GrantRegistry, GrantsError, Set};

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

/// The four actions a tool may hold, by their English names.
pub const AGENT_ACTIONS: [Action; 4] = [
    Action::Leggi,
    Action::Proponi,
    Action::Scrivi,
    Action::Cancella,
];

/// What `actor` holds on `cells`.
pub fn holds(set: &Set, actor: &str, cells: &[String]) -> Holds {
    let now = now_ms();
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
pub fn read_holds(root: &Path, actor: &str, cells: &[String]) -> Result<Option<Holds>, CliError> {
    let Some(registry) = registry_of(root)? else {
        return Ok(None);
    };
    let set = registry.set().map_err(CliError::from_registry)?;
    Ok(Some(holds(&set, actor, cells)))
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

/// Make sure the client's tool is linked with the initial set, and say
/// what it holds now.
pub fn ensure(grants: &RootGrants, client: &str, wanted: &Wanted) -> Result<Identity, CliError> {
    let actor = format!("{}{client}", engramma_core::grants::MCP_PREFIX);
    let nothing = {
        let reg = grants
            .registry
            .lock()
            .map_err(|_| CliError::internal("grants lock poisoned"))?;
        let set = reg.set().map_err(CliError::from_registry)?;
        let now = now_ms();
        match set.tool_of(&actor, set.last_ms.unwrap_or(u64::MAX)) {
            None => true,
            Some(binding) => {
                let subject = Subject::parse(&binding.tool);
                subject.is_none_or(|s| set.in_force_at(&s, None, now).is_empty())
            }
        }
    };
    let mut asked_cells = Vec::new();
    if nothing {
        let note = format!("linked by `engramma connect`: the initial set (`--actor {client}`)");
        let asked = format!(
            "asked by `engramma connect` (`--actor {client}`): the preset grants nothing \
             implicitly"
        );
        let mut reg = grants
            .registry
            .lock()
            .map_err(|_| CliError::internal("grants lock poisoned"))?;
        let linked = engramma_mcp::grants::link_stdio_tool(
            &mut reg,
            grants.signer.as_ref(),
            client,
            &wanted.cells,
            &wanted.write_cells(),
            &note,
            &asked,
        );
        drop(reg);
        match linked {
            Ok(linked) => {
                // the cells that got a request, not a concession
                asked_cells = linked
                    .acts
                    .iter()
                    .filter_map(|a| match &a.body {
                        ActBody::Richiedi { cell, .. } => Some(cell.clone()),
                        _ => None,
                    })
                    .collect();
                grants.handle.mark_dirty();
            }
            // the registry's own refusals are usage errors; the rest internal
            Err(e) => {
                return Err(match e.downcast::<GrantsError>() {
                    Ok(g) => CliError::from_registry(g),
                    Err(e) => CliError::internal(e.to_string()),
                });
            }
        }
    }
    let set = grants
        .registry
        .lock()
        .map_err(|_| CliError::internal("grants lock poisoned"))?
        .set()
        .map_err(CliError::from_registry)?;
    Ok(Identity {
        actor: actor.clone(),
        holds: holds(&set, &actor, &wanted.cells),
        asked: asked_cells,
    })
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
    let actor = format!("{}{client}", engramma_core::grants::MCP_PREFIX);
    let mut reg = grants
        .registry
        .lock()
        .map_err(|_| CliError::internal("grants lock poisoned"))?;
    let set = reg.set().map_err(CliError::from_registry)?;
    let now = now_ms();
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
    if !holds && asks.is_empty() {
        return Ok(Revoked::Nothing);
    }
    let note = format!("disconnected: `engramma disconnect {client}`");
    if holds {
        reg.append(
            ActBody::Revoca {
                subject: binding.tool.clone(),
                cell: None,
                grant: None,
                note: note.clone(),
            },
            grants.signer.as_ref(),
        )
        .map_err(CliError::from_registry)?;
    }
    for id in asks {
        reg.append(
            ActBody::Nega {
                grant: id,
                note: note.clone(),
            },
            grants.signer.as_ref(),
        )
        .map_err(CliError::from_registry)?;
    }
    drop(reg);
    grants.handle.mark_dirty();
    Ok(Revoked::Yes)
}
