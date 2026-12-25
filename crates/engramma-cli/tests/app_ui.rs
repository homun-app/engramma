// SPDX-License-Identifier: Apache-2.0

//! v0.7.1: the interface of the app, inside the binary — the real binary
//! on the loopback, under a fake `HOME`, as `serve.rs` drives it. The
//! stage is `common/stage.rs` — the folder, the children that end or
//! serve, the loopback client — included by `#[path]`, as the other
//! helpers of that directory are; `serve.rs` keeps its own copy for now.
//! The binary serves what its build baked from `app/dist/`: the page at
//! every route of the app, its hashed files kept for good, everything
//! behind the session, under the CSP the API already answers with —
//! which does not move.
//!
//! A binary built without `app/dist/` carries no interface: the tests
//! that need one SKIP there, each with one line in the log
//! (`ENGRAMMA_APP_UI=0`, what the build script baked), as the model tests
//! skip under `ENGRAMMA_SKIP_MODEL_TESTS=1` — never a silent green, and
//! never a red for a page nobody built. What needs the server and not the
//! page runs all the same. And a run that exists to test the interface —
//! the `app` job of `ci.yml` — sets `ENGRAMMA_REQUIRE_APP_UI`, and there a
//! skip is a failure: that job is green only if the binary it tested
//! carried the page.

mod common;
#[path = "common/stage.rs"]
mod stage;

use serde_json::Value;

use stage::{Server, Stage, get, get_with, head_with, post};

/// The closed CSP of the server: the const `CSP` of `serve`, written out
/// as the in-process tests write it (a binary exports nothing). The exact
/// string the fence answers with on every route — this task does not move
/// it: the interface fits the CSP it found.
const CSP: &str = concat!(
    "default-src 'none'; style-src 'self'; font-src 'self'; form-action 'self'; frame-ancestors 'none'; ",
    "base-uri 'none'; script-src 'self'; img-src 'self' data:; connect-src 'self'",
);

/// How the build types the files it bakes today, by their extension: the
/// three the page asks for, and the icon it declares.
const HTML: &str = "text/html; charset=utf-8";
const JAVASCRIPT: &str = "text/javascript; charset=utf-8";
const CSS: &str = "text/css; charset=utf-8";
const SVG: &str = "image/svg+xml";

/// How a hashed file of the interface is kept: its name changes with its
/// content, so it never grows stale.
const IMMUTABLE: &str = "public, max-age=31536000, immutable";

/// Come in through the banner's token — good once: the cookie of the
/// session, as the server set it.
fn let_in(server: &Server) -> String {
    let spent = get(&format!("{}/enter?token={}", server.base, server.token));
    assert_eq!(spent.status, 303, "{}", spent.body);
    let name = format!("engramma_app_{}=", server.port);
    let secret = spent
        .header("set-cookie")
        .and_then(|set| set.strip_prefix(&name))
        .and_then(|rest| rest.split(';').next())
        .unwrap_or_else(|| panic!("the cookie of a session: {}", spent.body));
    format!("{name}{secret}")
}

// ---------------------------------------------------------------------------
// the interface, or its absence
// ---------------------------------------------------------------------------

/// Whether the test named was SKIPPED: `true` — after ONE line on
/// stderr — when the binary carries no interface, because it was built
/// without `app/dist/` (`cargo build` alone). Said, never silent: the
/// harness captures the stderr of a pass, so `-- --nocapture` shows the
/// line, as the model tests' skip shows theirs.
///
/// Unless the run asked for the interface: with `ENGRAMMA_REQUIRE_APP_UI`
/// set — to anything but `0`, a switch read by value as the model tests
/// read `ENGRAMMA_SKIP_MODEL_TESTS` — the test FAILS instead, and says
/// what asked. The `app` job of `ci.yml` exists to test the binary WITH
/// the interface, and a skip there would be the silent green. The
/// variable is read as the test RUNS, never compiled in: an `option_env!`
/// would freeze it into the test binary, and every later run of that
/// binary would inherit it.
fn skipped(test: &str) -> bool {
    if common::carries_the_interface() {
        return false;
    }
    if std::env::var_os("ENGRAMMA_REQUIRE_APP_UI").is_some_and(|value| value != "0") {
        panic!(
            "this run must test the interface (`ENGRAMMA_REQUIRE_APP_UI` is set): \
             `app/dist/index.html` was not there when the binary was built ({test})"
        );
    }
    eprintln!(
        "ENGRAMMA_APP_UI=0: skipping {test}: this binary carries no app interface \
         (build it first — in app/, `npm ci && npm run build`)"
    );
    true
}

/// The address in `attr` of the first `<tag>` of the page — read from
/// the index the SERVER answered, never written by hand: the hash in the
/// name changes at every build. `tag` is what the element IS, as much of
/// its opening tag as it takes to tell it from its kin.
fn asset_of<'a>(html: &'a str, tag: &str, attr: &str) -> &'a str {
    let opening = html
        .split(tag)
        .nth(1)
        .unwrap_or_else(|| panic!("no {tag} in the page: {html}"))
        // the opening tag alone: its attributes end at its `>`
        .split('>')
        .next()
        .unwrap_or_default();
    opening
        .split(attr)
        .nth(1)
        .and_then(|after| after.split('"').next())
        .unwrap_or_else(|| panic!("no {attr} on the {tag}: {html}"))
}

/// Every value of `attr="…"` in the page, in its order.
fn attributes<'a>(html: &'a str, attr: &str) -> Vec<&'a str> {
    html.split(&format!("{attr}=\""))
        .skip(1)
        .filter_map(|after| after.split('"').next())
        .collect()
}

/// The first `needle` of `text` with a little of what surrounds it — for
/// a red to quote a place in a bundle, not the bundle.
fn around<'a>(text: &'a str, needle: &str) -> &'a str {
    let at = text.find(needle).unwrap_or(0);
    let mut from = at.saturating_sub(40);
    let mut to = (at + needle.len() + 40).min(text.len());
    while !text.is_char_boundary(from) {
        from -= 1;
    }
    while !text.is_char_boundary(to) {
        to += 1;
    }
    &text[from..to]
}

/// Whether an address of the page is of this origin, as a BROWSER reads
/// it. The browser drops tab, CR and LF from an address before it reads
/// it, and over `http` it reads `\` as `/`: `/\evil.example/x.js` is
/// `//evil.example/x.js` — another host, whatever the scheme. So: the
/// first byte `/`, and the second neither `/` nor `\`.
fn same_origin(address: &str) -> bool {
    // the browser drops tab, CR and LF before it reads an address
    let mut bytes = address
        .bytes()
        .filter(|byte| !matches!(byte, b'\t' | b'\r' | b'\n'));
    matches!(
        (bytes.next(), bytes.next()),
        (Some(b'/'), Some(next)) if next != b'/' && next != b'\\'
    )
}

/// Whether two JSON values say the same thing: maps by key (each key of
/// one in the other), arrays in order, and NUMBERS BY VALUE — the copy is
/// printed by JavaScript, where a `1.0` of the server is a `1`. `road` is
/// the way to the value, so the first difference says where it is.
fn same_json(copy: &Value, served: &Value, road: &str) -> Result<(), String> {
    let here = |said: String| format!("{road}: {said}");
    match (copy, served) {
        (Value::Null, Value::Null) => Ok(()),
        (Value::Bool(a), Value::Bool(b)) if a == b => Ok(()),
        (Value::String(a), Value::String(b)) if a == b => Ok(()),
        (Value::Number(a), Value::Number(b)) => {
            // two integers as what they are; the rest as the numbers they
            // spell — `1` and `1.0` are one
            let same = match (a.as_i64(), b.as_i64()) {
                (Some(x), Some(y)) => x == y,
                _ => a.as_f64() == b.as_f64(),
            };
            if same {
                Ok(())
            } else {
                Err(here(format!("the copy says {a}, the server {b}")))
            }
        }
        (Value::Array(a), Value::Array(b)) => {
            if a.len() != b.len() {
                return Err(here(format!("{} entries against {}", a.len(), b.len())));
            }
            a.iter()
                .zip(b)
                .enumerate()
                .try_for_each(|(i, (x, y))| same_json(x, y, &format!("{road}[{i}]")))
        }
        (Value::Object(a), Value::Object(b)) => {
            // the same keys on both sides, before anything is compared
            if let Some(key) = a.keys().find(|key| !b.contains_key(*key)) {
                return Err(here(format!("`{key}` is in the copy, not in the server")));
            }
            if let Some(key) = b.keys().find(|key| !a.contains_key(*key)) {
                return Err(here(format!("`{key}` is in the server, not in the copy")));
            }
            a.iter()
                .try_for_each(|(key, x)| same_json(x, &b[key], &format!("{road}.{key}")))
        }
        (a, b) => Err(here(format!("{} against {}", kind(a), kind(b)))),
    }
}

fn kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "a boolean",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "an array",
        Value::Object(_) => "an object",
    }
}

// ---------------------------------------------------------------------------
// the address, as a browser reads it — neither server nor page
// ---------------------------------------------------------------------------

/// The tripwire of the page reads an address as a browser does: `/\host`
/// and `//host` are another host, and a tab, a CR or a LF is dropped
/// before the address is read at all; a path of this origin is one.
#[test]
fn an_address_is_of_this_origin_as_a_browser_reads_it() {
    assert!(same_origin("/assets/x.js"));
    for (how, address) in [
        ("a backslash is a slash", "/\\evil.example/x.js"),
        ("two slashes name a host", "//evil.example/x.js"),
        ("a tab is dropped first", "/\t/evil.example/x.js"),
        (
            "a carriage return is dropped first",
            "/\r/evil.example/x.js",
        ),
        ("a newline is dropped first", "/\n/evil.example/x.js"),
        ("another scheme", "https://engramma.example/x.js"),
    ] {
        assert!(!same_origin(address), "{how}: {address:?}");
    }
}

// ---------------------------------------------------------------------------
// the page, behind the session, under the CSP
// ---------------------------------------------------------------------------

#[test]
fn index_is_served_with_the_closed_csp() {
    if skipped("index_is_served_with_the_closed_csp") {
        return;
    }
    let stage = Stage::new();
    let server = Server::start(&stage);
    server.printed();
    let cookie = let_in(&server);
    let with_cookie = [("Cookie", cookie.as_str())];
    let at = format!("{}/", server.base);

    let answer = get_with(&at, &with_cookie);
    assert_eq!(answer.status, 200, "{}", answer.body);
    assert_eq!(answer.header("content-type"), Some(HTML), "{}", answer.body);
    assert_eq!(
        answer.header("content-security-policy"),
        Some(CSP),
        "the server's own CSP, not one directive wider"
    );
    assert_eq!(answer.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(answer.header("referrer-policy"), Some("no-referrer"));
    assert_eq!(
        answer.header("cache-control"),
        Some("no-store"),
        "the index is never stored: a new build is a new page"
    );
    assert!(
        answer.body.starts_with("<!doctype html>"),
        "the built page: {}",
        answer.body
    );
    assert!(
        answer.body.contains("<html lang=\"en\">"),
        "the page declares its language: {}",
        answer.body
    );

    // a HEAD is the GET it is: the same headers, and no body
    let head = head_with(&at, &with_cookie);
    assert_eq!(head.status, 200);
    assert_eq!(head.header("content-type"), Some(HTML));
    assert_eq!(head.header("content-security-policy"), Some(CSP));
    assert_eq!(head.header("cache-control"), Some("no-store"));
    assert!(head.body.is_empty(), "a HEAD has no body: {}", head.body);

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

#[test]
fn hashed_assets_are_immutable() {
    if skipped("hashed_assets_are_immutable") {
        return;
    }
    let stage = Stage::new();
    let server = Server::start(&stage);
    server.printed();
    let cookie = let_in(&server);
    let with_cookie = [("Cookie", cookie.as_str())];
    let index = get_with(&format!("{}/", server.base), &with_cookie);
    assert_eq!(index.status, 200, "{}", index.body);

    // the names are the ones the index the server answered carries: they
    // change at every build, and none is written here. The stylesheet is
    // found by what it is — Vite writes other `<link>`s the day the
    // bundle splits (`rel="modulepreload"`), and the first would do badly
    let script = asset_of(&index.body, "<script", "src=\"");
    let stylesheet = asset_of(&index.body, "<link rel=\"stylesheet\"", "href=\"");
    assert_ne!(script, stylesheet, "{}", index.body);
    for (what, path, mime) in [
        ("the script", script, JAVASCRIPT),
        ("the stylesheet", stylesheet, CSS),
    ] {
        assert!(
            path.starts_with("/assets/"),
            "{what} is a hashed file of the interface: {path}"
        );
        let answer = get_with(&format!("{}{path}", server.base), &with_cookie);
        assert_eq!(answer.status, 200, "{what}: {}", answer.body);
        assert_eq!(answer.header("content-type"), Some(mime), "{what}");
        assert_eq!(
            answer.header("cache-control"),
            Some(IMMUTABLE),
            "{what}: its name carries its content"
        );
        assert!(!answer.body.is_empty(), "{what}");
        // closed like every answer
        assert_eq!(
            answer.header("content-security-policy"),
            Some(CSP),
            "{what}"
        );
        assert_eq!(
            answer.header("x-content-type-options"),
            Some("nosniff"),
            "{what}"
        );
    }

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

#[test]
fn history_routes_fall_back_to_index() {
    if skipped("history_routes_fall_back_to_index") {
        return;
    }
    let stage = Stage::new();
    let server = Server::start(&stage);
    server.printed();
    let cookie = let_in(&server);
    let with_cookie = [("Cookie", cookie.as_str())];
    let index = get_with(&format!("{}/", server.base), &with_cookie);
    assert_eq!(index.status, 200, "{}", index.body);

    // the routes of the app — the History API, a reload on any of them —
    // answer the index: the page's own router reads the address
    for path in ["/queue", "/notes/01ABC"] {
        let answer = get_with(&format!("{}{path}", server.base), &with_cookie);
        assert_eq!(answer.status, 200, "{path}: {}", answer.body);
        assert_eq!(answer.header("content-type"), Some(HTML), "{path}");
        assert_eq!(answer.header("cache-control"), Some("no-store"), "{path}");
        assert_eq!(
            answer.header("content-security-policy"),
            Some(CSP),
            "{path}"
        );
        assert_eq!(
            answer.body, index.body,
            "{path}: the index, and nothing else"
        );
    }

    // no route of the app writes: another method is 405, in the one shape
    // — never the index
    for path in ["/", "/queue", "/notes/01ABC"] {
        let answer = post(&format!("{}{path}", server.base), &with_cookie);
        assert_eq!(
            answer.refusal(405, "NOT_FOUND"),
            "no such route for this method",
            "{path}"
        );
    }

    // under the API nothing changed: an unknown path is a 404 in the one
    // shape — in session or out of it — and never the index, a dot in the
    // path or not
    for path in ["/api/v1/nope", "/api/v1/nope.js"] {
        let answer = get_with(&format!("{}{path}", server.base), &with_cookie);
        assert_eq!(
            answer.refusal(404, "NOT_FOUND"),
            "no such route",
            "{path}: {}",
            answer.body
        );
        assert!(!answer.is_html(), "{path}: {}", answer.body);
        assert_eq!(answer.header("cache-control"), Some("no-store"), "{path}");
        let stranger = get(&format!("{}{path}", server.base));
        assert_eq!(
            stranger.refusal(401, "UNAUTHORIZED"),
            "No session: open the address that engramma app prints",
            "{path}"
        );
    }

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

#[test]
fn index_needs_the_session() {
    if skipped("index_needs_the_session") {
        return;
    }
    let stage = Stage::new();
    let server = Server::start(&stage);
    server.printed();

    // without a cookie the way in is said, in the one shape — and the
    // page is not: the words name `engramma app`, the shape is JSON's
    let stranger = get(&format!("{}/", server.base));
    assert_eq!(
        stranger.refusal(401, "UNAUTHORIZED"),
        "No session: open the address that engramma app prints"
    );
    assert!(stranger.body.contains("engramma app"), "{}", stranger.body);
    assert!(!stranger.is_html(), "not the interface: {}", stranger.body);

    // and a forged cookie is no cookie, on every route of the app and on
    // the index by its own name
    let forged = format!("engramma_app_{}={}", server.port, "0".repeat(64));
    for path in ["/", "/queue", "/notes/01ABC", "/index.html", "/favicon.ico"] {
        let answer = get_with(
            &format!("{}{path}", server.base),
            &[("Cookie", forged.as_str())],
        );
        assert_eq!(
            answer.refusal(401, "UNAUTHORIZED"),
            "No session: open the address that engramma app prints",
            "{path}"
        );
        assert!(!answer.is_html(), "{path}: {}", answer.body);
    }

    // in session: the page — and so the name of a hashed file…
    let cookie = let_in(&server);
    let with_cookie = [("Cookie", cookie.as_str())];
    let index = get_with(&format!("{}/", server.base), &with_cookie);
    assert_eq!(index.status, 200, "{}", index.body);
    let script = asset_of(&index.body, "<script", "src=\"");

    // …which a stranger is answered as little as the page: nothing of the
    // interface reaches anyone without the session
    let stranger = get(&format!("{}{script}", server.base));
    assert_eq!(
        stranger.refusal(401, "UNAUTHORIZED"),
        "No session: open the address that engramma app prints",
        "{script}"
    );
    let file = get_with(&format!("{}{script}", server.base), &with_cookie);
    assert_eq!(file.status, 200, "{}", file.body);
    assert_ne!(stranger.body, file.body, "the stranger got the file");

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

#[test]
fn no_inline_script_or_style() {
    if skipped("no_inline_script_or_style") {
        return;
    }
    let stage = Stage::new();
    let server = Server::start(&stage);
    server.printed();
    let cookie = let_in(&server);
    let index = get_with(&format!("{}/", server.base), &[("Cookie", cookie.as_str())]);
    assert_eq!(index.status, 200, "{}", index.body);

    // read as text, as the browser will read it: no inline style — a
    // class, or the stylesheet of the build — and no inline script
    assert!(
        !index.body.contains("<style"),
        "the CSP allows no <style>: {}",
        index.body
    );
    assert!(
        !index.body.contains("style="),
        "the CSP allows no style attribute: {}",
        index.body
    );
    for script in index.body.split("<script").skip(1) {
        let opening = script.split('>').next().unwrap_or_default();
        assert!(
            opening.contains(" src=\""),
            "a script without a src is inline, and the CSP forbids it: {script}"
        );
    }
    // and nothing from elsewhere: every src and every href is of this
    // origin — the constraint is «no external resource», so an icon at
    // the root is as good as a hashed file, and `//host/…` is not
    for value in attributes(&index.body, "src")
        .into_iter()
        .chain(attributes(&index.body, "href"))
    {
        assert!(
            same_origin(value),
            "the page loads from here and from nowhere else: {value}"
        );
    }

    // and the script the page loads — the other half of «no <style> injected
    // at runtime», which nobody read after a build until now: no `eval`, no
    // function built from a string, no style element created. The CSP stays
    // the enforcement (`script-src 'self'` has no `unsafe-eval`, and
    // `style-src 'self'` refuses an injected element): this is here to ring
    // before the browser refuses — and a false red is the safe direction.
    // The third spelling of the same string is the one this bundle's
    // minifier writes: it turns string literals into template literals
    let script = asset_of(&index.body, "<script", "src=\"");
    let bundle = get_with(
        &format!("{}{script}", server.base),
        &[("Cookie", cookie.as_str())],
    );
    assert_eq!(bundle.status, 200, "{}", bundle.body);
    for needle in [
        "eval(",
        "new Function(",
        "createElement(\"style\")",
        "createElement('style')",
        "createElement(`style`)",
    ] {
        assert!(
            !bundle.body.contains(needle),
            "the script the page loads holds {needle:?}: …{}…",
            around(&bundle.body, needle)
        );
    }

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

#[test]
fn a_missing_file_is_a_404_not_the_index() {
    if skipped("a_missing_file_is_a_404_not_the_index") {
        return;
    }
    let stage = Stage::new();
    let server = Server::start(&stage);
    server.printed();
    let cookie = let_in(&server);
    let with_cookie = [("Cookie", cookie.as_str())];

    // a file that is not there — `/favicon.ico`, which no build writes
    // (the build carries its icon as `/favicon.svg`: the test after this
    // one), a hashed name nobody built — is a 404 in the one shape: an
    // HTML 200 would be a lie the browser tries to decode. And the wire
    // decodes nothing
    // between the socket and the table: an encoded `..` and a doubled
    // slash reach the server as they are written, and are a row of no
    // table — the last stretch of the path carries a dot, so not the
    // index either
    for path in [
        "/favicon.ico",
        "/assets/nope.js",
        "/assets/nope.css",
        "/assets/%2e%2e/index.html",
        "/assets//index.html",
    ] {
        let answer = get_with(&format!("{}{path}", server.base), &with_cookie);
        assert_eq!(
            answer.refusal(404, "NOT_FOUND"),
            "no such route",
            "{path}: {}",
            answer.body
        );
        assert!(!answer.is_html(), "{path}: {}", answer.body);
        // and a stranger is told even less: not that the file is missing
        let stranger = get(&format!("{}{path}", server.base));
        assert_eq!(
            stranger.refusal(401, "UNAUTHORIZED"),
            "No session: open the address that engramma app prints",
            "{path}"
        );
    }

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

/// The icon the page declares is a file of the build at the root of the
/// interface — `favicon.svg`, from `app/public/` —: answered with the
/// MIME type of its extension, behind the session and closed like every
/// answer, and never stored (its name carries no hash). A browser that
/// finds it declared asks for nothing else at the first open.
#[test]
fn the_icon_is_served_as_an_image_behind_the_session() {
    if skipped("the_icon_is_served_as_an_image_behind_the_session") {
        return;
    }
    let stage = Stage::new();
    let server = Server::start(&stage);
    server.printed();

    // the address is read from the page the server answered, as a browser
    // reads it — never written by hand
    let cookie = let_in(&server);
    let with_cookie = [("Cookie", cookie.as_str())];
    let index = get_with(&format!("{}/", server.base), &with_cookie);
    assert_eq!(index.status, 200, "{}", index.body);
    let icon = asset_of(&index.body, "<link rel=\"icon\"", "href=\"");
    assert_eq!(icon, "/favicon.svg");

    // a stranger is answered as little as for the page
    let stranger = get(&format!("{}{icon}", server.base));
    assert_eq!(
        stranger.refusal(401, "UNAUTHORIZED"),
        "No session: open the address that engramma app prints"
    );
    assert!(!stranger.body.contains("<svg"), "{}", stranger.body);

    // in session: the file, an image, closed like every answer, never stored
    let answer = get_with(&format!("{}{icon}", server.base), &with_cookie);
    assert_eq!(answer.status, 200, "{}", answer.body);
    assert_eq!(answer.header("content-type"), Some(SVG));
    assert_eq!(answer.header("cache-control"), Some("no-store"));
    assert_eq!(
        answer.header("content-security-policy"),
        Some(CSP),
        "the server's own CSP"
    );
    assert_eq!(answer.header("x-content-type-options"), Some("nosniff"));
    // and it is the file of the repository, byte for byte: the build copies `app/public/` to the root of `dist/`
    let file =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/public/favicon.svg");
    let bytes = std::fs::read(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
    assert_eq!(
        answer.body.as_bytes(),
        bytes.as_slice(),
        "the icon served is not the icon of the repository"
    );

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}

// ---------------------------------------------------------------------------
// the copy of the OpenAPI document — whatever the binary carries
// ---------------------------------------------------------------------------

#[test]
fn openapi_copy_is_current() {
    // this one needs the server and not the page: it runs all the same
    let stage = Stage::new();
    let server = Server::start(&stage);
    server.printed();
    let cookie = let_in(&server);
    let answer = get_with(
        &format!("{}/api/v1/openapi.json", server.base),
        &[("Cookie", cookie.as_str())],
    );
    assert_eq!(answer.status, 200, "{}", answer.body);
    assert_eq!(answer.header("content-type"), Some("application/json"));
    let served: Value = serde_json::from_str(&answer.body).unwrap(/* t */);

    // the copy the app is built with, in the repository: not there is a
    // red, never a skip
    let copy_at = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/openapi.json");
    let copy: Value = serde_json::from_slice(
        &std::fs::read(&copy_at)
            .unwrap_or_else(|e| panic!("{}: {e} — run `npm run openapi` in app/", copy_at.display())),
    )
    .unwrap(/* t */);
    if let Err(said) = same_json(&copy, &served, "the document") {
        panic!(
            "app/openapi.json is not the document the server answers — run \
             `npm run openapi` in app/ and commit the copy: {said}"
        );
    }

    assert_eq!(server.stop(libc::SIGINT).code(), Some(0));
}
