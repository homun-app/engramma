// SPDX-License-Identifier: Apache-2.0

//! v0.7.1: the interface of the app, INSIDE the binary. `build.rs` walks
//! `app/dist/` — what `npm run build` writes in `app/` — and bakes every
//! file into the table `ASSETS`: its path, its bytes and its MIME type,
//! the mime decided THERE, at build time, from the extension (`mime`,
//! a file of this folder). Nothing is read from disk at runtime: the
//! binary needs no file beside it. A binary built without `app/dist/`
//! carries an empty table — no interface: the server answers as it
//! always did, and `app` says so ([`available`]).
//!
//! This is pure logic over a table. What a path answers is a function of
//! the table and of the path ([`answer`]): a file of the table; the index
//! at every route of the app; a 404 for a file that is not there. So the
//! tests run it on an empty table and on one made by hand — no built
//! interface, no server. Who may HEAR the answer is not decided here:
//! the fallback of the router (`api::not_found`) asks the person first.

/// The MIME type of a file, by its extension: the table `build.rs` reads.
/// Compiled by the build script too (`#[path]` there) — the decision and
/// its tests are one file.
#[cfg(test)]
mod mime;

// the table `build.rs` wrote: `static ASSETS: &[(&str, &[u8], &str)]` —
// the path of a file under the root of the interface, its bytes, its mime
include!(concat!(env!("OUT_DIR"), "/ui_assets.rs"));

use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Response};

use super::error::ApiError;

/// A row of the table: the path of a file under the root of the interface
/// (`assets/index-<hash>.js`), its bytes, its MIME type — always one of
/// the table of `mime`, so it lives as long as the binary.
type Asset<'a> = (&'a str, &'a [u8], &'static str);

/// How a hashed file of the interface is kept: a year, without asking
/// again (`immutable`) — its name changes with its content, so it never
/// grows stale.
const IMMUTABLE: &str = "public, max-age=31536000, immutable";

/// The one file the interface cannot do without: the page every route
/// of the app answers — its path in the table.
const THE_INDEX: &str = "index.html";

/// Whether this binary carries the interface of the app: the table holds
/// the index. `engramma app` asks it before opening a browser.
pub(crate) fn available() -> bool {
    asset(THE_INDEX).is_some()
}

/// A file of the interface by its path — as the table spells it, under
/// the root of the interface and with no leading `/`
/// (`assets/index-<hash>.js`): its bytes and its mime. The exact lookup:
/// nothing is decoded, folded or normalized.
pub(crate) fn asset(path: &str) -> Option<(&'static [u8], &'static str)> {
    lookup(ASSETS, path)
}

/// What a request path answers on the table this binary carries
/// ([`answer`]): `None` where the binary carries no interface.
pub(super) fn answers(path: &str) -> Option<Answer<'static>> {
    answer(ASSETS, path)
}

/// The exact lookup on a table: a path equal to one of its rows.
fn lookup<'a>(assets: &[Asset<'a>], path: &str) -> Option<(&'a [u8], &'static str)> {
    assets
        .iter()
        .find(|(known, ..)| *known == path)
        .map(|(_, body, mime)| (*body, *mime))
}

/// What a path answers on a table — the decision the fallback of the
/// router makes of a request outside the API. `None` where the table
/// holds no index: a binary built without `app/dist/`, where no path is
/// the interface's and the router answers as it always did.
fn answer<'a>(assets: &[Asset<'a>], path: &str) -> Option<Answer<'a>> {
    let (index, mime) = lookup(assets, THE_INDEX)?;
    // a path starts with its slash; `*` (as `OPTIONS *` asks) is no path
    let name = path.strip_prefix('/')?;
    if let Some((body, mime)) = lookup(assets, name) {
        return Some(Answer::File {
            body,
            mime,
            immutable: name.starts_with("assets/"),
        });
    }
    // a route of the app: the LAST stretch of the path has no dot (`/`,
    // `/queue`, `/notes/01ABC`…). A dot there says a file was asked for,
    // and a file that is not there is a 404 — an HTML 200 would be a lie
    // the browser tries to decode. A route of the app never has a dot in
    // its last stretch; the page's own router reads the address.
    let last = name.rsplit('/').next().unwrap_or_default();
    Some(if last.contains('.') {
        Answer::Missing
    } else {
        Answer::Index { body: index, mime }
    })
}

/// What a path of the interface answers.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Answer<'a> {
    /// A file of the table: its bytes and its mime. `immutable` under
    /// `assets/` — the hashed files, whose name changes with their
    /// content.
    File {
        body: &'a [u8],
        mime: &'static str,
        immutable: bool,
    },
    /// A route of the app: the index answers, and the page's own router
    /// reads the address.
    Index { body: &'a [u8], mime: &'static str },
    /// A file that is not there.
    Missing,
}

/// What an answer is on the wire. `Missing` is the 404 of the router, in
/// the one shape. The fence of the server closes every one of them like
/// every answer, and leaves these headers alone: outside `/enter`,
/// `/mint` and `/api/` it adds no `Cache-Control` of its own.
impl IntoResponse for Answer<'static> {
    fn into_response(self) -> Response {
        let (body, mime, cache) = match self {
            // a hashed file: kept for good — its name carries its content
            Self::File {
                body,
                mime,
                immutable: true,
            } => (body, mime, IMMUTABLE),
            // the index — by its name or through a route — and any other
            // file of the table: never stored
            Self::File {
                body,
                mime,
                immutable: false,
            }
            | Self::Index { body, mime } => (body, mime, "no-store"),
            Self::Missing => return ApiError::not_found().into_response(),
        };
        (
            [
                (header::CONTENT_TYPE, HeaderValue::from_static(mime)),
                (header::CACHE_CONTROL, HeaderValue::from_static(cache)),
            ],
            body,
        )
            .into_response()
    }
}

#[cfg(test)]
mod tests {
    use axum::body::to_bytes;
    use axum::http::{HeaderMap, StatusCode};
    use serde_json::Value;

    use super::*;

    /// What a build of the interface writes today, under the names a build
    /// gives them (the hash is whatever the build made), and one file more
    /// at the root of the interface, as its icon is (`favicon.svg`,
    /// typed by its extension) — spelled here with the name a browser asks
    /// for on its own: a file of the table that is not hashed.
    const SCRIPT: &[u8] = b"export const app = 1;";
    const STYLE: &[u8] = b":root { --blue: #3a5bd9; }";
    const ICON: &[u8] = b"\x00\x00\x01\x00";
    const INDEX: &[u8] = b"<!doctype html><html lang=\"en\"><head></head><body></body></html>";
    static TABLE: &[Asset<'static>] = &[
        (
            "assets/index-abc123.js",
            SCRIPT,
            "text/javascript; charset=utf-8",
        ),
        ("assets/index-def456.css", STYLE, "text/css; charset=utf-8"),
        ("favicon.ico", ICON, "image/x-icon"),
        ("index.html", INDEX, "text/html; charset=utf-8"),
    ];
    const HTML: &str = "text/html; charset=utf-8";
    const JAVASCRIPT: &str = "text/javascript; charset=utf-8";
    const CSS: &str = "text/css; charset=utf-8";
    const X_ICON: &str = "image/x-icon";

    /// v0.7.1: a binary built without `app/dist/` carries no interface.
    /// On an EMPTY table — the table such a binary bakes — nothing is
    /// available, nothing is found, and no path is the interface's: the
    /// fallback answers as it always did. And on the table THIS binary
    /// carries, the three agree with what the build script said of it,
    /// whichever way it was built. This one always runs.
    #[test]
    fn app_without_ui_says_so() {
        let empty: &[Asset<'_>] = &[];
        assert_eq!(
            lookup(empty, THE_INDEX),
            None,
            "an empty table holds no index"
        );
        for path in ["/", "/index.html", "/queue", "/favicon.ico"] {
            assert_eq!(
                answer(empty, path),
                None,
                "{path}: no path is the interface's"
            );
        }

        // the table this binary carries, and what the build script said
        match option_env!("ENGRAMMA_APP_UI") {
            Some("0") => {
                assert!(ASSETS.is_empty(), "built without app/dist: an empty table");
                assert!(!available());
                assert_eq!(asset("index.html"), None);
                for path in ["/", "/queue", "/assets/nope.js", "/favicon.ico"] {
                    assert_eq!(answers(path), None, "{path}: no path is the interface's");
                }
            }
            Some("1") => {
                assert!(
                    available(),
                    "built with app/dist: the index is in the table"
                );
                let (index, mime) =
                    asset("index.html").expect(/* t */ "the index is in the table");
                assert_eq!(mime, HTML);
                assert_eq!(answers("/"), Some(Answer::Index { body: index, mime }));
                assert_eq!(answers("/queue"), Some(Answer::Index { body: index, mime }));
            }
            other => panic!(
                "ENGRAMMA_APP_UI is {other:?}: the build script's env does not reach the binary"
            ),
        }
    }

    /// The index is the one file the interface cannot do without: a table
    /// without it answers nothing, however many files it holds — there is
    /// no page to send a route to.
    #[test]
    fn without_the_index_no_path_answers() {
        let no_index = &TABLE[..3];
        assert_eq!(no_index.len(), 3, "three files, and no index");
        assert_eq!(lookup(no_index, THE_INDEX), None);
        for path in [
            "/",
            "/queue",
            "/assets/index-abc123.js",
            "/favicon.ico",
            "/nope.js",
        ] {
            assert_eq!(answer(no_index, path), None, "{path}");
        }
        assert!(lookup(TABLE, THE_INDEX).is_some());
    }

    /// A file of the table is answered with its bytes and its mime — and
    /// only by its exact name: nothing is decoded, folded or normalized,
    /// and no path is read from disk to find out.
    #[test]
    fn a_file_of_the_table_is_answered_by_its_exact_name() {
        assert_eq!(
            lookup(TABLE, "assets/index-abc123.js"),
            Some((SCRIPT, JAVASCRIPT))
        );
        assert_eq!(lookup(TABLE, "index.html"), Some((INDEX, HTML)));
        assert_eq!(
            lookup(TABLE, "/index.html"),
            None,
            "the table spells no slash"
        );
        assert_eq!(lookup(TABLE, "index.htm"), None);

        // hashed: kept for good
        assert_eq!(
            answer(TABLE, "/assets/index-abc123.js"),
            Some(Answer::File {
                body: SCRIPT,
                mime: JAVASCRIPT,
                immutable: true
            })
        );
        assert_eq!(
            answer(TABLE, "/assets/index-def456.css"),
            Some(Answer::File {
                body: STYLE,
                mime: CSS,
                immutable: true
            })
        );
        // at the root: the index by its own name, and an icon
        assert_eq!(
            answer(TABLE, "/index.html"),
            Some(Answer::File {
                body: INDEX,
                mime: HTML,
                immutable: false
            })
        );
        assert_eq!(
            answer(TABLE, "/favicon.ico"),
            Some(Answer::File {
                body: ICON,
                mime: X_ICON,
                immutable: false
            })
        );

        // not the same name: the case is part of it, a suffix is another
        // file, a doubled or a `.` segment is not nothing, and no `..`
        // leads anywhere
        for path in [
            "/assets/index-ABC123.js",
            "/assets/index-abc123.js.map",
            "/assets//index-abc123.js",
            "/assets/./index-abc123.js",
            "/assets/../index.html",
        ] {
            assert_eq!(answer(TABLE, path), Some(Answer::Missing), "{path}");
        }
        // and what is not a path at all answers nothing
        assert_eq!(answer(TABLE, "index.html"), None);
        assert_eq!(answer(TABLE, "*"), None);
    }

    /// A route of the app — `/`, `/queue`, `/notes/01ABC`, at any depth —
    /// answers the index: the page's own router reads the address (the
    /// History API, a reload on a bookmark). The last stretch of such a
    /// path never has a dot.
    #[test]
    fn a_route_of_the_app_answers_the_index() {
        let index = Some(Answer::Index {
            body: INDEX,
            mime: HTML,
        });
        for path in [
            "/",
            "/queue",
            "/notes/01ABC",
            "/notes/01ABC/restore",
            "/v1/notes",
            "/queue/",
        ] {
            assert_eq!(answer(TABLE, path), index, "{path}");
        }
    }

    /// A file that is not there is a 404, never the index: an HTML 200
    /// would be a lie the browser tries to decode. A dot in the LAST
    /// stretch of the path says a file was asked for — a route of the app
    /// never has one, wherever a dot may sit before it.
    #[test]
    fn a_file_that_is_not_there_is_missing() {
        for path in [
            "/favicon.png",
            "/assets/nope.js",
            "/assets/nope.css",
            "/robots.txt",
            "/site.webmanifest",
            "/x.txt",
        ] {
            assert_eq!(answer(TABLE, path), Some(Answer::Missing), "{path}");
        }
    }

    /// What each answer is on the wire. The index — by its name or
    /// through a route — is never stored: a new build is a new page, and
    /// the old one must not answer a route it no longer has. A hashed
    /// file is kept for good: its name changes with its content. A file
    /// that is not there is the 404 of the router, in the one shape.
    #[tokio::test]
    async fn the_index_is_never_stored_and_a_hashed_file_is_immutable() {
        async fn wire(what: Answer<'static>) -> (StatusCode, HeaderMap, Vec<u8>) {
            let response = what.into_response();
            let status = response.status();
            let headers = response.headers().clone();
            let body = to_bytes(response.into_body(), usize::MAX)
                .await
                .unwrap(/* t */);
            (status, headers, body.to_vec())
        }
        fn text<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
            headers.get(name).and_then(|value| value.to_str().ok())
        }

        for (path, file, mime, cache) in [
            ("/", "index.html", HTML, "no-store"),
            ("/queue", "index.html", HTML, "no-store"),
            ("/index.html", "index.html", HTML, "no-store"),
            ("/favicon.ico", "favicon.ico", X_ICON, "no-store"),
            (
                "/assets/index-abc123.js",
                "assets/index-abc123.js",
                JAVASCRIPT,
                IMMUTABLE,
            ),
            (
                "/assets/index-def456.css",
                "assets/index-def456.css",
                CSS,
                IMMUTABLE,
            ),
        ] {
            let (status, headers, body) = wire(answer(TABLE, path).unwrap(/* t */)).await;
            assert_eq!(status, StatusCode::OK, "{path}");
            assert_eq!(text(&headers, "content-type"), Some(mime), "{path}");
            assert_eq!(text(&headers, "cache-control"), Some(cache), "{path}");
            assert_eq!(
                Some(body.as_slice()),
                lookup(TABLE, file).map(|(bytes, _)| bytes),
                "{path}: the bytes of {file}"
            );
        }

        let (status, headers, body) = wire(Answer::Missing).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(text(&headers, "content-type"), Some("application/json"));
        assert_eq!(text(&headers, "cache-control"), None, "nothing travels");
        assert_eq!(
            serde_json::from_slice::<Value>(&body).unwrap(/* t */),
            serde_json::json!({ "error": { "code": "NOT_FOUND", "message": "no such route" } })
        );
    }
}
