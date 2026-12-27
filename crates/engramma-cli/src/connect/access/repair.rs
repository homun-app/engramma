// SPDX-License-Identifier: Apache-2.0
//! Owner-only correction of existing, authenticated local launches. No command,
//! path, cell, arbitrary argument or permission is accepted from the browser.
use super::super::entry::FOLLOW;
use super::{CLIENTS, Container, Entry, LaunchSettings, Machine, inspect, saved};
use crate::{grantscli, output::CliError};
use engramma_core::GrantRegistry;
use serde::{Deserialize, Serialize};
use std::{fs, io::Read, path::Path};
use utoipa::ToSchema;

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RepairRequest {
    client: String,
    tool: String,
    direct: bool,
    review: Option<String>,
}
#[derive(Serialize, ToSchema)]
pub(crate) struct RepairResult {
    before: LaunchSettings,
    after: LaunchSettings,
    /// The cells it reaches right after the restart, with the permissions of
    /// now: a grant on every cell opens more than the launch names.
    reaches: Vec<String>,
    review: String,
    applied: bool,
    backup: Option<String>,
}

fn refused() -> CliError {
    CliError::usage("Cannot safely update this launch. Check the client and review again.")
}

// Reject duplicate keys on the path to the launch. Different clients may
// otherwise disagree about which entry wins.
fn fields(text: &str) -> Option<std::collections::BTreeMap<String, &serde_json::value::RawValue>> {
    use serde::de::{Deserializer, MapAccess, Visitor};
    struct Unique;
    impl<'de> Visitor<'de> for Unique {
        type Value = std::collections::BTreeMap<String, &'de serde_json::value::RawValue>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("unique launch fields")
        }
        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            let mut out = Self::Value::new();
            while let Some((key, value)) = map.next_entry()? {
                if out.insert(key, value).is_some() {
                    return Err(serde::de::Error::custom("duplicate launch field"));
                }
            }
            Ok(out)
        }
    }
    let mut de = serde_json::Deserializer::from_str(text);
    let result = de.deserialize_map(Unique).ok()?;
    de.end().ok()?;
    Some(result)
}

// Keep every byte outside the argument array, including unrelated clients,
// comments in TOML and numbers that might not round-trip through a float.
fn patch(text: &str, container: &Container, entry: &Entry, args: &[String]) -> Option<String> {
    match container {
        Container::Json(keys) => {
            let mut section = text;
            for key in keys.iter().copied().chain(["engramma"]) {
                let fields = fields(section)?;
                section = fields.get(key)?.get();
            }
            let fields = fields(section)?;
            let (raw, replacement) = if let Some(raw) = fields.get("args") {
                (*raw, serde_json::to_string(args).ok()?)
            } else {
                let mut all = vec![entry.command.clone()];
                all.extend_from_slice(args);
                (*fields.get("command")?, serde_json::to_string(&all).ok()?)
            };
            let mut output = text.to_owned();
            let offset = raw.get().as_ptr() as usize - text.as_ptr() as usize;
            output.replace_range(offset..offset + raw.get().len(), &replacement);
            Some(output)
        }
        Container::Toml(key) => {
            let doc = text.parse::<toml_edit::Document<String>>().ok()?;
            let range = doc
                .get(key)?
                .get("engramma")?
                .get("args")?
                .as_array()?
                .span()?;
            let array = args.iter().cloned().collect::<toml_edit::Array>();
            let mut output = text.to_owned();
            output.replace_range(range, &array.to_string());
            Some(output)
        }
    }
}

fn read(path: &Path) -> Option<String> {
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() > 4194304 {
        return None;
    }
    let mut s = String::new();
    fs::File::open(path)
        .ok()?
        .take(4194305)
        .read_to_string(&mut s)
        .ok()?;
    (s.len() <= 4194304).then_some(s)
}

/// The file replaced whole, with a copy beside it: `None` when nothing
/// was replaced. What makes the replacement safe — one link to the file,
/// its owner, its mode kept — is read with POSIX calls: on Windows none of
/// it is, and nothing is replaced, before any file is made.
fn replace(path: &Path, old: &str, new: &str) -> Option<String> {
    #[cfg(not(unix))]
    {
        let _ = (path, old, new);
        None
    }
    #[cfg(unix)]
    {
        use std::io::Write as _;
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let dir = path.parent()?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir).ok()?;
        tmp.write_all(new.as_bytes()).ok()?;
        let original = fs::symlink_metadata(path).ok()?;
        if !original.is_file() || original.permissions().readonly() {
            return None;
        }
        if original.nlink() != 1 || original.uid() != tmp.as_file().metadata().ok()?.uid() {
            return None;
        }
        tmp.as_file()
            .set_permissions(fs::Permissions::from_mode(original.mode() & 0o777))
            .ok()?;
        tmp.as_file().sync_all().ok()?;
        let mut backup = tempfile::Builder::new()
            .prefix("engramma-")
            .suffix(".bak")
            .tempfile_in(dir)
            .ok()?;
        backup.write_all(old.as_bytes()).ok()?;
        backup.as_file().sync_all().ok()?;
        let name = backup.path().file_name()?.to_str()?.to_owned();
        if read(path)?.as_str() != old {
            return None;
        }
        backup.keep().ok()?;
        tmp.persist(path).ok()?;
        super::super::jsonfile::sync_dir(dir);
        Some(name)
    }
}

static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
impl RepairRequest {
    pub(crate) fn execute(self, root: &Path) -> Result<RepairResult, CliError> {
        let _guard = LOCK.lock().map_err(|_| refused())?;
        let root = super::super::absolute(root);
        let view = grantscli::grants_view(&root, grantscli::now_ms())?;
        let client = CLIENTS
            .iter()
            .find(|c| c.id == self.client)
            .ok_or_else(refused)?;
        let actor = format!("mcp:{}", client.id);
        let mut tools = view
            .tools
            .iter()
            .filter(|t| t.actor.as_ref() == Some(&actor));
        let tool = tools.next().ok_or_else(refused)?;
        if tools.next().is_some()
            || tool.id != self.tool
            || tool.label != client.id
            || tool.source == "oauth"
            || tool.client.is_some()
        {
            return Err(refused());
        }
        let inspection = inspect(&root, &view.tools).ok_or_else(refused)?;
        let agent = inspection
            .agents
            .iter()
            .find(|a| a.tool == self.tool)
            .ok_or_else(refused)?;
        let [launch] = agent.saved.as_slice() else {
            return Err(refused());
        };
        if agent.unverified
            || launch.client != client.name
            || !matches!(launch.state.as_str(), "current" | "implicit")
            || launch.settings.source.is_some()
            || launch.program != std::env::current_exe().map_err(|_| refused())?
        {
            return Err(refused());
        }
        let machine = Machine::local_files();
        let mut locations = client.locations(&machine).into_iter().filter_map(|loc| {
            let path = loc.path?;
            let text = read(&path)?;
            let doc: serde_json::Value = match &loc.container {
                Container::Json(_) => serde_json::from_str(&text).ok()?,
                Container::Toml(_) => toml::from_str(&text).ok()?,
            };
            let group = match &loc.container {
                Container::Json(keys) => keys.iter().try_fold(&doc, |v, k| v.get(*k))?,
                Container::Toml(k) => doc.get(k)?,
            };
            let entry = Entry::from_json(group.get("engramma")?)?;
            Some((path, loc.container, text, entry))
        });
        let (path, container, text, mut entry) = locations.next().ok_or_else(refused)?;
        if locations.next().is_some() {
            return Err(refused());
        }
        let reg = GrantRegistry::open(&root).map_err(CliError::from_registry)?;
        let check = |entry| {
            saved(&root, &reg, client.name, entry)
                .filter(|(id, l)| {
                    id == &actor && l.state == launch.state && l.program == launch.program
                })
                .map(|(_, l)| l.settings)
                .ok_or_else(refused)
        };
        let before = check(entry.clone())?;
        if before != launch.settings {
            return Err(refused());
        }
        let mut cells = before.cells.clone();
        let mut write = before.write.clone();
        let mut edits = false;
        let mut proposals = false;
        let mut hash = blake3::Hasher::new();
        for g in view
            .grants
            .iter()
            .filter(|g| g.in_force && g.subject == self.tool)
        {
            let Some(cell) = &g.cell else {
                // on every cell: what it opens is in `reaches`
                hash.update(serde_json::to_string(g).map_err(|_| refused())?.as_bytes());
                continue;
            };
            if g.actions.iter().all(|a| a == "createcell") {
                continue;
            }
            if !engramma_core::grants::is_cell_name(cell) {
                return Err(refused());
            }
            let policy = super::super::write_of(&root, cell).ok_or_else(refused)?;
            hash.update(
                serde_json::to_string(&(g, &policy))
                    .map_err(|_| refused())?
                    .as_bytes(),
            );
            if !cells.contains(cell) {
                cells.push(cell.clone())
            }
            if g.actions.iter().any(|a| a == "propose") && policy != "off" {
                proposals = true;
                if !write.contains(cell) {
                    write.push(cell.clone())
                }
            }
            edits |= g
                .actions
                .iter()
                .any(|a| matches!(a.as_str(), "add" | "update" | "trash"));
        }
        if (self.direct && !edits && !before.direct)
            || (before.direct && !self.direct && !proposals)
        {
            return Err(refused());
        }
        if self.direct {
            write.clear()
        }
        let mut args = vec![];
        let mut iter = entry.args.iter();
        while let Some(arg) = iter.next() {
            match arg.as_str() {
                "--cells" | "--write" => {
                    iter.next().ok_or_else(refused)?;
                }
                "--direct" | FOLLOW => {}
                _ if arg.starts_with("--cells=") || arg.starts_with("--write=") => {}
                _ => args.push(arg.clone()),
            }
        }
        args.extend(["--cells".into(), cells.join(",")]);
        // the last restart it needs: what is given from now on is followed
        args.push(FOLLOW.into());
        if self.direct {
            args.push("--direct".into())
        } else if !write.is_empty() {
            args.extend(["--write".into(), write.join(",")]);
        }
        let output = patch(&text, &container, &entry, &args).ok_or_else(refused)?;
        entry.args = args;
        let after = check(entry)?;
        if after == before {
            return Err(refused());
        }
        let policy = reg.policy().map_err(CliError::from_registry)?;
        let now = grantscli::now_ms().max(policy.watermark_ms());
        let reaches = engramma_mcp::reachable(&root, &policy, &actor, now);
        hash.update(
            serde_json::to_string(&(&self.tool, &path, &text, &output, &reaches))
                .map_err(|_| refused())?
                .as_bytes(),
        );
        let review = hash.finalize().to_hex().to_string();
        let backup = if let Some(token) = self.review {
            if token != review {
                return Err(refused());
            }
            Some(replace(&path, &text, &output).ok_or_else(refused)?)
        } else {
            None
        };
        Ok(RepairResult {
            before,
            after,
            reaches,
            review,
            applied: backup.is_some(),
            backup,
        })
    }
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct LinkRequest {
    client: String,
    disconnect: bool,
    review: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct LinkResult {
    cell: String,
    affected: Vec<String>,
    review: String,
    applied: bool,
    backup: Option<String>,
}

impl LinkRequest {
    pub(crate) fn execute(self, root: &Path, cell: String) -> Result<LinkResult, CliError> {
        use super::super::{Wanted, identity, open_grants, plan};
        let _guard = LOCK.lock().map_err(|_| refused())?;
        let root = super::super::absolute(root);
        let machine = Machine::local_files();
        let client = CLIENTS
            .iter()
            .find(|c| c.id == self.client)
            .ok_or_else(refused)?;
        let mut seen = plan::see(client, &machine).ok_or_else(refused)?;
        // Local files only. Never invoke a third-party executable from the web app.
        seen.program = None;
        let locations = client.locations(&machine);
        let [loc] = locations.as_slice() else {
            return Err(refused());
        };
        if !seen.shadows.is_empty() || client.id == "claude-code" {
            return Err(refused());
        }
        let path = loc.path.as_deref().ok_or_else(refused)?;
        let snapshot = || -> Result<Option<String>, CliError> {
            match path.symlink_metadata() {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                _ => read(path).map(Some).ok_or_else(refused),
            }
        };
        let old = snapshot()?;
        if let (Some(text), Container::Json(keys)) = (&old, &loc.container) {
            let mut section = text.as_str();
            for key in *keys {
                let map = fields(section).ok_or_else(refused)?;
                let Some(next) = map.get(*key) else { break };
                section = next.get();
            }
            fields(section).ok_or_else(refused)?;
        }
        let grants = open_grants(&root)?;
        let fingerprint = || {
            grants
                .registry
                .lock()
                .map_err(|_| refused())?
                .fingerprint()
                .map_err(CliError::from_registry)
        };
        let stamp = fingerprint()?;
        let view = grantscli::grants_view(&root, grantscli::now_ms())?;
        let actor = format!("mcp:{}", client.id);
        let tools: Vec<_> = view
            .tools
            .iter()
            .filter(|t| t.label == client.id || t.actor.as_ref() == Some(&actor))
            .collect();
        let mut affected = Vec::new();
        if let [tool] = tools.as_slice() {
            if tool.source != "stdio"
                || tool.client.is_some()
                || tool.actor.as_ref() != Some(&actor)
                || tool.label != client.id
            {
                return Err(refused());
            }
            let inspection = inspect(&root, &view.tools).ok_or_else(refused)?;
            let agent = inspection
                .agents
                .iter()
                .find(|a| a.tool == tool.id)
                .ok_or_else(refused)?;
            if agent.unverified || inspection.incomplete {
                return Err(refused());
            }
            for g in view
                .grants
                .iter()
                .filter(|g| g.in_force && g.subject == tool.id)
            {
                affected.push(g.cell.clone().unwrap_or_else(|| "*".into()));
            }
            if self.disconnect {
                let [launch] = agent.saved.as_slice() else {
                    return Err(refused());
                };
                if launch.client != client.name
                    || !matches!(launch.state.as_str(), "current" | "implicit")
                    || seen.current.entry().and_then(Entry::actor).as_ref() != Some(&actor)
                {
                    return Err(refused());
                }
            } else if !agent.saved.is_empty() || !agent.sessions.is_empty() || !affected.is_empty()
            {
                return Err(refused());
            }
        } else if self.disconnect || !tools.is_empty() {
            return Err(refused());
        }
        if !self.disconnect && !matches!(seen.current, plan::Current::Missing) {
            return Err(refused());
        }
        let bin = std::env::current_exe().map_err(|_| refused())?;
        let review = blake3::hash(
            &serde_json::to_vec(&(
                client.id,
                self.disconnect,
                &root,
                path,
                &old,
                &stamp,
                &cell,
                &bin,
                &affected,
            ))
            .map_err(|_| refused())?,
        )
        .to_hex()
        .to_string();
        let applied = self.review.is_some();
        let mut backup = None;
        if let Some(token) = self.review {
            if token != review || fingerprint()? != stamp || snapshot()? != old {
                return Err(refused());
            }
            let copy = if self.disconnect {
                identity::revoke_reviewed(&grants, client.id, Some(&stamp))?;
                engramma_mcp::credential::revoke(&root, client.id).map_err(|_| refused())?;
                if snapshot()? != old {
                    return Err(refused());
                }
                plan::remove(&seen, &machine)
                    .map_err(|_| refused())?
                    .ok_or_else(refused)?
                    .backup
            } else {
                // Register an identity only. Do not finish a CLI consent plan.
                let wanted = Wanted {
                    credential_root: Some(root.clone()),
                    bin,
                    head: vec!["mcp".into(), "--root".into(), root.display().to_string()],
                    cells: vec![cell.clone()],
                    docs_cells: vec![],
                    propose: false,
                    distro: None,
                };
                {
                    let mut reg = grants.registry.lock().map_err(|_| refused())?;
                    reg.link_tool(client.id, "stdio", None, None, grants.signer.as_ref())
                        .map_err(CliError::from_registry)?;
                    engramma_mcp::credential::issue(&root, client.id, &reg)
                        .map_err(|_| refused())?;
                }
                if snapshot()? != old {
                    return Err(refused());
                }
                let written = plan::write(&seen, &machine, &wanted).map_err(|_| refused())?;
                if plan::read_current(client, &machine).entry()
                    != Some(&wanted.entry_for(client.id))
                {
                    return Err(refused());
                }
                written.backup
            };
            backup = copy.and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()));
        }
        Ok(LinkResult {
            cell,
            affected,
            review,
            applied,
            backup,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_argument_array_changes() {
        let entry = Entry {
            command: "/bin/engramma".into(),
            args: vec!["mcp".into()],
        };
        let args = vec!["mcp".into(), "--write".into(), "default".into()];
        let json = r#"{"n":9007199254740993, "servers":{"engramma":{"args":["mcp"],"command":"/bin/engramma","env":{"keep":"yes"}}}}"#;
        assert_eq!(
            patch(json, &Container::Json(&["servers"]), &entry, &args),
            Some(json.replace("[\"mcp\"]", "[\"mcp\",\"--write\",\"default\"]"))
        );
        assert!(fields(r#"{"args":[],"args":[]}"#).is_none());
        let opencode = r#"{"mcp":{"engramma":{"command":["/bin/engramma","mcp"],"enabled":true}}}"#;
        assert_eq!(
            patch(opencode, &Container::Json(&["mcp"]), &entry, &args),
            Some(opencode.replace(",\"mcp\"]", ",\"mcp\",\"--write\",\"default\"]"))
        );
        let toml =
            "# keep\n[mcp_servers.engramma]\nargs = ['mcp'] # keep\ncommand = '/bin/engramma'\n";
        let result =
            patch(toml, &Container::Toml("mcp_servers"), &entry, &args).expect("TOML array");
        assert!(result.starts_with("# keep\n[mcp_servers.engramma]\nargs = ["));
        assert!(result.ends_with("] # keep\ncommand = '/bin/engramma'\n"));
        let doc: serde_json::Value = toml::from_str(&result).expect("parseable");
        assert_eq!(
            Entry::from_json(&doc["mcp_servers"]["engramma"])
                .expect("entry")
                .args,
            args
        );
    }
    #[test]
    fn changed_and_linked_files_are_not_replaced() {
        let dir = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .expect("tempdir");
        let path = dir.path().join("config");
        fs::write(&path, "changed").expect("fixture");
        assert!(replace(&path, "original", "new").is_none());
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&path, &link).expect("link");
        assert!(replace(&link, "changed", "new").is_none());
        assert_eq!(read(&path).as_deref(), Some("changed"));
        assert_eq!(fs::read_dir(dir.path()).expect("entries").count(), 2);
        let backup = replace(&path, "changed", "new").expect("backup");
        assert_eq!(read(&dir.path().join(backup)).as_deref(), Some("changed"));
        assert_eq!(read(&path).as_deref(), Some("new"));
    }
}
