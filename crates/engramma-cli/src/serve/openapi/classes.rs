// SPDX-License-Identifier: Apache-2.0

//! v0.7.1: the table of the classes — one row for every operation of the
//! API under `/api/v1`, with who it is for. The router and its document
//! are declared once (each handler's `#[utoipa::path]`, which is both
//! where the router puts the route and what the document says of it);
//! this table is the second, independent word on the same routes, and the
//! tests hold the two together: the document lists exactly these
//! operations, and the tag of each is the class of its row.
//!
//! The file is compiled twice: by the binary (`serve::openapi::classes`)
//! and by the suite of the real binary (`tests/serve.rs` reads it by
//! path). So it depends on nothing of the crate: axum's `Method` alone.
//! Written once, never copied.

use axum::http::Method;

/// Who a route is for: the class of the actor that may call it. The
/// document marks every operation with its class, as the tag of the
/// operation ([`Class::as_str`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Class {
    /// Only the person: deciding a proposal, restoring a note, cancelling
    /// decisions, the concessions and their requests, the policy of the
    /// cell. Never asked of a tool. Signed `user@app`: the decision, the
    /// restore, the single revert and the policy; by the device: the four
    /// acts of the grants; `user@bulk-revert`: the bulk revert.
    Person,
    /// A read. Today it sits behind the person's session like everything
    /// under `/api/v1`; from v0.7.1-b the tools share it, each request
    /// with the signature of its own key.
    PersonOrTool,
}

impl Class {
    /// The word the document marks a route with: the tag of its
    /// operation.
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Self::Person => "person",
            Self::PersonOrTool => "person-or-tool",
        }
    }
}

/// Every operation under `/api/v1`: its method, its path as the document
/// writes it (`{cell}`, `{id}`, `{op}` for what the path carries), and
/// its class. The way in (`/enter`) and the mint (`/mint`) are not here:
/// they are outside the API and behind no session.
pub(crate) const CLASSES: &[(Method, &str, Class)] = &[
    // what the app asks first, and the document itself
    (Method::GET, "/api/v1/session", Class::PersonOrTool),
    (Method::GET, "/api/v1/capabilities", Class::PersonOrTool),
    (Method::GET, "/api/v1/openapi.json", Class::PersonOrTool),
    // the memory
    (
        Method::GET,
        "/api/v1/cells/{cell}/overview",
        Class::PersonOrTool,
    ),
    (
        Method::GET,
        "/api/v1/cells/{cell}/islands",
        Class::PersonOrTool,
    ),
    (
        Method::GET,
        "/api/v1/cells/{cell}/proposals",
        Class::PersonOrTool,
    ),
    (
        Method::GET,
        "/api/v1/cells/{cell}/notes",
        Class::PersonOrTool,
    ),
    (Method::POST, "/api/v1/cells/{cell}/notes", Class::Person),
    (
        Method::GET,
        "/api/v1/cells/{cell}/notes/{id}",
        Class::PersonOrTool,
    ),
    (
        Method::POST,
        "/api/v1/cells/{cell}/notes/{id}/restore",
        Class::Person,
    ),
    (
        Method::GET,
        "/api/v1/cells/{cell}/search",
        Class::PersonOrTool,
    ),
    (
        Method::GET,
        "/api/v1/cells/{cell}/neighbors",
        Class::PersonOrTool,
    ),
    (
        Method::GET,
        "/api/v1/cells/{cell}/timeline",
        Class::PersonOrTool,
    ),
    (
        Method::GET,
        "/api/v1/cells/{cell}/tags",
        Class::PersonOrTool,
    ),
    // the decisions on the queue and on the registry
    (
        Method::POST,
        "/api/v1/cells/{cell}/proposals/{id}/decision",
        Class::Person,
    ),
    (
        Method::GET,
        "/api/v1/cells/{cell}/decisions",
        Class::PersonOrTool,
    ),
    (
        Method::POST,
        "/api/v1/cells/{cell}/decisions/revert",
        Class::Person,
    ),
    (
        Method::POST,
        "/api/v1/cells/{cell}/decisions/{op}/revert",
        Class::Person,
    ),
    // the grants
    (Method::GET, "/api/v1/grants", Class::Person),
    (Method::POST, "/api/v1/grants/profile", Class::Person),
    (Method::POST, "/api/v1/grants/profiles", Class::Person),
    (Method::POST, "/api/v1/assistants/repair", Class::Person),
    (Method::POST, "/api/v1/verify", Class::Person),
    (Method::POST, "/api/v1/models/pull", Class::Person),
    (Method::POST, "/api/v1/models/use", Class::Person),
    (Method::POST, "/api/v1/assistants/link", Class::Person),
    (Method::POST, "/api/v1/grants/{id}/restrict", Class::Person),
    (Method::POST, "/api/v1/grants/{id}/revoke", Class::Person),
    (Method::POST, "/api/v1/asks/{id}/approve", Class::Person),
    (Method::POST, "/api/v1/asks/{id}/deny", Class::Person),
    // the other sections of the app
    (Method::GET, "/api/v1/devices", Class::PersonOrTool),
    (Method::GET, "/api/v1/assistants", Class::PersonOrTool),
    (
        Method::GET,
        "/api/v1/cells/{cell}/policy",
        Class::PersonOrTool,
    ),
    (Method::PUT, "/api/v1/cells/{cell}/policy", Class::Person),
    (Method::GET, "/api/v1/reviewers", Class::PersonOrTool),
    (Method::POST, "/api/v1/ocr", Class::Person),
    (Method::GET, "/api/v1/ocr/assets/{file}", Class::Person),
    (Method::GET, "/api/v1/indexing", Class::Person),
    (Method::GET, "/api/v1/models", Class::PersonOrTool),
    (Method::GET, "/api/v1/updates", Class::PersonOrTool),
    // the whole memory in one file, out and in
    (Method::POST, "/api/v1/transfer/export", Class::Person),
    (Method::GET, "/api/v1/transfer/file", Class::Person),
    (Method::POST, "/api/v1/transfer/import", Class::Person),
    (Method::POST, "/api/v1/transfer/apply", Class::Person),
    (
        Method::POST,
        "/api/v1/cells/{cell}/documents/folders",
        Class::Person,
    ),
    (Method::GET, "/api/v1/cells/{cell}/documents", Class::Person),
    (
        Method::POST,
        "/api/v1/cells/{cell}/documents",
        Class::Person,
    ),
    (
        Method::GET,
        "/api/v1/cells/{cell}/documents/{id}",
        Class::Person,
    ),
    (
        Method::PATCH,
        "/api/v1/cells/{cell}/documents/{id}",
        Class::Person,
    ),
    (
        Method::PUT,
        "/api/v1/cells/{cell}/documents/{id}/page",
        Class::Person,
    ),
    (
        Method::POST,
        "/api/v1/cells/{cell}/documents/{id}/ocr",
        Class::Person,
    ),
    (
        Method::PUT,
        "/api/v1/cells/{cell}/documents/{id}/ocr",
        Class::Person,
    ),
    (
        Method::POST,
        "/api/v1/cells/{cell}/documents/{id}/reprocess",
        Class::Person,
    ),
    (
        Method::GET,
        "/api/v1/cells/{cell}/documents/{id}/original",
        Class::Person,
    ),
    (
        Method::DELETE,
        "/api/v1/cells/{cell}/documents/{id}",
        Class::Person,
    ),
    (
        Method::PUT,
        "/api/v1/cells/{cell}/documents/{id}/passages/{pid}",
        Class::Person,
    ),
];
