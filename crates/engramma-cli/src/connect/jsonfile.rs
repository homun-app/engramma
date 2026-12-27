// SPDX-License-Identifier: Apache-2.0

//! v0.7.0.1: the surgical write of a client's JSON configuration. One key
//! of one container is touched — here the `engramma` entry, under the
//! container of the servers — and everything else stays: the same values,
//! in the same order (`serde_json` keeps the order of the keys in this
//! binary), with the file's own indentation and its last newline.
//!
//! Before the write, a copy `<file>.bak`. The write is whole or nothing: a
//! temporary file in the folder of the real one, then `rename` over it. A
//! symlink is followed — the symlink stays, the file it points to changes —
//! and the copy sits where the person looks, beside the symlink.
//!
//! A file that is not JSON is never rewritten: a comment, a trailing comma,
//! a cut end. `load` says so, and the caller says it to the person, with
//! the block to paste by hand.

use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

/// Why a file could not be read as the client's.
#[derive(Debug)]
pub enum ReadError {
    /// It cannot be read at all.
    Io(std::io::Error),
    /// It is there and is not JSON: the parser's words.
    NotJson(String),
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReadError::Io(e) => write!(f, "{e}"),
            ReadError::NotJson(e) => write!(f, "not plain JSON ({e})"),
        }
    }
}

/// A configuration file as connect holds it: the value, and the way it was
/// written.
#[derive(Debug)]
pub struct JsonFile {
    /// Where the client looks for it (a symlink included).
    pub path: PathBuf,
    /// The text as it was; `None` when the file was not there.
    pub original: Option<String>,
    /// The whole document.
    pub value: Value,
    indent: String,
    newline: bool,
    shape: Shape,
    /// Read past its comments: to look at, never to write back.
    commented: bool,
}

/// v0.7.2: how a file ends its lines and whether it opens with a BOM — as
/// an editor on Windows may write it. Written back the same: a file of
/// `\r\n` lines does not come out with a mix.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Shape {
    bom: bool,
    crlf: bool,
}

const BOM: char = '\u{feff}';

impl Shape {
    /// The shape of a text, and the text without its BOM.
    pub(crate) fn of(text: &str) -> (Self, &str) {
        let (bom, rest) = match text.strip_prefix(BOM) {
            Some(rest) => (true, rest),
            None => (false, text),
        };
        (
            Self {
                bom,
                crlf: rest.contains("\r\n"),
            },
            rest,
        )
    }

    /// A text written with `\n` lines, in this shape.
    pub(crate) fn apply(self, text: &str) -> String {
        let mut out = String::with_capacity(text.len() + 64);
        if self.bom {
            out.push(BOM);
        }
        if self.crlf {
            out.push_str(&text.replace("\r\n", "\n").replace('\n', "\r\n"));
        } else {
            out.push_str(text);
        }
        out
    }
}

/// The name of the kind of a JSON value, for the words.
pub fn kind(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "a boolean",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "an array",
        Value::Object(_) => "an object",
    }
}

impl JsonFile {
    /// Read the file at `path`. A missing file is an empty document (the
    /// caller tells a missing file from an empty one by `original`).
    pub fn load(path: &Path) -> Result<Self, ReadError> {
        Self::read(path, false)
    }

    /// The same for a client whose configuration may hold comments and
    /// trailing commas (JSONC): what it says is read. It is to look at — a
    /// write would lose the comments, and [`Self::write`] refuses.
    pub fn look(path: &Path) -> Result<Self, ReadError> {
        Self::read(path, true)
    }

    fn read(path: &Path, commented: bool) -> Result<Self, ReadError> {
        match std::fs::read(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::fresh(path)),
            Err(e) => Err(ReadError::Io(e)),
            Ok(bytes) => {
                let text = String::from_utf8(bytes)
                    .map_err(|_| ReadError::NotJson("not UTF-8".to_string()))?;
                let (shape, body) = Shape::of(&text);
                let value = if commented {
                    serde_json::from_str(&without_comments(body))
                } else {
                    serde_json::from_str(body)
                }
                .map_err(|e| ReadError::NotJson(e.to_string()))?;
                let indent = indent_of(body);
                let newline = body.ends_with('\n');
                Ok(Self {
                    path: path.to_path_buf(),
                    original: Some(text.clone()),
                    value,
                    indent,
                    newline,
                    shape,
                    commented,
                })
            }
        }
    }

    fn fresh(path: &Path) -> Self {
        Self {
            path: path.to_path_buf(),
            original: None,
            value: Value::Object(Map::new()),
            indent: "  ".to_string(),
            newline: true,
            shape: Shape::default(),
            commented: false,
        }
    }

    /// Whether the file was there.
    pub fn exists(&self) -> bool {
        self.original.is_some()
    }

    /// The value at a path of keys.
    pub fn get(&self, keys: &[&str]) -> Option<&Value> {
        let mut v = &self.value;
        for k in keys {
            v = v.as_object()?.get(*k)?;
        }
        Some(v)
    }

    /// Whether `keys` can hold an entry: the document is an object, and so
    /// is every key on the way (the ones missing will be created).
    pub fn container_ok(&self, keys: &[&str]) -> Result<(), String> {
        if !self.value.is_object() {
            return Err(format!(
                "its top level is {}, not an object",
                kind(&self.value)
            ));
        }
        let mut v = &self.value;
        for (i, k) in keys.iter().enumerate() {
            match v.as_object().and_then(|o| o.get(*k)) {
                None => return Ok(()),
                Some(next) if next.is_object() => v = next,
                Some(other) => {
                    return Err(format!(
                        "`{}` is {}, not an object",
                        keys[..=i].join("."),
                        kind(other)
                    ));
                }
            }
        }
        Ok(())
    }

    /// Put `value` under `key` of `keys`, creating the containers on the
    /// way. Refused when something that is not an object is in the way: the
    /// document is not the client's, and nothing of it is touched.
    pub fn set(&mut self, keys: &[&str], key: &str, value: Value) -> Result<(), String> {
        self.container_ok(keys)?;
        let mut v = &mut self.value;
        for k in keys {
            let obj = v
                .as_object_mut()
                .expect(/* checked */ "an object on the way");
            v = obj.entry(*k).or_insert_with(|| Value::Object(Map::new()));
        }
        v.as_object_mut()
            .expect(/* checked */ "the container is an object")
            .insert(key.to_string(), value);
        Ok(())
    }

    /// Take `key` away from `keys`: `false` when it was not there.
    pub fn remove(&mut self, keys: &[&str], key: &str) -> bool {
        let mut v = &mut self.value;
        for k in keys {
            let Some(obj) = v.as_object_mut() else {
                return false;
            };
            let Some(next) = obj.get_mut(*k) else {
                return false;
            };
            v = next;
        }
        v.as_object_mut()
            .is_some_and(|obj| obj.remove(key).is_some())
    }

    /// The document as it will be written.
    pub fn render(&self) -> String {
        let mut out = Vec::new();
        let mut ser = serde_json::Serializer::with_formatter(
            &mut out,
            serde_json::ser::PrettyFormatter::with_indent(self.indent.as_bytes()),
        );
        use serde::Serialize as _;
        self.value
            .serialize(&mut ser)
            .expect(/* t */ "a value that was read serializes");
        let mut text = String::from_utf8(out).expect(/* t */ "serde_json writes UTF-8");
        if self.newline {
            text.push('\n');
        }
        self.shape.apply(&text)
    }

    /// Write the document. The copy first, when the file was there; then
    /// the whole file at once. Back comes the copy's path.
    pub fn write(&self) -> io::Result<Option<PathBuf>> {
        self.may_write()?;
        write_beside(
            &self.path,
            self.original.as_deref(),
            self.render().as_bytes(),
        )
    }

    /// Write the document and leave the copy as it is: there is one of an
    /// earlier moment of this run, and it is the one to keep. `before` is the
    /// mode the file had then: what goes back in it is read by no more
    /// people than it was.
    pub fn write_again(&self, before: Option<u32>) -> io::Result<()> {
        self.may_write()?;
        put_beside(
            &self.path,
            self.original.as_deref(),
            self.render().as_bytes(),
            Some(before.unwrap_or(0o600)),
        )
    }

    fn may_write(&self) -> io::Result<()> {
        if self.commented {
            return Err(io::Error::other("it may hold comments, and stays"));
        }
        Ok(())
    }
}

/// A JSONC text as plain JSON: spaces in place of the comments and of the
/// commas before a closing bracket, so an error still names the right line
/// and column. What is inside a string stays; a comment that does not end
/// stays too, and the parser refuses it.
fn without_comments(text: &str) -> String {
    let mut out: Vec<char> = text.chars().collect();
    // where the last comma is, while only blanks and comments follow it —
    // one that comes after a value: `[,]` is an error in JSONC too
    let mut comma = None;
    let mut value = false;
    let mut at = 0;
    while at < out.len() {
        let end = match (out[at], out.get(at + 1)) {
            ('"', _) => {
                comma = None;
                value = true;
                at += 1;
                while at < out.len() && out[at] != '"' {
                    at += if out[at] == '\\' { 2 } else { 1 };
                }
                at += 1;
                continue;
            }
            ('/', Some('/')) => (at..out.len())
                .find(|&i| matches!(out[i], '\n' | '\r'))
                .unwrap_or(out.len()),
            ('/', Some('*')) => {
                let Some(close) =
                    (at + 2..out.len()).find(|&i| out[i] == '*' && out.get(i + 1) == Some(&'/'))
                else {
                    break;
                };
                close + 2
            }
            (c, _) => {
                match c {
                    ',' => {
                        comma = value.then_some(at);
                        value = false;
                    }
                    '}' | ']' => {
                        if let Some(comma) = comma.take() {
                            out[comma] = ' ';
                        }
                        value = true;
                    }
                    c if c.is_whitespace() => {}
                    c => {
                        comma = None;
                        value = !matches!(c, '[' | '{' | ':');
                    }
                }
                at += 1;
                continue;
            }
        };
        for c in &mut out[at..end] {
            if !matches!(*c, '\n' | '\r') {
                *c = ' ';
            }
        }
        at = end;
    }
    out.into_iter().collect()
}

/// The indentation of a text: that of its first indented line; two spaces
/// for a file that has none.
fn indent_of(text: &str) -> String {
    for line in text.lines().skip(1) {
        let trimmed = line.trim_start();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.len() < line.len() {
            return line[..line.len() - trimmed.len()].to_string();
        }
    }
    "  ".to_string()
}

/// A path beside another: the same, with a suffix.
pub fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_os_string();
    s.push(suffix);
    PathBuf::from(s)
}

/// The copy of a client's file before it changes: `<file>.bak`. On Windows
/// a copy would take the access list of the folder, wider perhaps than the
/// one of the file: it is born for the owner alone, whole, and only then
/// takes the place of the copy of before. A file that IS its own `.bak`,
/// through a link, has no room for a copy: refused.
pub(crate) fn copy_beside(path: &Path) -> io::Result<PathBuf> {
    let backup = sibling(path, ".bak");
    if std::fs::canonicalize(&backup).is_ok_and(|b| real_target(path).is_ok_and(|p| p == b)) {
        return Err(io::Error::other(format!(
            "its copy would be the file itself ({})",
            backup.display()
        )));
    }
    #[cfg(not(windows))]
    std::fs::copy(path, &backup)?;
    #[cfg(windows)]
    {
        let bytes = std::fs::read(path)?;
        let tmp = sibling(path, &format!(".bak.{}.tmp", std::process::id()));
        born(&tmp, &bytes, Some(0o600))?;
        std::fs::rename(&tmp, &backup).inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })?;
    }
    Ok(backup)
}

/// A temporary file written whole; what a failure leaves goes — unless the
/// file was there before, and is somebody else's.
fn born(tmp: &Path, bytes: &[u8], mode: Option<u32>) -> io::Result<()> {
    write_whole(tmp, bytes, mode).inspect_err(|e| {
        if e.kind() != io::ErrorKind::AlreadyExists {
            let _ = std::fs::remove_file(tmp);
        }
    })
}

/// The write of a client's file, read before as `original`: the copy first,
/// when it was there; then the whole file at once, through a temporary one
/// in its real folder. The new file keeps who may read the old one — its
/// mode on Unix, its access list on Windows. A file the client changed in
/// the meantime is left as the client wrote it. Back comes the copy's path.
pub(crate) fn write_beside(
    path: &Path,
    original: Option<&str>,
    bytes: &[u8],
) -> io::Result<Option<PathBuf>> {
    let backup = original.map(|_| copy_beside(path)).transpose()?;
    put_beside(path, original, bytes, None)?;
    Ok(backup)
}

/// The write alone, with no copy; `most` is the widest mode the file may
/// take (`None`: the one it has, or the usual one when it is not there).
pub(crate) fn put_beside(
    path: &Path,
    original: Option<&str>,
    bytes: &[u8],
    most: Option<u32>,
) -> io::Result<()> {
    // a client found by its folder has one; a file of its own may not
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let target = real_target(path)?;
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
    // on Windows what will take the access list of the old file is for the
    // owner alone until it does
    let mode = if cfg!(windows) {
        original.map(|_| 0o600)
    } else {
        mode_of(path)
    };
    let mode = match (mode, most) {
        (Some(mode), Some(most)) => Some(mode & most),
        (mode, most) => mode.or(most),
    };
    born(&tmp, bytes, mode)?;
    let now = match std::fs::read(&target) {
        Ok(now) => Ok(Some(now)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    };
    let put = now.and_then(|now| {
        if now.as_deref() != original.map(str::as_bytes) {
            return Err(io::Error::other(
                "it changed while connect was writing it: run the command again",
            ));
        }
        #[cfg(windows)]
        if original.is_some() {
            return super::replace::over(&target, &tmp);
        }
        std::fs::rename(&tmp, &target)
    });
    if let Err(e) = put {
        // with no file in its place, the temporary one is the only whole one
        if original.is_none() || target.exists() {
            let _ = std::fs::remove_file(&tmp);
        }
        return Err(e);
    }
    sync_dir(dir);
    Ok(())
}

/// Where the bytes of `path` really go: through the symlinks (a dangling
/// one included) to the file; a file that is not there yet, in its real
/// folder.
pub(crate) fn real_target(path: &Path) -> io::Result<PathBuf> {
    let mut cur = path.to_path_buf();
    for _ in 0..16 {
        // a dangling symlink is followed too: its file is about to be born
        let linked = match std::fs::symlink_metadata(&cur) {
            Ok(meta) if meta.file_type().is_symlink() => std::fs::read_link(&cur)?,
            Ok(_) | Err(_) => break,
        };
        cur = if linked.is_absolute() {
            linked
        } else {
            cur.parent().unwrap_or(Path::new(".")).join(linked)
        };
    }
    if cur.exists() {
        return std::fs::canonicalize(&cur);
    }
    let parent = cur
        .parent()
        .ok_or_else(|| io::Error::other("a file without a folder"))?;
    Ok(std::fs::canonicalize(parent)?
        .join(cur.file_name().ok_or_else(|| io::Error::other("no name"))?))
}

/// The permissions of `path` when it is there: the file that replaces it
/// keeps them. On Windows there are none to read this way.
pub(crate) fn mode_of(path: &Path) -> Option<u32> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::metadata(path)
            .ok()
            .map(|m| m.permissions().mode() & 0o777)
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        None
    }
}

/// A file written whole: created, filled, flushed to the disk, with the
/// permissions of the one it replaces (a new file gets the usual ones).
/// Also the write of the root's own files (v0.7.0.1: the cache of the
/// update check, with a mode of its own).
///
/// A mode for the owner alone (`Some`, without a bit for group or others)
/// names a secret: that file is private from its birth on every system —
/// through `engramma_core::private::create_new`, which on Windows gives it
/// an access list of its own — and on Unix it then takes exactly that
/// mode. Anything else is created as it always was.
pub(crate) fn write_whole(tmp: &Path, bytes: &[u8], mode: Option<u32>) -> io::Result<()> {
    let owner_alone = mode.is_some_and(|mode| mode & 0o077 == 0);
    let mut file = if owner_alone {
        engramma_core::private::create_new(tmp)?
    } else {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(mode.unwrap_or(0o644));
        }
        options.open(tmp)?
    };
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    #[cfg(unix)]
    if let Some(mode) = mode {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(tmp, std::fs::Permissions::from_mode(mode))?;
    }
    Ok(())
}

/// What a rename leaves for the folder to remember: said when it cannot.
/// On Windows a folder is not opened as a file — nothing is asked of it
/// there, and the rename stays what it was.
pub(crate) fn sync_dir(dir: &Path) {
    #[cfg(unix)]
    let _ = std::fs::File::open(dir).and_then(|d| d.sync_all());
    #[cfg(not(unix))]
    let _ = dir;
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn dir() -> tempfile::TempDir {
        tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .expect(/* t */ "a folder")
    }

    #[test]
    fn comments_are_read_past_and_strings_are_not() {
        let read = |text: &str| serde_json::from_str::<Value>(&without_comments(text)).ok();
        for (text, value) in [
            (
                "// à la main\n{\"a\": \"x // y /* z */ \\\" // \", /* , */ }",
                serde_json::json!({"a": "x // y /* z */ \" // "}),
            ),
            (
                "{\"a\": [1, 2, // two\n ], \"b\": \",}\",}",
                serde_json::json!({"a": [1, 2], "b": ",}"}),
            ),
            ("{ // old Mac\r\"a\": 1}", serde_json::json!({"a": 1})),
            ("{\"a\": \"\\\\\"} // end", serde_json::json!({"a": "\\"})),
        ] {
            assert_eq!(read(text), Some(value), "{text}");
        }
        // what is not JSONC is still refused, and never a panic
        for text in [
            "{\"a\": 1 /* open",
            "{\"a\": \"open",
            "{\"a\": \"\\",
            "{\"a\" / 1}",
            "[,]",
            "{,}",
            "[1,,]",
            "{\"a\":,}",
            "/",
            "",
        ] {
            assert_eq!(read(text), None, "{text}");
        }
        assert_eq!(without_comments("{} // é\n").chars().count(), 8);
    }

    /// Looked at past its comments, a file is not one to write.
    #[test]
    fn a_file_looked_at_is_never_written() {
        let dir = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .unwrap(/* t */);
        let path = dir.path().join("a.jsonc");
        std::fs::write(&path, "{ // mine\n}").unwrap(/* t */);
        assert!(JsonFile::load(&path).is_err());
        let doc = JsonFile::look(&path).unwrap(/* t */);
        assert!(doc.write().is_err() && doc.write_again(None).is_err());
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(/* t */),
            "{ // mine\n}"
        );
    }

    #[test]
    fn the_document_keeps_its_order_its_indentation_and_its_last_newline() {
        let d = dir();
        let file = d.path().join("mcp.json");
        std::fs::write(&file, "{\n    \"b\": {\"x\": 1},\n    \"a\": [true, null]\n}").unwrap(/* t */);
        let mut doc = JsonFile::load(&file).unwrap(/* t */);
        doc.set(&["servers"], "engramma", json!({"command": "/bin/e"}))
            .unwrap(/* t */);
        assert_eq!(
            doc.render(),
            "{\n    \"b\": {\n        \"x\": 1\n    },\n    \"a\": [\n        true,\n        null\n    ],\n    \"servers\": {\n        \"engramma\": {\n            \"command\": \"/bin/e\"\n        }\n    }\n}"
        );
        assert!(doc.remove(&["servers"], "engramma"));
        assert!(!doc.remove(&["servers"], "engramma"));
        assert!(!doc.remove(&["nope"], "x"));
    }

    #[test]
    fn a_file_that_is_not_json_is_said_and_never_loaded() {
        let d = dir();
        let file = d.path().join("config.json");
        std::fs::write(&file, "{\n  // mine\n}\n").unwrap(/* t */);
        let err = JsonFile::load(&file).expect_err(/* t */ "not JSON");
        assert!(matches!(err, ReadError::NotJson(_)), "{err}");
        assert!(err.to_string().contains("not plain JSON"), "{err}");
        std::fs::write(&file, "{\"a\": 1,}").unwrap(/* t */);
        assert!(
            matches!(JsonFile::load(&file), Err(ReadError::NotJson(_))),
            "a trailing comma"
        );
    }

    #[test]
    fn what_is_not_an_object_on_the_way_is_refused() {
        let d = dir();
        let file = d.path().join("mcp.json");
        std::fs::write(&file, "[1, 2]").unwrap(/* t */);
        let mut doc = JsonFile::load(&file).unwrap(/* t */);
        let err = doc
            .set(&["mcpServers"], "engramma", Value::Null)
            .unwrap_err();
        assert!(err.contains("an array"), "{err}");
        std::fs::write(&file, "{\"mcpServers\": \"nope\"}").unwrap(/* t */);
        let mut doc = JsonFile::load(&file).unwrap(/* t */);
        let err = doc
            .set(&["mcpServers"], "engramma", Value::Null)
            .unwrap_err();
        assert!(err.contains("`mcpServers` is a string"), "{err}");
        assert_eq!(
            doc.render(),
            "{\n  \"mcpServers\": \"nope\"\n}",
            "nothing moved"
        );
    }

    /// The client wrote its file after connect had read it — or made it: what
    /// the client wrote stays, and no temporary does.
    #[test]
    fn what_the_client_wrote_in_the_meantime_stays() {
        let d = dir();
        let file = d.path().join("mcp.json");
        for before in [None, Some("{}")] {
            if let Some(text) = before {
                std::fs::write(&file, text).unwrap(/* t */);
            }
            let mut doc = JsonFile::load(&file).unwrap(/* t */);
            doc.set(&["mcpServers"], "engramma", json!({})).unwrap(/* t */);
            std::fs::write(&file, "{\"theirs\": 1}").unwrap(/* t */);
            let e = doc.write().expect_err(/* t */ "a file that changed");
            assert!(e.to_string().contains("run the command again"), "{e}");
            assert_eq!(
                std::fs::read_to_string(&file).unwrap(/* t */),
                "{\"theirs\": 1}"
            );
            assert!(
                std::fs::read_dir(d.path())
                    .unwrap(/* t */)
                    .all(|f| !f.unwrap(/* t */).path().display().to_string().ends_with(".tmp"))
            );
            std::fs::remove_file(&file).unwrap(/* t */);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_file_that_is_its_own_copy_is_refused() {
        let d = dir();
        let file = d.path().join("mcp.json");
        let real = d.path().join("mcp.json.bak");
        std::fs::write(&real, "{}").unwrap(/* t */);
        std::os::unix::fs::symlink(&real, &file).unwrap(/* t */);
        let mut doc = JsonFile::load(&file).unwrap(/* t */);
        doc.set(&["mcpServers"], "engramma", json!({})).unwrap(/* t */);
        assert!(doc.write().is_err());
        assert_eq!(std::fs::read_to_string(&real).unwrap(/* t */), "{}");
    }

    #[test]
    fn a_missing_file_is_an_empty_document_and_writes_new() {
        let d = dir();
        let file = d.path().join("new.json");
        let mut doc = JsonFile::load(&file).unwrap(/* t */);
        assert!(!doc.exists());
        doc.set(&["mcpServers"], "engramma", json!({"command": "/bin/e", "args": []}))
            .unwrap(/* t */);
        assert_eq!(doc.write().unwrap(/* t */), None, "nothing to copy");
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(/* t */),
            "{\n  \"mcpServers\": {\n    \"engramma\": {\n      \"command\": \"/bin/e\",\n      \"args\": []\n    }\n  }\n}\n"
        );
    }

    #[test]
    fn the_write_copies_first_and_follows_a_symlink() {
        use std::os::unix::fs::PermissionsExt as _;
        let d = dir();
        let home = d.path().join("home");
        std::fs::create_dir_all(&home).unwrap(/* t */);
        let real_dir = d.path().join("elsewhere");
        std::fs::create_dir_all(&real_dir).unwrap(/* t */);
        let real = real_dir.join("config.json");
        let original = "{\n  \"mcpServers\": {\"other\": {}}\n}\n";
        std::fs::write(&real, original).unwrap(/* t */);
        let link = home.join("config.json");
        std::os::unix::fs::symlink(&real, &link).unwrap(/* t */);
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o600)).unwrap(/* t */);
        let mut doc = JsonFile::load(&link).unwrap(/* t */);
        doc.set(&["mcpServers"], "engramma", json!({"command": "/bin/e"}))
            .unwrap(/* t */);
        let backup = doc.write().unwrap(/* t */).expect(/* t */ "the copy");
        assert_eq!(backup, home.join("config.json.bak"));
        assert_eq!(std::fs::read_to_string(&backup).unwrap(/* t */), original);
        assert!(std::fs::symlink_metadata(&link).unwrap(/* t */).file_type().is_symlink());
        let text = std::fs::read_to_string(&real).unwrap(/* t */);
        assert!(
            text.starts_with("{\n  \"mcpServers\": {\n    \"other\": {},\n    \"engramma\""),
            "{text}"
        );
        assert_eq!(
            std::fs::metadata(&real).unwrap(/* t */).permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(
            std::fs::read_dir(&real_dir).unwrap(/* t */).count(),
            1,
            "no temporary stays"
        );
    }
}
