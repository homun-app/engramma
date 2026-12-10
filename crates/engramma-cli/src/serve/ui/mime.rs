// SPDX-License-Identifier: Apache-2.0

//! v0.7.1: the MIME type of a file of the interface, by the extension of
//! its name — the table `build.rs` reads. The mime of every file of
//! `app/dist/` is decided THERE, at build time, and written into the
//! table the binary bakes: under `nosniff` a wrong type breaks a file
//! silently in the browser, and a new kind of file in the interface is a
//! decision, not a default. So an extension that is not in the table
//! fails THE BUILD ([`of`] says why; `build.rs` names the file).
//!
//! The file is compiled twice: by the build script, which decides, and by
//! the tests of the binary (`serve::ui`), which hold every row of the
//! table and its refusal — a function one can test from the binary is
//! one the build and the tests can never disagree on.

/// The MIME types, by extension: the only kinds of file the interface
/// may carry. Text is declared in UTF-8 — the build writes UTF-8, and a
/// browser told so never guesses. `woff2` is typed here, and no font can
/// load all the same: the server's CSP has no `font-src`, so a font falls
/// to `default-src 'none'` — a web font and the directive are one
/// decision, one commit.
const TABLE: &[(&str, &str)] = &[
    ("html", "text/html; charset=utf-8"),
    ("js", "text/javascript; charset=utf-8"),
    ("mjs", "text/javascript; charset=utf-8"),
    ("css", "text/css; charset=utf-8"),
    ("svg", "image/svg+xml"),
    ("woff2", "font/woff2"),
    ("png", "image/png"),
    ("json", "application/json"),
    ("ico", "image/x-icon"),
    ("webmanifest", "application/manifest+json"),
    ("txt", "text/plain; charset=utf-8"),
];

/// The MIME type of a file of the interface, by the extension of its
/// NAME — the extension after the last dot, in any case (`JS` is `js`).
/// `Err` says why, in English, for the build that fails on it: a name
/// that has no extension (a dotfile, a bare word), or one whose extension
/// is not in the table.
pub fn of(name: &str) -> Result<&'static str, &'static str> {
    // the extension after the last dot; a name that ends in the dot has
    // none, as a dotfile has none
    let extension = std::path::Path::new(name)
        .extension()
        .and_then(|extension| extension.to_str())
        .filter(|extension| !extension.is_empty())
        .ok_or("it has no extension")?;
    TABLE
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(extension))
        .map(|(_, mime)| *mime)
        .ok_or("its extension is not in the table of MIME types")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The table, as the build reads it: every extension it knows, and
    /// what a file of the interface with it is typed. A row added to the
    /// table is a row added here.
    #[test]
    fn every_extension_of_the_table_has_its_mime() {
        for (name, mime) in [
            ("index.html", "text/html; charset=utf-8"),
            ("index-abc123.js", "text/javascript; charset=utf-8"),
            ("index-abc123.mjs", "text/javascript; charset=utf-8"),
            ("index-def456.css", "text/css; charset=utf-8"),
            ("rail.svg", "image/svg+xml"),
            ("page.woff2", "font/woff2"),
            ("icon-192.png", "image/png"),
            ("manifest.json", "application/json"),
            ("favicon.ico", "image/x-icon"),
            ("site.webmanifest", "application/manifest+json"),
            ("humans.txt", "text/plain; charset=utf-8"),
        ] {
            assert_eq!(of(name), Ok(mime), "{name}");
        }
        // the table has no row these tests do not read
        assert_eq!(TABLE.len(), 11, "a new row is a decision: add it here too");
        // the case of an extension is not its identity; the LAST dot is
        // the one that counts
        assert_eq!(of("index.HTML"), Ok("text/html; charset=utf-8"));
        assert_eq!(of("index.min.JS"), Ok("text/javascript; charset=utf-8"));
    }

    /// The refusal, as the build fails on it: an extension the table does
    /// not know, and a name that has none.
    #[test]
    fn an_unknown_extension_is_refused() {
        for name in ["index.wasm", "font.woff", "archive.tar.gz", "x.jsx"] {
            assert_eq!(
                of(name),
                Err("its extension is not in the table of MIME types"),
                "{name}"
            );
        }
        for name in [".DS_Store", "LICENSE", "trailing."] {
            assert_eq!(of(name), Err("it has no extension"), "{name}");
        }
    }
}
