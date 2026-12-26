// SPDX-License-Identifier: Apache-2.0
//! Device-local folder controls. The person chooses an existing documents cell.
//! Paths are accepted only from the person, never from MCP or a replicated note.
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// The body of the folder route: the same on every system, so its contract
/// is one. The fields are read by the import from a folder, which is Unix's
/// alone — elsewhere the route answers that it is not supported.
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[cfg_attr(not(unix), expect(dead_code))]
pub struct FolderBody {
    #[serde(default)]
    pub all_formats: bool,
    pub action: String,
    pub directory: Option<String>,
    pub source: Option<String>,
    pub assistant_name: Option<String>,
    pub actor: Option<String>,
    pub preview: Option<String>,
    pub project_id: Option<String>,
}
#[derive(Serialize, ToSchema, Default)]
pub struct FolderOut {
    pub selected: String,
    pub preview: String,
    pub files: Vec<String>,
    pub skipped: usize,
    pub stored: usize,
    pub unchanged: usize,
    pub linked: usize,
    pub errors: Vec<String>,
    pub missing: Vec<String>,
}
#[derive(Serialize, ToSchema)]
pub struct FolderLinkOut {
    pub all_formats: bool,
    pub source: String,
    pub directory: String,
    pub assistant_name: Option<String>,
    pub actor: String,
    pub generation: String,
    pub project_ids: Vec<String>,
}
#[derive(Serialize, ToSchema)]
pub struct FolderVersionOut {
    pub folder: String,
    pub item: String,
    pub source: String,
    pub label: String,
    pub document: String,
    pub created: String,
    pub latest: bool,
}
