// SPDX-License-Identifier: Apache-2.0

//! v0.7.0: the OAuth grants of the v0.5–v0.6 era become TOOLS with their
//! concessions (DESIGN § 8.7, «La migrazione»). Nobody re-does a connection:
//! the token keeps working, the label stays the actor of the operations
//! (`mcp:<label>`), and what the grant allowed — its cells, the `propose`
//! scope, the ninety days — becomes a concession that says so. From then
//! on the concession is the authority: the grant's token opens the door of
//! the process, the concession says what is behind it.

use std::sync::Arc;

use engramma_core::cell::ops::Signer;
use engramma_core::grants::registry::Members;
use engramma_core::grants::{Act, ActBody, Action};
use engramma_core::{GrantRegistry, PolicyHandle, ToolKey};
use engramma_sync::arrival::DeviceSigner;
use engramma_sync::device::DeviceKey;

use crate::oauth::{Grant, OAuthStore, SCOPE_PROPOSE};

/// The grants of a root as the MCP holds them: the registry behind its
/// lock, the judge the cells ask, the device that signs.
#[derive(Clone)]
pub struct Grants {
    /// The registry.
    pub registry: Arc<std::sync::Mutex<GrantRegistry>>,
    /// The judge.
    pub handle: Arc<PolicyHandle>,
    /// This device.
    pub signer: Arc<DeviceSigner>,
}

impl Grants {
    /// Open the grants of a data-root — the registry, its era (the basic
    /// concession of «personale libero») when the root has none — and the
    /// judge.
    ///
    /// # Errors
    /// When the registry or the judge cannot be built, or the device key
    /// cannot be read.
    pub fn open(root: &std::path::Path) -> anyhow::Result<Self> {
        let key = DeviceKey::load_or_create(root).map_err(|e| anyhow::anyhow!("{e}"))?;
        let signer = Arc::new(DeviceSigner::new(&key));
        let mut registry = GrantRegistry::open(root).map_err(|e| anyhow::anyhow!("{e}"))?;
        if registry
            .era_ms()
            .map_err(|e| anyhow::anyhow!("{e}"))?
            .is_none()
        {
            registry
                .open_the_era(signer.as_ref())
                .map_err(|e| anyhow::anyhow!("{e}"))?;
        }
        let registry = Arc::new(std::sync::Mutex::new(registry));
        let handle = PolicyHandle::for_registry(Arc::clone(&registry))
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        Ok(Self {
            registry,
            handle,
            signer,
        })
    }

    /// Who may sign an act of this root: the device list, where there is
    /// one (`devices.db` — a root that never synced has no peer).
    ///
    /// # Errors
    /// When the device list cannot be opened.
    pub fn members(root: &std::path::Path) -> anyhow::Result<Box<dyn Members>> {
        if !root.join("devices.db").exists() {
            return Ok(Box::new(engramma_core::grants::registry::NoMembers));
        }
        let reg = engramma_sync::registry::DeviceRegistry::open(root)
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        Ok(Box::new(reg))
    }
}

/// A tool brought into the registry, with the concessions written for it.
#[derive(Debug, Clone)]
pub struct Linked {
    /// The tool.
    pub tool: ToolKey,
    /// The concessions (the acts).
    pub acts: Vec<Act>,
}

/// v0.7.0.1: the linking from a CONFIGURATION, shared by the two roads that
/// give a stdio tool its initial set — the server's first start with
/// `--actor <label>` (`MemoryServer::link_from_config`) and `engramma
/// connect`, which links the tool as it writes the client's entry. One
/// function, so the two roads cannot drift: `leggi` on `cells`, `proponi`
/// on `write`, and never more; in the preset «personale libero» a
/// concession, in «gestisci i permessi» only a request (the tool receives
/// nothing until a person grants it). A label already linked is the same
/// tool: the registry finds it again under its key.
///
/// `note` is the concession's note, `asked` the request's. The caller
/// decides WHETHER to call (the server does only at the first start: from
/// then on the concessions are the person's business) and marks its judge
/// dirty afterwards.
///
/// # Errors
///
/// When the registry refuses or cannot be written, or the label is not one.
pub fn link_stdio_tool(
    registry: &mut GrantRegistry,
    signer: &dyn Signer,
    label: &str,
    cells: &[String],
    write: &[String],
    note: &str,
    asked: &str,
) -> anyhow::Result<Linked> {
    if !engramma_core::grants::is_label(label) {
        return Err(anyhow::anyhow!(
            "`--actor {label}`: a label is lowercase letters, digits and `-` (1–32)"
        ));
    }
    let now: u64 = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let libero = registry
        .set()
        .map_err(|e| anyhow::anyhow!("{e}"))?
        .is_libero_at(now);
    let tool = registry
        .link_tool(label, "stdio", None, None, signer)
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let mut acts = Vec::new();
    for cell in cells {
        let mut actions = vec![Action::Leggi];
        if write.iter().any(|w| w == cell) {
            actions.push(Action::Proponi);
        }
        let body = if libero {
            ActBody::Concedi {
                subject: tool.id.clone(),
                cell: Some(cell.clone()),
                actions,
                until_ms: None,
                seen: vec![],
                answers: None,
                note: note.to_string(),
            }
        } else {
            ActBody::Richiedi {
                subject: tool.id.clone(),
                cell: cell.clone(),
                actions,
                until_ms: None,
                note: asked.to_string(),
            }
        };
        acts.push(
            registry
                .append(body, signer)
                .map_err(|e| anyhow::anyhow!("{e}"))?,
        );
    }
    Ok(Linked { tool, acts })
}

/// Bring ONE OAuth grant into the registry — at its approval (the new
/// CLI), or in the migration of the old ones: a tool for its client and
/// label (the same tool again on a re-approval: the renewal is a
/// concession, not a new identity), and a concession per cell of the grant
/// — `leggi`, plus `proponi` with the scope — until the grant's absolute
/// expiry. `Ok(None)` when the grant has nothing to bring (no cell).
///
/// # Errors
///
/// When the registry refuses (a label bound to another tool that still
/// holds concessions) or cannot be written.
pub fn link_grant(
    grant: &Grant,
    registry: &mut GrantRegistry,
    signer: &dyn Signer,
    note: &str,
) -> anyhow::Result<Linked> {
    let tool = registry
        .link_tool(
            &grant.label,
            "oauth",
            Some(&grant.client_id),
            Some(&grant.id),
            signer,
        )
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let mut actions = vec![Action::Leggi];
    if grant.scopes.iter().any(|s| s == SCOPE_PROPOSE) {
        actions.push(Action::Proponi);
    }
    let mut acts = Vec::new();
    for cell in &grant.cells {
        let act = registry
            .append(
                ActBody::Concedi {
                    subject: tool.id.clone(),
                    cell: Some(cell.clone()),
                    actions: actions.clone(),
                    until_ms: Some(u64::try_from(grant.absolute_expiry).unwrap_or(u64::MAX) * 1000),
                    seen: vec![],
                    answers: None,
                    note: note.to_string(),
                },
                signer,
            )
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        acts.push(act);
    }
    Ok(Linked { tool, acts })
}

/// The migration: every LIVE grant of `oauth.db` that has no tool yet
/// becomes one, with its concessions. Idempotent — a grant whose client and
/// label already have a tool is left alone (the approval of the new CLI
/// links it at once; this catches the ones the old CLI approved). Revoked
/// and expired grants are dead: nothing to bring.
///
/// # Errors
/// As [`link_grant`].
pub fn migrate_grants(
    store: &OAuthStore,
    registry: &mut GrantRegistry,
    signer: &dyn Signer,
    now_s: i64,
) -> anyhow::Result<Vec<Linked>> {
    let grants = store.grants().map_err(|e| anyhow::anyhow!("{e}"))?;
    let tools = registry.tools().map_err(|e| anyhow::anyhow!("{e}"))?;
    let mut out = Vec::new();
    for g in &grants {
        if g.revoked_at.is_some() || g.absolute_expiry <= now_s || g.cells.is_empty() {
            continue;
        }
        if tools
            .iter()
            .any(|t| t.client.as_deref() == Some(g.client_id.as_str()) && t.label == g.label)
        {
            continue;
        }
        out.push(link_grant(
            g,
            registry,
            signer,
            &format!("migrated from the OAuth grant {}", g.id),
        )?);
    }
    Ok(out)
}
