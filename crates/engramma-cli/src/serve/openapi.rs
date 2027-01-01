// SPDX-License-Identifier: Apache-2.0

//! v0.7.1: the OpenAPI document of `engramma serve` (`GET
//! /api/v1/openapi.json`) and the table of the classes.
//!
//! The document is not written by hand. It is built from the same
//! declaration that registers the routes: `utoipa-axum` reads each
//! handler's `#[utoipa::path]` twice — once to put the route in the
//! router, at the path the attribute names, once to tell the document of
//! it — and [`super::declared`] is the one place both come from. What is
//! added here is what no handler can say by itself: the `info` of the
//! API, the meaning of the tags, and the table of the classes with the
//! check that keeps it true.
//!
//! The table ([`CLASSES`]) and the declaration are two words on the same
//! routes, written apart: a handler carries its class as the tag of its
//! operation (`Class::Person.as_str()`), the table holds the row. A
//! route added to the router and not to the table, a class changed in
//! one and not in the other — and the document is refused, 500 `ENGINE`
//! in the one shape, rather than served wrong: [`agree`] runs when the
//! document is built — once per process ([`DOCUMENT`]), never on a
//! request. The tests say the same from inside (here) and
//! from outside, on the real binary (`tests/serve.rs`, which compiles
//! the table's file by path).

use std::collections::BTreeSet;
use std::sync::OnceLock;

use axum::http::Method;
use axum::response::Response;
use utoipa::openapi::path::Operation;
use utoipa::openapi::tag::TagBuilder;
use utoipa::openapi::{Info, InfoBuilder, OpenApi, Tag};

use super::api::ok;
use super::error::{ApiError, ApiErrorOut, FOREIGN_HOST, INTERNAL, NO_SESSION};
use super::session::Person;
pub(crate) use classes::{CLASSES, Class};

mod classes;

/// The title of the document.
pub(crate) const TITLE: &str = "Engramma — the local API of the app";

/// `{cell}` in the path of a route, as the document tells it.
pub(super) const THE_CELL: &str = "The cell to address: the primary cell this server serves (`--cell`) or any documents cell in the root. Any other name is 404.";

/// What the document says of the API, before any route: where it is, how
/// one comes in, what a write carries, what a refusal looks like, and
/// who each route is for.
const DESCRIPTION: &str = concat!(
    "The local JSON API of `engramma serve`, for the app. It listens on the loopback ",
    "only — `http://127.0.0.1:<port>`, or `http://[::1]:<port>` — and this document is ",
    "served from there: nothing leaves the computer.\n\n",
    "**The way in.** `engramma app` prints an entry URL, `GET /enter?token=<64 hex ",
    "characters>`, good ONCE: opened, it becomes the session cookie `engramma_app_<port>` ",
    "(HttpOnly, SameSite=Strict) and the browser is sent on to a clean address. ",
    "`POST /mint`, with the `mint_secret` of `serve.json` as the bearer, hands `engramma ",
    "app` a fresh one. Without the cookie every `/api/…` request is 401 `UNAUTHORIZED`, ",
    "an unknown path included: nobody hears of this memory before being in.\n\n",
    "**A write** — anything but `GET`, `HEAD` and `OPTIONS` — carries three things, or it ",
    "is 403 `FORBIDDEN`: the request's own `Origin` (`http://` and the very `Host` it was ",
    "sent to), the `csrf` of `GET /api/v1/session` repeated in the header ",
    "`X-Engramma-CSRF`, and `Content-Type: application/json`. Every body refuses a key ",
    "that is not one of its own: 400 `BAD_REQUEST`, and nothing is read or written. A ",
    "`Host` that is not this server's own loopback address is 403 on every route, a read ",
    "included. A route that exists, called with a method it does not take, is 405 with ",
    "the code `NOT_FOUND`.\n\n",
    "**One shape for every error:** `{\"error\":{\"code\":<CODE>,\"message\":<English>}}`. ",
    "The codes: `UNAUTHORIZED`, `FORBIDDEN`, `NOT_FOUND`, `BAD_REQUEST`, `CONFLICT`, ",
    "`ENGINE` (the server could not answer) — and the engine's own on the writes: ",
    "`NOTE_PURGED`, `STALE_TARGET`, `PROPOSAL_REJECTED`, `NOT_GRANTED`. The message says ",
    "what, in English.\n\n",
    "**Who a route is for** is the tag of its operation. `person`: only the person — ",
    "deciding a proposal, restoring a note, cancelling decisions, the concessions and ",
    "their requests, the policy of the cell — never asked of a tool. Who signs: ",
    "the decision, the restore, the single revert and the policy are signed ",
    "`user@app`; the four acts of the grants are signed by the device; the bulk ",
    "revert is signed `user@bulk-revert`. `person-or-tool`: a read. Today it is ",
    "behind the person's session like everything under `/api/v1`; from v0.7.1-b ",
    "the tools share these routes, each request with the signature of its own ",
    "key (RFC 9421). `session`: the way in and the mint, outside the API and ",
    "behind no session of the person's.\n\n",
    "**Ids** are ULIDs, **dates** RFC 3339 in UTC, a **day** `YYYY-MM-DD`. The cell of ",
    "every path under `/api/v1/cells/{cell}` is the primary cell this server serves (`--cell`) ",
    "or any documents cell of the root: any other name is 404. One server, one data root."
);

/// The document of the API, OpenAPI 3.1, as a JSON value: every route
/// with its parameters, its bodies and its answers.
///
/// Built from [`super::declared`], so it cannot tell of a route the
/// router does not have. Built ONCE per process ([`DOCUMENT`]): the first
/// request pays for it, and every request after reads the same value.
///
/// # Errors
///
/// [`ApiError`]: 500 `ENGINE`, when the declaration and the table of the
/// classes disagree ([`agree`]) or the document cannot be written — said
/// once, at the build, and answered on every request after.
pub(crate) fn document() -> Result<&'static serde_json::Value, ApiError> {
    said(DOCUMENT.get_or_init(build))
}

/// What a built document answers: the value, or the server's 500 with the
/// words of the refusal — the one road from a document that was refused to
/// the wire, for [`document`] and for the test of a lying table.
fn said(built: &Result<serde_json::Value, String>) -> Result<&serde_json::Value, ApiError> {
    match built {
        Ok(document) => Ok(document),
        Err(why) => Err(ApiError::engine(why.clone())),
    }
}

/// The document, built once per process: the value, or the words of the
/// refusal. Nothing of the state is in the document — no port, no cell,
/// no session (`servers` is absent, and the routes are the same for
/// every server) — so one value serves every request of every server of
/// the process; and the check against the table runs with the build,
/// once, not on every request.
static DOCUMENT: OnceLock<Result<serde_json::Value, String>> = OnceLock::new();

/// The build: the declaration, the `info` and the tags, the check against
/// the table, and the JSON.
fn build() -> Result<serde_json::Value, String> {
    let (_, mut api) = super::declared().split_for_parts();
    api.info = info();
    api.tags = Some(tags());
    agree(&api)?;
    serde_json::to_value(&api).map_err(|why| format!("the document could not be written: {why}"))
}

/// The `info` of the document.
fn info() -> Info {
    InfoBuilder::new()
        .title(TITLE)
        .version(env!("CARGO_PKG_VERSION"))
        .description(Some(DESCRIPTION))
        .build()
}

/// The tags of the document, in the order they are first met: the two
/// classes, then the way in. Each says who its routes are for.
fn tags() -> Vec<Tag> {
    [
        (
            Class::Person.as_str(),
            "Only the person: the writes and the document routes — never asked of a tool. Signed `user@app`: the \
             decision, the restore, the single revert, the policy, and document additions/forgetting. Signed by the device: the \
             four acts of the grants. Signed `user@bulk-revert`: the bulk revert.",
        ),
        (
            Class::PersonOrTool.as_str(),
            "A read. Behind the person's session today; from v0.7.1-b the tools share \
             these routes, each with its own signature.",
        ),
        (
            "session",
            "The way in and the mint: outside `/api/v1`, behind no session of the \
             person's — the token, or the bearer of `serve.json`, is the key.",
        ),
    ]
    .into_iter()
    .map(|(name, description)| {
        TagBuilder::new()
            .name(name)
            .description(Some(description))
            .build()
    })
    .collect()
}

/// The table and the declaration say the same routes, or nothing is
/// answered: every row of [`CLASSES`] is an operation of the document,
/// tagged with the class of its row and nothing else; and no operation
/// under `/api/v1` is missing from the table. The tests say it too —
/// this says it when the document is built, so a document that lies is
/// never served, whatever the tests were run on. Back come the words of
/// the disagreement: [`document`] turns them into the server's 500.
fn agree(api: &OpenApi) -> Result<(), String> {
    let disagreement = |said: String| {
        Err(format!(
            "the document and the table of the classes disagree: {said}"
        ))
    };
    let declared: BTreeSet<(String, String)> = operations(api)
        .filter(|(_, path, _)| path.starts_with("/api/v1/"))
        .map(|(method, path, _)| (method.as_str().to_uppercase(), path.to_string()))
        .collect();
    let mut table: BTreeSet<(String, String)> = BTreeSet::new();
    for (method, path, class) in CLASSES {
        let Some(operation) = operations(api)
            .find(|(m, p, _)| m == method && *p == *path)
            .map(|(_, _, operation)| operation)
        else {
            return disagreement(format!(
                "the table has {} {path}, the router does not",
                method.as_str().to_uppercase()
            ));
        };
        let class = class.as_str();
        let tagged = operation
            .tags
            .as_deref()
            .is_some_and(|tags| tags.len() == 1 && tags[0] == class);
        if !tagged {
            return disagreement(format!(
                "{} {path} is tagged {:?} in the document, `{class}` in the table",
                method.as_str().to_uppercase(),
                operation.tags
            ));
        }
        table.insert((method.as_str().to_uppercase(), (*path).to_string()));
    }
    if let Some(extra) = declared.difference(&table).next() {
        return disagreement(format!(
            "the router has {} {}, the table does not",
            extra.0, extra.1
        ));
    }
    Ok(())
}

/// The operations of a document: the method, the path, the operation.
fn operations(api: &OpenApi) -> impl Iterator<Item = (Method, &str, &Operation)> {
    api.paths.paths.iter().flat_map(|(path, item)| {
        [
            (Method::GET, &item.get),
            (Method::POST, &item.post),
            (Method::PUT, &item.put),
            (Method::DELETE, &item.delete),
            (Method::PATCH, &item.patch),
            (Method::HEAD, &item.head),
            (Method::OPTIONS, &item.options),
            (Method::TRACE, &item.trace),
        ]
        .into_iter()
        .filter_map(move |(method, operation)| {
            operation
                .as_ref()
                .map(|operation| (method, path.as_str(), operation))
        })
    })
}

/// `GET /openapi.json`: the document of this API.
#[utoipa::path(
    get,
    path = "/api/v1/openapi.json",
    operation_id = "openapi",
    summary = "The OpenAPI 3.1 document of this API",
    description = "Every route with its parameters, its bodies and its answers. The tag of each operation is the class of its route: `person`, `person-or-tool` — or `session`, for the way in and the mint.",
    responses(
        (status = OK, description = "The document.", body = Object, content_type = "application/json"),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = FOREIGN_HOST, body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::PersonOrTool.as_str(),
)]
pub(super) async fn openapi(_person: Person) -> Result<Response, ApiError> {
    ok(document()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    /// The document, written: it is always written — a refusal here is a
    /// failure of the test, and says which.
    fn written() -> &'static Value {
        document().unwrap_or_else(|refusal| {
            let (status, code, message) = refusal.parts();
            panic!("the document was refused: {status} {code}: {message}")
        })
    }

    /// The operations of the document, as the table writes them: the
    /// method in capitals, the path, the tags of the operation.
    fn operations(document: &Value) -> Vec<(String, String, Vec<String>)> {
        let mut listed = Vec::new();
        for (path, item) in document["paths"].as_object().expect("paths: an object") {
            for method in ["get", "post", "put", "delete", "patch", "head", "options"] {
                let Some(operation) = item.get(method) else {
                    continue;
                };
                let tags = operation["tags"]
                    .as_array()
                    .expect("the tags of an operation")
                    .iter()
                    .map(|tag| tag.as_str().expect("a tag is a word").to_string())
                    .collect();
                listed.push((method.to_uppercase(), path.clone(), tags));
            }
        }
        listed.sort();
        listed
    }

    #[test]
    fn every_operation_is_tagged_with_the_class_of_its_row() {
        let document = written();
        let listed = operations(document);

        // under the API: the document and the table say the same routes,
        // each with the class of its row as its only tag
        let under_api: Vec<(String, String, Vec<String>)> = listed
            .iter()
            .filter(|(_, path, _)| path.starts_with("/api/v1/"))
            .cloned()
            .collect();
        let mut table: Vec<(String, String, Vec<String>)> = CLASSES
            .iter()
            .map(|(method, path, class)| {
                (
                    method.as_str().to_uppercase(),
                    (*path).to_string(),
                    vec![class.as_str().to_string()],
                )
            })
            .collect();
        table.sort();
        assert_eq!(
            under_api, table,
            "the document and the table say the same routes"
        );

        // outside the API: the way in and the mint, of the session, and
        // nothing more
        let outside: Vec<String> = listed
            .iter()
            .filter(|(_, path, _)| !path.starts_with("/api/v1/"))
            .map(|(method, path, tags)| format!("{method} {path} {tags:?}"))
            .collect();
        assert_eq!(
            outside,
            ["GET /enter [\"session\"]", "POST /mint [\"session\"]"]
        );
    }

    #[test]
    fn the_table_is_person_writes_and_document_routes_plus_reads() {
        let mut seen = BTreeSet::new();
        for (method, path, class) in CLASSES {
            assert!(
                seen.insert((method.as_str().to_string(), (*path).to_string())),
                "{method} {path}: twice in the table"
            );
            assert!(path.starts_with("/api/v1/"), "{path}: under the API");
            let is_write = matches!(method.as_str(), "POST" | "PUT" | "PATCH" | "DELETE");
            let is_docs_route = path.contains("/documents") || path.starts_with("/api/v1/ocr/");
            assert_eq!(
                matches!(class, Class::Person),
                is_write
                    || is_docs_route
                    || matches!(
                        *path,
                        "/api/v1/grants" | "/api/v1/indexing" | "/api/v1/transfer/file"
                    ),
                "{method} {path}: check the person-only routes including the local inspection"
            );
        }
        assert_eq!(
            CLASSES
                .iter()
                .filter(|(_, _, class)| matches!(class, Class::Person))
                .count(),
            37,
            "person-only operations include local indexing and grants inspection"
        );
        assert_eq!(
            Class::Person.as_str(),
            "person",
            "the word the document marks the person's routes with"
        );
        assert_eq!(Class::PersonOrTool.as_str(), "person-or-tool");
    }

    #[test]
    fn the_document_is_openapi_31_and_says_what_the_api_is() {
        let document = written();
        assert!(
            document["openapi"]
                .as_str()
                .expect("the version of OpenAPI")
                .starts_with("3.1"),
            "{}",
            document["openapi"]
        );
        assert_eq!(
            document["info"]["title"],
            "Engramma — the local API of the app"
        );
        assert_eq!(document["info"]["version"], env!("CARGO_PKG_VERSION"));
        let description = document["info"]["description"]
            .as_str()
            .expect("the description of the API");
        for word in [
            "loopback",
            "HttpOnly",
            "Origin",
            "X-Engramma-CSRF",
            "Content-Type: application/json",
            "v0.7.1-b",
            // who signs is said whole: the person's hand, the device, the bulk
            "signed `user@app`",
            "signed by the device",
            "`user@bulk-revert`",
        ] {
            assert!(description.contains(word), "{word}: {description}");
        }
        // the tags the operations are marked with are the tags of the document
        let tags: Vec<&str> = document["tags"]
            .as_array()
            .expect("the tags of the document")
            .iter()
            .map(|tag| tag["name"].as_str().expect("a tag is a word"))
            .collect();
        assert_eq!(tags, ["person", "person-or-tool", "session"]);
        // the tag of the person's routes says who signs, exceptions included
        let person = document["tags"][0]["description"]
            .as_str()
            .expect("the tag says what it is for");
        for word in [
            "Signed `user@app`",
            "Signed by the device",
            "`user@bulk-revert`",
        ] {
            assert!(person.contains(word), "{word}: {person}");
        }

        // one id of its own per operation, and no id twice
        let mut ids = Vec::new();
        for (path, item) in document["paths"].as_object().expect("paths: an object") {
            for method in ["get", "post", "put", "delete", "patch", "head", "options"] {
                if let Some(operation) = item.get(method) {
                    ids.push(
                        operation["operationId"]
                            .as_str()
                            .unwrap_or_else(|| panic!("no id: {} {}: {}", method, path, operation))
                            .to_string(),
                    );
                }
            }
        }
        assert_eq!(ids.len(), CLASSES.len() + 2, "{ids:?}");
        let unique: BTreeSet<String> = ids.iter().cloned().collect();
        assert_eq!(unique.len(), ids.len(), "no id twice: {ids:?}");
    }

    #[test]
    fn a_body_that_refuses_an_unknown_key_says_so() {
        let document = written();
        let schemas = document["components"]["schemas"]
            .as_object()
            .expect("the schemas of the document");
        // the bodies that read a key the body does not have as a
        // refusal (`#[serde(deny_unknown_fields)]`): the document says so
        for name in [
            "RestoreBody",
            "DecisionBody",
            "RevertBody",
            "BulkBody",
            "RestrictBody",
            "NoteBody",
            "AddDocumentUrlBody",
            "ForgetDocumentBody",
        ] {
            assert_eq!(
                schemas[name]["additionalProperties"],
                Value::Bool(false),
                "{name}: the body refuses a key that is not its own, and the document says so"
            );
        }
    }

    #[test]
    fn a_table_that_lies_is_refused_with_the_server_s_fault() {
        // the check reads the declaration it is given: a table with a
        // route the router does not have is refused, 500 ENGINE, with
        // the words of the disagreement — never a document served wrong
        let (_, mut api) = super::super::declared().split_for_parts();
        let honest = agree(&api);
        assert!(honest.is_ok(), "{honest:?}");

        // a path of the document leaves: the table now says too much
        let removed = api.paths.paths.remove("/api/v1/cells/{cell}/tags");
        assert!(removed.is_some());
        let refused = agree(&api).expect_err("a row without a route");
        assert!(
            refused.contains("the table has GET /api/v1/cells/{cell}/tags, the router does not"),
            "{refused}"
        );
        // …and what the refusal becomes to a client: the server's own 500
        // `ENGINE`, the words kept in its message — read off the very road
        // `document()` takes
        let built = Err(refused);
        let on_the_wire = said(&built).expect_err("a lying table is refused");
        let (status, code, message) = on_the_wire.parts();
        assert_eq!(
            (status, code),
            (axum::http::StatusCode::INTERNAL_SERVER_ERROR, "ENGINE")
        );
        assert!(
            message.contains("the table has GET /api/v1/cells/{cell}/tags, the router does not"),
            "{message}"
        );

        // and a tag changed on a route: the row says `person-or-tool`,
        // the document says `person`
        let (_, mut api) = super::super::declared().split_for_parts();
        let session = api
            .paths
            .paths
            .get_mut("/api/v1/session")
            .expect("the session route");
        session.get.as_mut().expect("a GET").tags = Some(vec!["person".into()]);
        let refused = agree(&api).expect_err("a tag that is not the class of its row");
        assert!(
            refused.contains("GET /api/v1/session is tagged") && refused.contains("person-or-tool"),
            "{refused}"
        );
    }

    #[test]
    fn the_document_is_built_once_a_process() {
        // nothing of the state is in the document — no port, no cell, no
        // session — so one value serves every request of the process: the
        // SAME value, not one built per request
        let (first, again) = (written(), written());
        assert!(std::ptr::eq(first, again), "one document per process");
    }

    /// Whether a schema cites the component `name`, wherever it holds
    /// it: a reference of its own, or one under a `oneOf`.
    fn cites(schema: &Value, name: &str) -> bool {
        let wanted = format!("#/components/schemas/{name}");
        match schema {
            Value::Object(fields) => {
                fields.get("$ref").is_some_and(|found| found == &wanted)
                    || fields.values().any(|value| cites(value, name))
            }
            Value::Array(items) => items.iter().any(|value| cites(value, name)),
            _ => false,
        }
    }

    /// Whether a schema takes `null` — a type that lists it, or a
    /// `oneOf` that holds it.
    fn nullable(schema: &Value) -> bool {
        schema["type"]
            .as_array()
            .is_some_and(|types| types.contains(&Value::String("null".into())))
            || schema["oneOf"]
                .as_array()
                .is_some_and(|one| one.iter().any(|it| it["type"] == "null"))
    }

    /// The properties of a schema, by name, sorted.
    fn properties(schemas: &Value, schema: &str) -> Vec<String> {
        let mut names: Vec<String> = schemas[schema]["properties"]
            .as_object()
            .unwrap_or_else(|| panic!("{schema}: no properties: {}", schemas[schema]))
            .keys()
            .cloned()
            .collect();
        names.sort();
        names
    }

    /// One property of a schema.
    fn schema_value<'a>(schemas: &'a Value, schema: &str, field: &str) -> &'a Value {
        &schemas[schema]["properties"][field]
    }

    #[test]
    fn what_is_an_object_says_so_and_what_is_any_json_does_not() {
        let document = written();
        let schemas = &document["components"]["schemas"];
        // the verdict of a review: an object or nothing — free by nature,
        // whatever the reviewer wrote. (The rows that were objects too —
        // the devices, the models, the grants — are typed now, says the
        // test after this one.)
        for (schema, field) in [("ProposalOut", "review"), ("DecisionOut", "review")] {
            assert_eq!(
                schemas[schema]["properties"][field]["type"],
                serde_json::json!(["object", "null"]),
                "{schema}.{field}: an object or nothing"
            );
        }
        // what the wire answers for the subject of an act (`act_json`
        // writes it): a string — `tool:<id>`, `host:*`, a label — or
        // nothing; never an object
        assert_eq!(
            schemas["ActOut"]["properties"]["subject"]["type"],
            serde_json::json!(["string", "null"]),
            "ActOut.subject: as `act_json` writes it"
        );
        let schema_of = |method: &str, path: &str| document["paths"][path][method].clone();
        assert_eq!(
            schema_of("get", "/api/v1/openapi.json")["responses"]["200"]["content"]["application/json"]
                ["schema"]["type"],
            "object",
            "the document itself: an object"
        );
        // and what is any JSON stays unsaid: the value of an extension
        assert_eq!(
            schemas["NoteOut"]["properties"]["x"]["items"]["prefixItems"][1],
            serde_json::json!({})
        );
    }

    /// v0.7.1: what the document typed as a bare object is a row now —
    /// the devices, the sync of the served cell, the models, the policy,
    /// the grants — and the body of the policy's PUT is a document of its
    /// own. The app reads them without a cast, from the structs the CLI
    /// prints.
    #[test]
    fn what_was_a_bare_object_is_typed_now() {
        let document = written();
        let schemas = &document["components"]["schemas"];
        let property = |schema: &str, field: &str| schemas[schema]["properties"][field].clone();

        // the devices: rows of three strings, and the row of the sync —
        // or nothing, when the cell is not shared
        let devices = property("DevicesOut", "devices");
        assert_eq!(devices["type"], "array", "{devices}");
        assert!(cites(&devices, "DeviceOut"), "{devices}");
        assert_eq!(
            properties(schemas, "DeviceOut"),
            ["device", "name", "transport"]
        );
        for field in ["name", "device", "transport"] {
            assert_eq!(
                schema_value(schemas, "DeviceOut", field)["type"],
                "string",
                "DeviceOut.{field}"
            );
        }
        let sync = property("DevicesOut", "sync");
        assert!(cites(&sync, "SyncOut") && nullable(&sync), "{sync}");
        assert_eq!(
            properties(schemas, "SyncOut"),
            [
                "cell", "epoch", "frontier", "head", "pending", "unsent", "waiting"
            ]
        );
        assert_eq!(schema_value(schemas, "SyncOut", "cell")["type"], "string");
        for integer in ["head", "frontier", "pending", "epoch", "unsent", "waiting"] {
            assert_eq!(
                schema_value(schemas, "SyncOut", integer)["type"],
                "integer",
                "SyncOut.{integer}"
            );
        }

        // the models: two strings, three integers, whether it is
        // downloaded, and the state the cell gives it — or nothing
        let models = property("ModelsOut", "models");
        assert_eq!(models["type"], "array", "{models}");
        assert!(cites(&models, "ModelOut"), "{models}");
        assert_eq!(
            properties(schemas, "ModelOut"),
            [
                "bytes",
                "dim",
                "downloaded",
                "id",
                "max_tokens",
                "model_id",
                "state"
            ]
        );
        for text in ["id", "model_id"] {
            assert_eq!(
                schema_value(schemas, "ModelOut", text)["type"],
                "string",
                "ModelOut.{text}"
            );
        }
        for integer in ["dim", "max_tokens", "bytes"] {
            assert_eq!(
                schema_value(schemas, "ModelOut", integer)["type"],
                "integer",
                "ModelOut.{integer}"
            );
        }
        assert_eq!(
            schema_value(schemas, "ModelOut", "downloaded")["type"],
            "boolean"
        );
        let state = schema_value(schemas, "ModelOut", "state");
        assert!(
            state["type"]
                .as_array()
                .is_some_and(|t| t.contains(&Value::String("string".into())))
                && nullable(state),
            "{state}"
        );

        // the policy: the same document from the GET and from the PUT
        for schema in ["PolicyShowOut", "PolicyPutOut"] {
            assert_eq!(
                property(schema, "policy")["$ref"],
                "#/components/schemas/PolicyDoc",
                "{schema}.policy: the document, typed"
            );
        }
        // and the body of the PUT is a document of its own, which says it
        // refuses a key that is not one of its own — as the route does, by hand
        let body = &document["paths"]["/api/v1/cells/{cell}/policy"]["put"]["requestBody"]["content"]
            ["application/json"]["schema"];
        assert_eq!(body["$ref"], "#/components/schemas/PolicyPutBody", "{body}");
        assert_eq!(
            schemas["PolicyPutBody"]["additionalProperties"],
            Value::Bool(false),
            "the policy's body refuses a key that is not one of the six"
        );

        // the grants: a concession with its tracts, a request that waits,
        // a tool
        for (field, row) in [
            ("grants", "GrantOut"),
            ("queue", "AskOut"),
            ("tools", "ToolOut"),
        ] {
            let listed = property("GrantsView", field);
            assert_eq!(listed["type"], "array", "GrantsView.{field}: {listed}");
            assert!(cites(&listed, row), "GrantsView.{field}: {listed}");
        }
        assert_eq!(
            properties(schemas, "GrantOut"),
            [
                "actions", "actor", "answers", "cell", "id", "in_force", "note", "subject",
                "tracts"
            ]
        );
        assert_eq!(
            properties(schemas, "AskOut"),
            [
                "actions", "at", "cell", "closed", "id", "note", "subject", "until"
            ]
        );
        assert_eq!(
            properties(schemas, "ToolOut"),
            ["actor", "client", "id", "label", "oauth_grant", "source"]
        );
        // a tract of a concession: from when, until when, with what, on
        // which cells — `*`, one cell's name, or every cell but these
        assert!(cites(
            schema_value(schemas, "GrantOut", "tracts"),
            "TractOut"
        ));
        assert_eq!(
            properties(schemas, "TractOut"),
            ["actions", "cells", "from", "until"]
        );
        assert!(cites(
            schema_value(schemas, "TractOut", "cells"),
            "TractCells"
        ));
        let cells = schemas["TractCells"]["oneOf"]
            .as_array()
            .unwrap_or_else(|| {
                panic!(
                    "TractCells: a string or an object: {}",
                    schemas["TractCells"]
                )
            });
        assert!(
            cells.iter().any(|it| it["type"] == "string"),
            "a string, `*` or a cell's name: {cells:?}"
        );
        assert!(
            cells
                .iter()
                .any(|it| it["properties"]["except"]["type"] == "array"),
            "or an object with `except`: {cells:?}"
        );
        // ONE branch of `string`: a `oneOf` is «exactly one», and two would
        // refuse every string — `*` and a cell's name are one variant
        assert_eq!(
            cells.iter().filter(|it| it["type"] == "string").count(),
            1,
            "one string branch: {cells:?}"
        );
        // and nothing else: no shape that prints nothing is in the list
        assert!(
            cells
                .iter()
                .all(|it| it["type"] == "string" || it["properties"]["except"]["type"] == "array"),
            "a string or an object with `except`, and only those: {cells:?}"
        );
        // the subject and the actions are the registry's own words: strings
        for (schema, field) in [
            ("GrantOut", "subject"),
            ("AskOut", "subject"),
            ("AskOut", "cell"),
            ("AskOut", "at"),
            ("GrantOut", "note"),
            ("AskOut", "note"),
            ("ToolOut", "source"),
            ("ToolOut", "label"),
        ] {
            assert_eq!(
                schema_value(schemas, schema, field)["type"],
                "string",
                "{schema}.{field}"
            );
        }
        for (schema, field) in [
            ("GrantOut", "actor"),
            ("GrantOut", "cell"),
            ("GrantOut", "answers"),
            ("TractOut", "until"),
            ("AskOut", "until"),
            ("ToolOut", "actor"),
            ("ToolOut", "client"),
            ("ToolOut", "oauth_grant"),
        ] {
            assert_eq!(
                schema_value(schemas, schema, field)["type"],
                serde_json::json!(["string", "null"]),
                "{schema}.{field}: a string, or nothing"
            );
        }
        for (schema, field) in [
            ("GrantOut", "actions"),
            ("AskOut", "actions"),
            ("TractOut", "actions"),
        ] {
            let actions = schema_value(schemas, schema, field);
            assert_eq!(
                (actions["type"].clone(), actions["items"]["type"].clone()),
                (serde_json::json!("array"), serde_json::json!("string")),
                "{schema}.{field}"
            );
        }
        assert_eq!(
            schema_value(schemas, "GrantOut", "in_force")["type"],
            "boolean"
        );
        // a request is closed with a word, or not closed: nothing, while it waits
        assert!(cites(
            schema_value(schemas, "AskOut", "closed"),
            "ClosedOut"
        ));
        assert_eq!(
            schemas["ClosedOut"]["enum"],
            serde_json::json!(["granted", "denied"])
        );
        // nothing that may be absent is required
        for (schema, field) in [
            ("GrantOut", "actor"),
            ("GrantOut", "cell"),
            ("GrantOut", "answers"),
            ("TractOut", "until"),
            ("AskOut", "until"),
            ("AskOut", "closed"),
            ("ToolOut", "actor"),
            ("ToolOut", "client"),
            ("ToolOut", "oauth_grant"),
        ] {
            let required = schemas[schema]["required"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            assert!(
                !required.contains(&Value::String(field.to_string())),
                "{schema}.{field} may be nothing: it cannot be required"
            );
        }
    }

    /// v0.7.1: the policy has six fields, and the document says exactly
    /// those — in the body of the PUT and in the document it answers — the
    /// list `policy set` takes and `merged` refuses by ([`crate::POLICY_FIELDS`]).
    /// Each is optional and nullable; the two words the engine spells are
    /// enums.
    #[test]
    fn the_policy_body_and_document_name_exactly_the_policy_fields() {
        let document = written();
        let schemas = &document["components"]["schemas"];
        let mut policy_fields: Vec<String> = crate::POLICY_FIELDS
            .iter()
            .map(|field| field.to_string())
            .collect();
        policy_fields.sort();
        for schema in ["PolicyPutBody", "PolicyDoc"] {
            assert_eq!(
                properties(schemas, schema),
                policy_fields,
                "{schema}: the six fields, and only those"
            );
            assert!(
                schemas[schema]
                    .get("required")
                    .is_none_or(|required| required.as_array().is_some_and(|r| r.is_empty())),
                "{schema}: no field is required, {}",
                schemas[schema]["required"]
            );
            for field in &policy_fields {
                assert!(
                    nullable(&schemas[schema]["properties"][field]),
                    "{schema}.{field}: null takes the field away"
                );
            }
        }
        let doc = |field: &str| schemas["PolicyDoc"]["properties"][field].clone();
        assert!(cites(&doc("write"), "WriteOut"), "{}", doc("write"));
        assert!(
            cites(&doc("allow_supersede"), "AllowSupersedeOut"),
            "{}",
            doc("allow_supersede")
        );
        assert_eq!(
            schemas["WriteOut"]["enum"],
            serde_json::json!(["off", "propose", "confirm", "auto"])
        );
        assert_eq!(
            schemas["AllowSupersedeOut"]["enum"],
            serde_json::json!(["none", "inferred", "any"])
        );
        assert_eq!(
            doc("reviewer")["type"],
            serde_json::json!(["string", "null"]),
            "{}",
            doc("reviewer")
        );
        assert_eq!(
            doc("min_confidence")["type"],
            serde_json::json!(["number", "null"]),
            "{}",
            doc("min_confidence")
        );
        assert_eq!(
            doc("max_auto_per_hour")["type"],
            serde_json::json!(["integer", "null"]),
            "{}",
            doc("max_auto_per_hour")
        );
        assert_eq!(
            doc("kinds")["type"],
            serde_json::json!(["array", "null"]),
            "{}",
            doc("kinds")
        );
    }
}
