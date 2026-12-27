// SPDX-License-Identifier: Apache-2.0
//! Local, owner-only inspection. A saved command is data, never executed.
//! Only known launcher parameters leave this module, never raw arguments.
pub(crate) mod repair;
use super::{CLIENTS, Container, Entry, Machine};
use crate::grantscli::{ToolOut, now_ms};
use clap::Parser;
use engramma_core::{Action, Cell, CellKind, GrantRegistry, grants::Policy};
use engramma_mcp::credential::{self, Launch};
use serde::Serialize;
use std::path::{Path, PathBuf};
use utoipa::ToSchema;

#[derive(Serialize, ToSchema)]
pub(crate) struct Inspection {
    checked: u64,
    incomplete: bool,
    agents: Vec<AgentAccess>,
}

#[derive(Serialize, ToSchema)]
struct AgentAccess {
    tool: String,
    saved: Vec<SavedLaunch>,
    sessions: Vec<ObservedLaunch>,
    unverified: bool,
}

#[derive(Serialize, ToSchema)]
struct SavedLaunch {
    client: String,
    state: String,
    settings: LaunchSettings,
    #[serde(skip)]
    program: PathBuf,
}

#[derive(Serialize, ToSchema, PartialEq)]
struct LaunchSettings {
    cells: Vec<String>,
    write: Vec<String>,
    direct: bool,
    /// The cells are where it begins: it also serves the ones given later.
    follow_grants: bool,
    source: Option<String>,
}

impl LaunchSettings {
    fn normalized(mut self) -> Self {
        self.cells.sort();
        self.cells.dedup();
        self.write.sort();
        self.write.dedup();
        self
    }
}

#[derive(Serialize, ToSchema)]
struct ObservedLaunch {
    instance: String,
    started: i64,
    version: String,
    settings: LaunchSettings,
    matches_saved: bool,
    available: Vec<CellAccess>,
    create: Vec<String>,
    wildcard_create: bool,
}

#[derive(Serialize, ToSchema)]
struct CellAccess {
    cell: String,
    registry: Vec<String>,
    actions: Vec<String>,
    limits: Vec<String>,
}

fn saved(
    root: &Path,
    reg: &GrantRegistry,
    client: &str,
    entry: Entry,
) -> Option<(String, SavedLaunch)> {
    let cli = crate::Cli::try_parse_from(entry.command_line()).ok()?;
    let crate::Command::Mcp {
        actor: Some(label),
        agent_key,
        cells,
        write,
        direct,
        follow_grants,
        import_source,
        compat: None,
        http: None,
        ..
    } = cli.command
    else {
        return None;
    };
    if cells.is_empty()
        || cells
            .iter()
            .any(|c| !engramma_core::grants::is_cell_name(c))
        || write.iter().any(|c| !cells.contains(c))
        || import_source
            .as_ref()
            .is_some_and(|s| !engramma_core::grants::is_label(s))
    {
        return None;
    }
    let state = match cli.root {
        Some(dir) if !dir.is_absolute() => "unknown",
        Some(dir) if dir != root => "other",
        None if root != super::absolute(&crate::default_root()) => "unknown",
        _ if agent_key.is_none() => "obsolete",
        _ if !agent_key.as_ref()?.is_absolute() => "unknown",
        _ if credential::Session::authenticate(root, &label, agent_key.as_ref()?, reg).is_err() => {
            "obsolete"
        }
        _ if !Path::new(&entry.command).is_absolute() => "unknown",
        _ if cli.root.is_none() => "implicit",
        _ => "current",
    };
    Some((
        format!("mcp:{label}"),
        SavedLaunch {
            client: client.into(),
            state: state.into(),
            settings: LaunchSettings {
                cells,
                write,
                direct,
                follow_grants,
                source: import_source,
            }
            .normalized(),
            program: entry.command.into(),
        },
    ))
}

// Bound reads even for a malformed configuration. Look for named copies
// too, without returning user-defined server names or arbitrary fields.
fn entries(loc: &super::clients::Location) -> Result<Vec<Entry>, ()> {
    use std::io::Read;
    let Some(path) = &loc.path else {
        return Ok(vec![]);
    };
    let meta = match path.symlink_metadata() {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(_) => return Err(()),
    };
    const MAX: u64 = 4 * 1024 * 1024;
    if !meta.is_file() || meta.len() > MAX {
        return Err(());
    }
    let mut text = String::new();
    std::fs::File::open(path)
        .map_err(|_| ())?
        .take(MAX + 1)
        .read_to_string(&mut text)
        .map_err(|_| ())?;
    if text.len() > MAX as usize {
        return Err(());
    }
    let doc: serde_json::Value = match &loc.container {
        Container::Json(_) => serde_json::from_str(&text).map_err(|_| ())?,
        Container::Toml(_) => toml::from_str(&text).map_err(|_| ())?,
    };
    let group = match &loc.container {
        Container::Json(keys) => keys.iter().try_fold(&doc, |v, k| v.get(*k)),
        Container::Toml(key) => doc.get(key),
    };
    let Some(group) = group else {
        return Ok(vec![]);
    };
    let map = group.as_object().ok_or(())?;
    if map.len() > 256 {
        return Err(());
    }
    Ok(map
        .values()
        .filter_map(Entry::from_json)
        .filter(|e| e.args.iter().any(|s| s == "mcp") && e.actor().is_some())
        .collect())
}

pub(crate) fn inspect(root: &Path, tools: &[ToolOut]) -> Option<Inspection> {
    let root = super::absolute(root);
    let reg = GrantRegistry::open(&root).ok()?;
    if !tools
        .iter()
        .any(|t| t.actor.is_some() && t.source != "oauth")
    {
        return None;
    }
    let machine = Machine::local_files();
    let mut incomplete = false;
    let mut saved_rows = Vec::new();
    for client in CLIENTS {
        for loc in client.locations(&machine) {
            let Ok(entries) = entries(&loc) else {
                incomplete = true;
                continue;
            };
            for entry in entries {
                if let Some(row) = saved(&root, &reg, client.name, entry) {
                    saved_rows.push(row)
                } else {
                    incomplete = true
                }
            }
        }
    }
    let live = credential::observed(&root, &reg);
    let p = reg.policy().ok()?;
    let checked = now_ms();
    let mut agents = vec![];
    for tool in tools.iter().filter(|t| t.source != "oauth") {
        let Some(actor) = &tool.actor else { continue };
        let mut saved = vec![];
        saved.extend(
            saved_rows
                .extract_if(.., |(a, _)| a == actor)
                .map(|(_, s)| s),
        );
        let mut sessions = vec![];
        let mut unverified = false;
        for (launch, valid) in live.iter().filter(|(l, _)| l.tool == tool.id) {
            if !valid || format!("mcp:{}", launch.label) != *actor {
                unverified = true;
                continue;
            }
            sessions.push(observe(&root, &p, actor, launch, &saved, checked));
        }
        agents.push(AgentAccess {
            tool: tool.id.clone(),
            saved,
            sessions,
            unverified,
        });
    }
    Some(Inspection {
        checked,
        incomplete,
        agents,
    })
}

fn observe(
    root: &Path,
    p: &Policy,
    actor: &str,
    l: &Launch,
    saved: &[SavedLaunch],
    now: u64,
) -> ObservedLaunch {
    let settings = LaunchSettings {
        cells: l.cells.clone(),
        write: l.write.clone(),
        direct: l.direct,
        follow_grants: l.follow_grants,
        source: l.source.clone(),
    }
    .normalized();
    let matches_saved = saved.iter().any(|s| {
        matches!(s.state.as_str(), "current" | "implicit")
            && s.settings == settings
            && l.same_program(&s.program)
    });
    // where a following session is now, not only where it began
    let mut served = settings.cells.clone();
    if settings.follow_grants {
        served.extend(engramma_mcp::reachable(root, p, actor, now));
        served.sort();
        served.dedup();
    }
    let available = served
        .iter()
        .map(|name| {
            availability(root, p, actor, &settings, name, now).unwrap_or_else(|| CellAccess {
                cell: name.clone(),
                registry: vec![],
                actions: vec![],
                limits: vec!["unknown".into()],
            })
        })
        .collect();
    let mut create = vec![];
    let mut wildcard_create = false;
    if l.direct
        && let Some(who) = p.set().subject_of(actor, now)
    {
        for g in p.set().grants.iter().filter(|g| g.subject == who) {
            if !g
                .actions_at(now, g.cell.as_deref())
                .is_some_and(|a| a.contains(&Action::Creacella))
            {
                continue;
            }
            if let Some(c) = &g.cell {
                if p.judge_cached(actor, c, Action::Creacella, now)
                    .is_ok_and(|v| v.permits())
                    && root
                        .join("cells")
                        .join(format!("{c}.sqlite"))
                        .try_exists()
                        .is_ok_and(|v| !v)
                {
                    create.push(c.clone())
                }
            } else {
                wildcard_create = true
            }
        }
    }
    ObservedLaunch {
        instance: l.instance.clone(),
        started: l.started,
        version: l.version.clone(),
        settings,
        matches_saved,
        available,
        create,
        wildcard_create,
    }
}

fn availability(
    root: &Path,
    p: &Policy,
    actor: &str,
    s: &LaunchSettings,
    name: &str,
    now: u64,
) -> Option<CellAccess> {
    use Action::*;
    if !engramma_core::grants::is_cell_name(name) {
        return None;
    }
    let path = root.join("cells").join(format!("{name}.sqlite"));
    if !path.symlink_metadata().ok()?.is_file() {
        return None;
    }
    let cell = Cell::open_as_is(&path).ok()?;
    let memory = cell.kind().ok()? == CellKind::Memory;
    let set = p.set();
    let mut row = CellAccess {
        cell: name.into(),
        registry: vec![],
        actions: vec![],
        limits: vec![],
    };
    let allowed = |a| {
        p.judge_cached(actor, name, a, now)
            .ok()
            .map(|v| v.permits())
    };
    for a in super::identity::AGENT_ACTIONS {
        if allowed(a)? {
            row.registry.push(a.english().into())
        }
    }
    let read = p.may_read(actor, name, now).ok()?;
    // a following session proposes wherever it may, unless it writes directly
    let proposes = s.write.iter().any(|c| c == name) || (s.follow_grants && !s.direct);
    if memory && allowed(Proponi)? && !proposes {
        row.limits.push("noProposals".into());
    }
    if memory && !s.direct && (allowed(Aggiungi)? || allowed(Aggiorna)? || allowed(Cestina)?) {
        row.limits.push("noDirect".into());
    }
    if !memory && s.source.is_none() && allowed(Importapdf)? {
        row.limits.push("noSource".into());
    }
    if read {
        row.actions.push("read".into())
    } else if let Some(ticket) = engramma_mcp::read_ticket(p, actor, name, now) {
        if cell.spent(&ticket).ok()? {
            row.limits.push("spent".into())
        } else {
            row.actions.push("readonce".into())
        }
    }
    if proposes && memory && allowed(Proponi)? {
        let mode = cell.policy_of().ok()?.write;
        let ticket = set.proposal_ticket(actor, name, now);
        if mode.as_str() == "off" {
            row.limits.push("off".into())
        } else if let Some(id) = ticket.as_ref()
            && cell.spent(id).ok()?
        {
            row.limits.push("spent".into())
        } else {
            row.actions.push(
                if ticket.is_some() {
                    "proposeonce"
                } else {
                    "propose"
                }
                .into(),
            );
            row.limits.push(mode.as_str().into());
        }
    }
    if read && memory && s.direct {
        for a in [Aggiungi, Aggiorna, Cestina] {
            if let Some((g, actual)) = set.direct_grant(actor, name, a, now) {
                if g.single_action(now) == Some(actual) {
                    if cell.spent(g.use_id()).ok()? {
                        row.limits.push("spent".into())
                    } else {
                        row.actions.push(format!("{}once", a.english()))
                    }
                } else {
                    row.actions.push(a.english().into())
                }
            }
        }
    }
    if read
        && !memory
        && let Some(source) = &s.source
    {
        match crate::local_source::availability(root, p, actor, &cell, name, source) {
            None => row.limits.push("unknown".into()),
            Some("blocked") => row.limits.push("blocked".into()),
            Some(a) => row.actions.push(a.into()),
        }
    }
    Some(row)
}
