// SPDX-License-Identifier: Apache-2.0
//! Owner-only profiles for linked, local tools. The registry remains the
//! authority. A profile changes neither the MCP surface nor a cell policy.
use crate::{grantscli::RootGrants, output::CliError};
use engramma_core::grants::{ActBody, Action, Set};
use std::collections::BTreeMap;

#[derive(
    Clone,
    Copy,
    clap::ValueEnum,
    PartialEq,
    Debug,
    serde::Deserialize,
    serde::Serialize,
    utoipa::ToSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum Profile {
    Consultation,
    Collaborative,
    Autonomous,
    Add,
    Update,
    Proposeonce,
    Addonce,
    Updateonce,
    Readonce,
    Importpdf,
    Importdocs,
    Trash,
}

impl Profile {
    fn name(self) -> String {
        format!("{self:?}").to_lowercase()
    }
    fn basic(self) -> bool {
        matches!(
            self,
            Self::Consultation | Self::Collaborative | Self::Autonomous
        )
    }
    fn actions(self) -> Vec<Action> {
        use Action::{Leggi, Proponi};
        match self {
            Self::Consultation => vec![Leggi],
            Self::Collaborative | Self::Proposeonce => vec![Leggi, Proponi],
            Self::Autonomous => vec![
                Leggi,
                Proponi,
                Action::Aggiungi,
                Action::Aggiorna,
                Action::Importapdf,
            ],
            Self::Readonce => vec![Action::Leggiuna],
            Self::Importdocs => vec![Leggi, Action::Importapdf, Action::Importadocumenti],
            Self::Importpdf => vec![Leggi, Action::Importapdf],
            Self::Trash => vec![Leggi, Action::Cestina],
            Self::Add | Self::Addonce => vec![Leggi, Action::Aggiungi],
            Self::Update | Self::Updateonce => vec![Leggi, Action::Aggiorna],
        }
    }
}

#[derive(clap::Args)]
pub struct Plan {
    /// Local tool label. The preview identifies the actual key.
    #[arg(long)]
    tool: String,
    profile: Profile,
    /// Replace the tool's grants in these cells only
    #[arg(long, value_delimiter = ',', required_unless_present = "all_future")]
    on: Vec<String>,
    /// Change the default including future cells. Preserve exceptions unless overridden.
    #[arg(long, conflicts_with = "on")]
    all_future: bool,
    /// Override a cell, e.g. invoices=consultation or private=deny
    #[arg(long = "except")]
    exceptions: Vec<String>,
    /// Apply the plan. Without this option only display it.
    #[arg(long)]
    apply: bool,
}

impl Plan {
    fn rules(&self, root: &std::path::Path) -> Result<BTreeMap<String, Option<Profile>>, CliError> {
        let mut rules = BTreeMap::new();
        for cell in &self.on {
            rules.insert(cell.clone(), Some(self.profile));
        }
        let mut seen = std::collections::BTreeSet::new();
        for entry in &self.exceptions {
            let (cell, mode) = entry
                .split_once('=')
                .ok_or_else(|| CliError::usage("expected cell=profile"))?;
            if !seen.insert(cell) || (!self.all_future && !rules.contains_key(cell)) {
                return Err(CliError::usage("duplicate or out-of-scope exception"));
            }
            if mode == "inherit" {
                continue;
            }
            let profile = if mode == "deny" {
                None
            } else {
                Some(<Profile as clap::ValueEnum>::from_str(mode, false).map_err(CliError::usage)?)
            };
            rules.insert(cell.into(), profile);
        }
        for cell in rules.keys() {
            if !engramma_core::grants::is_cell_name(cell)
                || !root.join("cells").join(format!("{cell}.sqlite")).is_file()
            {
                return Err(CliError::usage("expected an existing cell"));
            }
        }
        Ok(rules)
    }

    pub fn run(
        &self,
        root: &std::path::Path,
        grants: &RootGrants,
        json: bool,
    ) -> Result<(), CliError> {
        let info = self.execute(root, grants, None)?;
        if json {
            crate::print_json(&info);
        } else {
            println!(
                "{}",
                serde_json::to_string_pretty(&info)
                    .map_err(|e| CliError::internal(e.to_string()))?
            );
        }
        Ok(())
    }

    fn execute(
        &self,
        root: &std::path::Path,
        grants: &RootGrants,
        expected: Option<(&str, Option<&str>)>,
    ) -> Result<serde_json::Value, CliError> {
        if self.on.is_empty() != self.all_future {
            return Err(CliError::usage("choose cells or all future cells"));
        }
        let mut reg = grants
            .registry
            .lock()
            .map_err(|_| CliError::internal("grants lock poisoned"))?;
        let stamp = reg.fingerprint().map_err(CliError::from_registry)?;
        let mut change = self.prepare(root, &reg, &stamp, expected, false)?;
        commit(
            &mut reg,
            &stamp,
            std::slice::from_mut(&mut change),
            grants,
            self.apply,
        )?;
        let mut info = change.info;
        info["current"] = serde_json::json!(change.result.current);
        info["planned"] = serde_json::json!(change.result.planned);
        info["review"] = serde_json::json!(change.result.review);
        Ok(info)
    }

    fn prepare(
        &self,
        root: &std::path::Path,
        reg: &engramma_core::GrantRegistry,
        stamp: &str,
        expected: Option<(&str, Option<&str>)>,
        patch: bool,
    ) -> Result<Change, CliError> {
        let set = reg.set().map_err(CliError::from_registry)?;
        let actor = format!("mcp:{}", self.tool);
        let id = &set
            .tool_of(&actor, u64::MAX)
            .ok_or_else(|| CliError::usage("link the tool first"))?
            .tool;
        if !reg
            .tools()
            .map_err(CliError::from_registry)?
            .iter()
            .any(|t| &t.id == id && t.source != "oauth" && t.client.is_none())
        {
            return Err(CliError::usage("profiles require a local tool"));
        }
        if !self.profile.basic() {
            return Err(CliError::usage(
                "use --except cell=mode for individual actions",
            ));
        }
        let mut rules = self.rules(root)?;
        let mut explicit = self
            .exceptions
            .iter()
            .filter_map(|s| s.split_once('=').map(|(c, _)| c.to_string()))
            .collect::<std::collections::BTreeSet<_>>();
        let cells = cell_names(root)?;
        let state = snapshot(root, &set, &actor, id, &cells)?;
        if patch {
            // The group editor may reduce rights, never implicitly add
            // import permissions to a documents cell.
            for (name, mode) in &mut rules {
                match state.kinds.get(name).map(String::as_str) {
                    Some("documents") if mode.is_some_and(Profile::basic) => {
                        *mode = Some(Profile::Consultation);
                        explicit.insert(name.clone());
                    }
                    Some("documents" | "memory") => (),
                    _ => return Err(CliError::usage("expected an existing cell")),
                }
            }
        }
        if expected.is_none() {
            for (cell, mode) in &state.overrides {
                if (self.all_future || rules.contains_key(cell)) && explicit.insert(cell.clone()) {
                    rules.insert(
                        cell.clone(),
                        <Profile as clap::ValueEnum>::from_str(mode, false).ok(),
                    );
                }
            }
        }
        for (cell, p) in &rules {
            if matches!(p, Some(Profile::Importpdf | Profile::Importdocs))
                && state.kinds.get(cell).map(String::as_str) != Some("documents")
            {
                return Err(CliError::usage("Document import requires a documents cell"));
            }
            if p.is_some_and(|p| {
                !p.basic()
                    && !matches!(
                        p,
                        Profile::Readonce | Profile::Importpdf | Profile::Importdocs
                    )
            }) && state.kinds.get(cell).map(String::as_str) != Some("memory")
            {
                return Err(CliError::usage("note actions require a memory cell"));
            }
        }
        let digest = blake3::hash(
            format!(
                "{stamp}/{id}/{:?}/{:?}/{rules:?}/{explicit:?}/{state:?}",
                self.all_future, self.profile
            )
            .as_bytes(),
        )
        .to_hex()
        .to_string();
        if let Some((key, token)) = expected
            && (key != id || (self.apply && token != Some(digest.as_str())))
        {
            return Err(CliError::usage(
                "permissions or selection changed, review again",
            ));
        }
        let mut bodies = Vec::new();
        let mut rows = Vec::new();
        let mut replace = |cell: Option<String>, profile: Option<Profile>| {
            let special = cell.as_ref().is_some_and(|c| {
                explicit.contains(c) && !self.exceptions.contains(&format!("{c}=inherit"))
            });
            let mut note = format!(
                "b12 {} {} {}",
                self.profile.name(),
                if special { "except" } else { "base" },
                profile.map_or("deny".into(), Profile::name)
            );
            if let (Some(c), Some(mode)) = (&cell, profile)
                && mode.name().ends_with("once")
                && state.overrides.get(c) == Some(&mode.name())
                && let Some(previous) = set.grants.iter().rev().find(|g| {
                    g.subject.wire() == *id
                        && g.cell.as_ref() == Some(c)
                        && g.local_mode() == Some(mode.name().as_str())
                        && g.is_in_force_at(set.last_ms.unwrap_or_default(), Some(c))
                })
            {
                note.push(' ');
                note.push_str(previous.use_id());
            }
            // Narrow first, then regrant. A full profile replacement is
            // not a disconnect and must not invalidate approved sources.
            if profile.is_some() || cell.is_none() {
                bodies.push(ActBody::Restringi {
                    subject: id.clone(),
                    cell: cell.clone(),
                    grant: None,
                    actions: vec![],
                    until_ms: None,
                    note: note.clone(),
                });
            } else {
                bodies.push(ActBody::Revoca {
                    subject: id.clone(),
                    cell: cell.clone(),
                    grant: None,
                    note: note.clone(),
                });
            }
            let actions = profile.map(Profile::actions).unwrap_or_default();
            rows.push(serde_json::json!({"cell":cell,"actions":actions.iter().map(|a|a.english()).collect::<Vec<_>>()}));
            if !actions.is_empty() {
                bodies.push(ActBody::Concedi {
                    subject: id.clone(),
                    cell,
                    actions,
                    until_ms: None,
                    seen: vec![],
                    answers: None,
                    note,
                });
            }
        };
        // The app sets the complete scope. A switch from "future" to
        // selected cells must also remove the previous wildcard, including
        // rights on cells outside the new selection. CLI --on is a patch.
        let full = (!patch && expected.is_some()) || self.all_future;
        if full {
            replace(None, self.all_future.then_some(self.profile));
        }
        for (cell, profile) in &rules {
            replace(Some(cell.clone()), *profile);
        }
        for ask in &set.asks {
            if ask.subject.wire() == *id
                && ask.closed.is_none()
                && (full || rules.contains_key(&ask.cell))
            {
                bodies.push(ActBody::Nega {
                    grant: ask.id.clone(),
                    note: "replaced by owner profile".into(),
                });
            }
        }
        let info = serde_json::json!({"actor":actor,"tool":id,"applied":self.apply,"replace_all_including_future":self.all_future,"replace":rows,
            "notice":"Replaces previous rights and pending requests in scope until revoked. Autonomous includes edits to others' notes and PDF import from approved sources. Single reads spend one attempt per cell. MCP tools and cell policy may further limit access."});
        let planned = cells
            .iter()
            .filter(|c| full || rules.contains_key(*c))
            .map(|c| {
                let mode = rules
                    .get(c)
                    .copied()
                    .unwrap_or(self.all_future.then_some(self.profile));
                (c.clone(), mode.map_or("deny".into(), Profile::name))
            })
            .collect();
        let result = ProfileResult {
            current: state,
            planned,
            review: digest,
            applied: self.apply,
            cells,
        };
        Ok(Change {
            info,
            actor,
            rules,
            bodies,
            result,
        })
    }
}

struct Change {
    info: serde_json::Value,
    actor: String,
    rules: BTreeMap<String, Option<Profile>>,
    bodies: Vec<ActBody>,
    result: ProfileResult,
}

// Validate all resulting rights in the same writer transaction, even for
// preview. No separately committed prefix if one assistant cannot be changed.
fn commit(
    reg: &mut engramma_core::GrantRegistry,
    stamp: &str,
    changes: &mut [Change],
    grants: &RootGrants,
    apply: bool,
) -> Result<(), CliError> {
    let bodies = changes
        .iter_mut()
        .flat_map(|c| std::mem::take(&mut c.bodies))
        .collect();
    reg.review_batch(Some(stamp), bodies, grants.signer.as_ref(), apply, |r| {
        let set = r.set()?;
        for change in changes {
            for (cell, profile) in &change.rules {
                let allowed = profile.map(Profile::actions).unwrap_or_default();
                for a in crate::connect::identity::AGENT_ACTIONS {
                    if set.permits(&change.actor, cell, a, set.last_ms.unwrap_or_default())
                        != allowed.contains(&a)
                    {
                        return Err(engramma_core::GrantsError::Refused(
                            "profile cannot be represented, no changes applied".into(),
                        ));
                    }
                }
            }
        }
        Ok(())
    })
    .map_err(CliError::from_registry)?;
    if apply {
        grants.handle.mark_dirty();
    }
    Ok(())
}

#[derive(serde::Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ProfileRequest {
    tool: String,
    key: String,
    profile: Profile,
    on: Vec<String>,
    all_future: bool,
    exceptions: Vec<String>,
    /// Omit for a preview. Submit its token with the unchanged plan to apply.
    review: Option<String>,
}

#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct ProfileResult {
    cells: Vec<String>,
    applied: bool,
    review: String,
    current: Snapshot,
    planned: BTreeMap<String, String>,
}

impl ProfileRequest {
    pub fn execute(self, root: &std::path::Path) -> Result<ProfileResult, CliError> {
        let cells = cell_names(root)?;
        let key = engramma_sync::device::DeviceKey::load_or_create(root)
            .map_err(|e| CliError::internal(e.to_string()))?;
        let grants = crate::grantscli::open_root_grants(root, &key)?;
        if self.on.is_empty()
            && !self.all_future
            && self.review.is_none()
            && self.exceptions.is_empty()
        {
            let reg = grants
                .registry
                .lock()
                .map_err(|_| CliError::internal("grants lock"))?;
            let set = reg.set().map_err(CliError::from_registry)?;
            let current = snapshot(root, &set, &format!("mcp:{}", self.tool), &self.key, &cells)?;
            return Ok(ProfileResult {
                cells,
                current,
                planned: BTreeMap::new(),
                applied: false,
                review: String::new(),
            });
        }
        let plan = Plan {
            tool: self.tool,
            profile: self.profile,
            on: self.on,
            all_future: self.all_future,
            exceptions: self.exceptions,
            apply: self.review.is_some(),
        };
        let result = plan.execute(root, &grants, Some((&self.key, self.review.as_deref())))?;
        Ok(ProfileResult {
            cells,
            current: serde_json::from_value(result["current"].clone())
                .map_err(|e| CliError::internal(e.to_string()))?,
            planned: serde_json::from_value(result["planned"].clone())
                .map_err(|e| CliError::internal(e.to_string()))?,
            applied: plan.apply,
            review: result["review"]
                .as_str()
                .ok_or_else(|| CliError::internal("missing review"))?
                .to_owned(),
        })
    }
}

fn cell_names(root: &std::path::Path) -> Result<Vec<String>, CliError> {
    let mut cells = Vec::new();
    for entry in std::fs::read_dir(root.join("cells"))? {
        let entry = entry?;
        let file = entry.file_name();
        if let Some(name) = file.to_str()
            && let Some(cell) = name.strip_suffix(".sqlite")
            && engramma_core::snapshot_of(name).is_none()
            && engramma_core::grants::is_cell_name(cell)
            && entry.file_type()?.is_file()
        {
            cells.push(cell.to_owned());
        }
    }
    cells.sort();
    Ok(cells)
}

#[derive(Debug, serde::Serialize, serde::Deserialize, utoipa::ToSchema)]
struct Snapshot {
    base: Profile,
    future: bool,
    selected: Vec<String>,
    overrides: BTreeMap<String, String>,
    rights: BTreeMap<String, Vec<String>>,
    policies: BTreeMap<String, String>,
    kinds: BTreeMap<String, String>,
}

fn snapshot(
    root: &std::path::Path,
    set: &Set,
    actor: &str,
    id: &str,
    cells: &[String],
) -> Result<Snapshot, CliError> {
    let now = set.last_ms.unwrap_or_default().max(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64,
    );
    let subject = set
        .subject_of(actor, now)
        .filter(|s| s.wire() == id)
        .ok_or_else(|| CliError::usage("tool identity changed"))?;
    let wildcard = set
        .in_force_at(&subject, None, now)
        .into_iter()
        .rev()
        .find(|g| g.cell.is_none());
    let latest = wildcard.or_else(|| {
        set.grants.iter().rev().find(|g| {
            g.subject == subject
                && g.note.starts_with("b12 ")
                && g.is_in_force_at(now, g.cell.as_deref())
        })
    });
    let base = latest
        .and_then(|g| {
            g.note
                .strip_prefix("b12 ")
                .or_else(|| g.note.strip_prefix("local profile "))
        })
        .and_then(|s| s.split_whitespace().next())
        .and_then(|m| <Profile as clap::ValueEnum>::from_str(m, false).ok())
        .filter(|p| p.basic())
        .unwrap_or(Profile::Consultation);
    let mut out = Snapshot {
        base,
        future: wildcard.is_some(),
        selected: vec![],
        overrides: BTreeMap::new(),
        rights: BTreeMap::new(),
        policies: BTreeMap::new(),
        kinds: BTreeMap::new(),
    };
    for c in cells {
        let actions = crate::connect::identity::AGENT_ACTIONS
            .into_iter()
            .filter(|a| set.permits(actor, c, *a, now))
            .collect::<Vec<_>>();
        let mut rights = actions
            .iter()
            .map(|a| a.english().to_owned())
            .collect::<Vec<_>>();
        let active = set.in_force_at(&subject, Some(c), now);
        let revoked = set
            .forbids
            .iter()
            .any(|f| f.subject == subject && f.cell.as_ref() == Some(c) && f.end.is_none());
        let db = engramma_core::Cell::open_as_is(&root.join("cells").join(format!("{c}.sqlite")))
            .map_err(CliError::from)?;
        out.kinds.insert(c.clone(), db.kind()?.as_str().into());
        out.policies
            .insert(c.clone(), db.policy_of()?.write.as_str().into());
        if !actions.is_empty() || revoked || out.future {
            out.selected.push(c.clone());
            let g = active.last();
            let mode = g
                .and_then(|g| g.local_mode())
                .and_then(|m| <Profile as clap::ValueEnum>::from_str(m, false).ok())
                .filter(|p| {
                    p.actions() == actions
                        || (actions == [Action::Leggi, Action::Scrivi]
                            && matches!(
                                p,
                                Profile::Add
                                    | Profile::Update
                                    | Profile::Addonce
                                    | Profile::Updateonce
                            ))
                });
            let chosen = mode.or_else(|| {
                [
                    Profile::Consultation,
                    Profile::Collaborative,
                    Profile::Autonomous,
                ]
                .into_iter()
                .find(|p| p.actions() == actions)
            });
            if let (Some(m), Some(grant)) = (mode.filter(|p| !p.basic()), g) {
                rights.retain(|a| a == "read");
                if !m.name().ends_with("once") || !db.spent(grant.use_id())? {
                    rights.clear();
                    rights.push(m.name());
                }
            }
            // Never mint another single use merely by saving the profile.
            let choice = match chosen {
                Some(Profile::Readonce) if rights.is_empty() => None,
                Some(Profile::Addonce | Profile::Updateonce | Profile::Proposeonce)
                    if rights == ["read"] =>
                {
                    Some(Profile::Consultation)
                }
                other => other,
            };
            if choice != Some(base)
                || g.is_some_and(|g| {
                    g.note.contains(" except ")
                        || (g.note.starts_with("local profile ") && g.cell.is_some())
                })
            {
                out.overrides
                    .insert(c.clone(), choice.map_or("deny".into(), Profile::name));
            }
        }
        out.rights.insert(c.clone(), rights);
    }
    Ok(out)
}

// Unlike the full profile editor, this operation only patches existing
// named cells. The review binds every identity, the scope and the registry.
#[derive(serde::Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AssistantTarget {
    tool: String,
    key: String,
}

#[derive(serde::Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct GroupRequest {
    targets: Vec<AssistantTarget>,
    on: Vec<String>,
    profile: GroupProfile,
    hours: Option<u16>,
    until_ms: Option<u64>,
    review: Option<String>,
}

#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct GroupResult {
    until_ms: Option<u64>,
    applied: bool,
    review: String,
    tools: BTreeMap<String, ProfileResult>,
}

#[derive(serde::Deserialize, utoipa::ToSchema, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum GroupProfile {
    Consultation,
    Collaborative,
    Autonomous,
    Readonce,
    Deny,
}

impl GroupRequest {
    pub fn execute(self, root: &std::path::Path) -> Result<GroupResult, CliError> {
        let profile = match self.profile {
            GroupProfile::Deny => None,
            GroupProfile::Consultation => Some(Profile::Consultation),
            GroupProfile::Collaborative => Some(Profile::Collaborative),
            GroupProfile::Autonomous => Some(Profile::Autonomous),
            GroupProfile::Readonce => Some(Profile::Readonce),
        };
        use std::collections::BTreeSet;
        if self.targets.is_empty()
            || self.targets.len() > 32
            || self.on.is_empty()
            || self.on.iter().collect::<BTreeSet<_>>().len() != self.on.len()
            || (profile == Some(Profile::Readonce) && self.on.len() != 1)
        {
            return Err(CliError::usage("invalid group or scope"));
        }
        let key = engramma_sync::device::DeviceKey::load_or_create(root)
            .map_err(|e| CliError::internal(e.to_string()))?;
        let grants = crate::grantscli::open_root_grants(root, &key)?;
        let mut reg = grants
            .registry
            .lock()
            .map_err(|_| CliError::internal("grants lock"))?;
        let stamp = reg.fingerprint().map_err(CliError::from_registry)?;
        let mut seen = BTreeSet::new();
        let mut changes = Vec::new();
        let mut hash = blake3::Hasher::new();
        hash.update(b"engramma.assistants.patch.v1");
        // Freeze the deadline at preview. Confirmation never renews the lease.
        let now = crate::grantscli::now_ms();
        let until_ms = match (self.hours, self.until_ms, self.review.is_some()) {
            (None, None, _) => None,
            (Some(hours @ (24 | 168)), end, applying)
                if profile.is_some()
                    && profile != Some(Profile::Readonce)
                    && end.is_some() == applying =>
            {
                let latest = now + u64::from(hours) * 3_600_000;
                let deadline = end.unwrap_or(latest);
                if deadline <= now || deadline > latest {
                    return Err(CliError::usage("invalid deadline, review again"));
                }
                hash.update(&hours.to_le_bytes());
                hash.update(&deadline.to_le_bytes());
                Some(deadline)
            }
            _ => return Err(CliError::usage("invalid permission duration")),
        };
        let exceptions = match profile {
            None => self.on.iter().map(|name| format!("{name}=deny")).collect(),
            Some(Profile::Readonce) => vec![format!("{}=readonce", self.on[0])],
            _ => Vec::new(),
        };
        for target in &self.targets {
            if !seen.insert(&target.key) {
                return Err(CliError::usage("duplicate assistant"));
            }
            let plan = Plan {
                tool: target.tool.clone(),
                on: self.on.clone(),
                all_future: false,
                apply: false,
                profile: profile
                    .filter(|p| p.basic())
                    .unwrap_or(Profile::Consultation),
                exceptions: exceptions.clone(),
            };
            let mut change = plan.prepare(root, &reg, &stamp, Some((&target.key, None)), true)?;
            for body in &mut change.bodies {
                if let ActBody::Concedi { until_ms: end, .. } = body {
                    *end = until_ms;
                }
            }
            hash.update(change.result.review.as_bytes());
            changes.push(change);
        }
        let review = hash.finalize().to_hex().to_string();
        let applied = self.review.is_some();
        if self.review.is_some_and(|r| r != review) {
            return Err(CliError::usage(
                "permissions or selection changed, review again",
            ));
        }
        commit(&mut reg, &stamp, &mut changes, &grants, applied)?;
        let tools = self
            .targets
            .into_iter()
            .zip(changes)
            .map(|(target, mut change)| {
                change.result.applied = applied;
                change.result.review.clear();
                (target.key, change.result)
            })
            .collect();
        Ok(GroupResult {
            until_ms,
            applied,
            review,
            tools,
        })
    }
}
