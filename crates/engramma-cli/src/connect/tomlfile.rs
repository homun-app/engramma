// SPDX-License-Identifier: Apache-2.0

//! v0.7.0.2: the surgical write of a client's TOML file — Codex's
//! `~/.codex/config.toml` (which the ChatGPT app reads too) when the Codex
//! CLI is not there, and Grok's `~/.grok/config.toml`. Only the
//! `[<table>.engramma]` entry moves: the comments, the order and the
//! spacing of everything else stay as they were (`toml_edit` keeps them).
//! The write is the JSON files' (`jsonfile.rs`): the copy `<file>.bak`
//! first, then a temporary file in the real folder renamed over the old.

use std::io;
use std::path::{Path, PathBuf};

use toml_edit::{Array, DocumentMut, Item, Table, value};

use super::entry::Entry;
use super::jsonfile::{Shape, mode_of, real_target, sibling, sync_dir, write_whole};

/// A TOML file as read, and the document to write back.
pub struct TomlFile {
    pub path: PathBuf,
    /// The text as it was; `None` when the file was not there.
    pub original: Option<String>,
    doc: DocumentMut,
    shape: Shape,
}

impl TomlFile {
    /// Read it: a file that is not there is an empty document; one that is
    /// not UTF-8 or not TOML is an error, and nothing is written over it.
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = match std::fs::read(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(format!("cannot be read: {e}")),
            Ok(bytes) => Some(String::from_utf8(bytes).map_err(|_| "is not UTF-8".to_string())?),
        };
        let (shape, body) = text.as_deref().map(Shape::of).unwrap_or_default();
        let doc = match &text {
            Some(_) => body
                .parse::<DocumentMut>()
                .map_err(|e| format!("is not valid TOML ({})", e.to_string().trim()))?,
            None => DocumentMut::new(),
        };
        Ok(Self {
            path: path.to_path_buf(),
            original: text.clone(),
            doc,
            shape,
        })
    }

    /// Set `[<table>.<name>]` to the entry — the whole entry, what was
    /// under the name before goes (an `url`, an `enabled`, the tools'
    /// tables): it is the entry connect writes, nothing of the old one.
    pub fn set(&mut self, table: &str, name: &str, entry: &Entry) -> Result<(), String> {
        let servers = self.servers(table)?;
        let mut t = Table::new();
        t.insert("command", value(entry.command.clone()));
        let mut args = Array::new();
        for a in &entry.args {
            args.push(a.as_str());
        }
        t.insert("args", value(args));
        servers.insert(name, Item::Table(t));
        Ok(())
    }

    /// Take `[<table>.<name>]` away. Back comes whether it was there.
    pub fn remove(&mut self, table: &str, name: &str) -> bool {
        self.doc
            .get_mut(table)
            .and_then(Item::as_table_like_mut)
            .and_then(|t| t.remove(name))
            .is_some()
    }

    /// The servers' table, made when it is not there; an error when the
    /// name holds something that is not a table.
    fn servers(&mut self, table: &str) -> Result<&mut Table, String> {
        let item = self.doc.entry(table).or_insert_with(|| {
            let mut t = Table::new();
            // `[mcp_servers.engramma]` alone, not an empty `[mcp_servers]`
            t.set_implicit(true);
            Item::Table(t)
        });
        // an inline table (`mcp_servers = { … }`) becomes a table of its own
        if let Some(inline) = item.as_inline_table().cloned() {
            *item = Item::Table(inline.into_table());
        }
        item.as_table_mut()
            .ok_or_else(|| format!("`{table}` is not a table"))
    }

    /// The text to write.
    pub fn render(&self) -> String {
        self.shape.apply(&self.doc.to_string())
    }

    /// Whether the file was there when read.
    pub fn exists(&self) -> bool {
        self.original.is_some()
    }

    /// Write it: the copy first, when the file was there, then the whole
    /// file at once. Back comes the copy's path.
    pub fn write(&self) -> io::Result<Option<PathBuf>> {
        let backup = self.exists().then(|| sibling(&self.path, ".bak"));
        if let Some(b) = &backup {
            std::fs::copy(&self.path, b)?;
        }
        // a client found by its folder has one; a file of its own may not
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let target = real_target(&self.path)?;
        let dir = target
            .parent()
            .ok_or_else(|| io::Error::other("a file without a folder"))?;
        let tmp = dir.join(format!(
            ".{}.{}.tmp",
            target
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            std::process::id()
        ));
        if let Err(e) = write_whole(&tmp, self.render().as_bytes(), mode_of(&self.path)) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        if let Err(e) = std::fs::rename(&tmp, &target) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        sync_dir(dir);
        Ok(backup)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(actor: &str) -> Entry {
        Entry {
            command: "/bin/engramma".into(),
            args: vec![
                "mcp".into(),
                "--cells".into(),
                "default".into(),
                "--actor".into(),
                actor.into(),
            ],
        }
    }

    fn dir() -> tempfile::TempDir {
        tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .expect(/* t */ "a folder")
    }

    const CODEX: &str = "# my Codex\nmodel = \"gpt-5\"\n\n[mcp_servers.playwright]\ncommand = \"npx\" # the browser\nargs = [\"@playwright/mcp\"]\n\n[mcp_servers.engramma]\nenabled = true\nurl = \"https://old.example/mcp\"\n\n[mcp_servers.engramma.tools.search]\napproval = \"auto\"\n\n[profiles.fast]\nmodel = \"gpt-5-mini\"\n";

    #[test]
    fn only_the_entry_moves_and_the_rest_stays_as_written() {
        let d = dir();
        let path = d.path().join("config.toml");
        std::fs::write(&path, CODEX).unwrap(/* t */);
        let mut f = TomlFile::load(&path).unwrap(/* t */);
        f.set("mcp_servers", "engramma", &entry("codex")).unwrap(/* t */);
        let backup = f.write().unwrap(/* t */);
        assert_eq!(backup, Some(sibling(&path, ".bak")));
        assert_eq!(
            std::fs::read_to_string(sibling(&path, ".bak")).unwrap(/* t */),
            CODEX
        );
        let after = std::fs::read_to_string(&path).unwrap(/* t */);
        // the rest, byte for byte: comments, order, the other tables
        assert!(after.starts_with("# my Codex\nmodel = \"gpt-5\"\n\n[mcp_servers.playwright]\ncommand = \"npx\" # the browser\n"), "{after}");
        assert!(
            after.contains("[profiles.fast]\nmodel = \"gpt-5-mini\"\n"),
            "{after}"
        );
        // the entry: the one connect writes, nothing of the old
        let v: toml::Value = toml::from_str(&after).unwrap(/* t */);
        let e = &v["mcp_servers"]["engramma"];
        assert_eq!(e["command"].as_str(), Some("/bin/engramma"));
        assert_eq!(
            e["args"].as_array().unwrap(/* t */).last().and_then(|a| a.as_str()),
            Some("codex")
        );
        assert!(e.get("url").is_none() && e.get("enabled").is_none() && e.get("tools").is_none());
        // and it goes away
        let mut f = TomlFile::load(&path).unwrap(/* t */);
        assert!(f.remove("mcp_servers", "engramma"));
        f.write().unwrap(/* t */);
        let after = std::fs::read_to_string(&path).unwrap(/* t */);
        assert!(!after.contains("engramma"), "{after}");
        assert!(after.contains("[mcp_servers.playwright]"), "{after}");
    }

    #[test]
    fn a_file_that_is_not_there_is_born_with_the_entry_alone() {
        let d = dir();
        let path = d.path().join(".grok").join("config.toml");
        let mut f = TomlFile::load(&path).unwrap(/* t */);
        assert!(!f.exists());
        f.set("mcp_servers", "engramma", &entry("grok")).unwrap(/* t */);
        assert_eq!(f.write().unwrap(/* t */), None, "no copy of nothing");
        let after = std::fs::read_to_string(&path).unwrap(/* t */);
        assert!(after.starts_with("[mcp_servers.engramma]\n"), "{after}");
    }

    #[test]
    fn a_file_written_on_windows_keeps_its_bom_and_its_lines() {
        let d = dir();
        let path = d.path().join("config.toml");
        std::fs::write(&path, "\u{feff}model = \"o4\"\r\n\r\n[mcp_servers.other]\r\ncommand = \"x\"\r\n").unwrap(/* t */);
        let mut doc = TomlFile::load(&path).unwrap(/* t */);
        doc.set("mcp_servers", "engramma", &entry("codex-windows")).unwrap(/* t */);
        doc.write().unwrap(/* t */);
        let text = std::fs::read_to_string(&path).unwrap(/* t */);
        assert!(text.starts_with('\u{feff}'), "{text:?}");
        assert!(!text.replace("\r\n", "").contains('\n'), "{text:?}");
        assert!(text.contains("[mcp_servers.engramma]\r\n"), "{text:?}");
        assert!(text.contains("model = \"o4\"\r\n"), "{text:?}");
    }

    #[test]
    fn a_file_that_is_not_toml_is_refused() {
        let d = dir();
        let path = d.path().join("config.toml");
        std::fs::write(&path, "[mcp_servers\nbroken").unwrap(/* t */);
        let err = TomlFile::load(&path).err().expect(/* t */ "refused");
        assert!(err.starts_with("is not valid TOML"), "{err}");
        // a name that is not a table is refused too
        std::fs::write(&path, "mcp_servers = 3\n").unwrap(/* t */);
        let mut f = TomlFile::load(&path).unwrap(/* t */);
        assert!(f.set("mcp_servers", "engramma", &entry("codex")).is_err());
    }
}
