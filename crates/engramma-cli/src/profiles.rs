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
}

impl Profile {
    fn actions(self) -> Vec<Action> {
        use Action::{Leggi, Proponi, Scrivi};
        match self {
            Self::Consultation => vec![Leggi],
            Self::Collaborative => vec![Leggi, Proponi],
            Self::Autonomous => vec![Leggi, Proponi, Scrivi],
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
    /// Replace all rights, including previous exceptions. Includes future cells.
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
        let rules = self.rules(root)?;
        let digest = blake3::hash(
            format!(
                "{stamp}/{id}/{:?}/{:?}/{rules:?}",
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
            let note = format!(
                "local profile {}",
                profile.map_or("clear", |p| match p {
                    Profile::Consultation => "consultation",
                    Profile::Collaborative => "collaborative",
                    Profile::Autonomous => "autonomous",
                })
            );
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
        let full = expected.is_some() || self.all_future;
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
        let validate = |s: &Set| -> Result<(), engramma_core::GrantsError> {
            for (cell, profile) in &rules {
                let allowed = profile.map(Profile::actions).unwrap_or_default();
                for a in [
                    Action::Leggi,
                    Action::Proponi,
                    Action::Scrivi,
                    Action::Cancella,
                ] {
                    if s.permits(&actor, cell, a, s.last_ms.unwrap_or_default())
                        != allowed.contains(&a)
                    {
                        return Err(engramma_core::GrantsError::Refused(
                            "profile cannot be represented, no changes applied".into(),
                        ));
                    }
                }
            }
            Ok(())
        };
        reg.review_batch(
            Some(&stamp),
            bodies,
            grants.signer.as_ref(),
            self.apply,
            |r| validate(&r.set()?),
        )
        .map_err(CliError::from_registry)?;
        if self.apply {
            grants.handle.mark_dirty();
        }
        let info = serde_json::json!({"actor":actor,"tool":id,"applied":self.apply,"replace_all_including_future":self.all_future,"replace":rows,
            "notice":"Replaces previous rights and pending requests in scope until revoked. Write includes updates to others' notes. MCP tools and cell policy may further limit access."});
        let mut info = info;
        info["review"] = serde_json::json!(digest);
        Ok(info)
    }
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
}

impl ProfileRequest {
    pub fn execute(self, root: &std::path::Path) -> Result<ProfileResult, CliError> {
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
        if self.on.is_empty()
            && !self.all_future
            && self.review.is_none()
            && self.exceptions.is_empty()
        {
            return Ok(ProfileResult {
                cells,
                applied: false,
                review: String::new(),
            });
        }
        let key = engramma_sync::device::DeviceKey::load_or_create(root)
            .map_err(|e| CliError::internal(e.to_string()))?;
        let grants = crate::grantscli::open_root_grants(root, &key)?;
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
            applied: plan.apply,
            review: result["review"]
                .as_str()
                .ok_or_else(|| CliError::internal("missing review"))?
                .to_owned(),
        })
    }
}
