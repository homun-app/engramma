// SPDX-License-Identifier: Apache-2.0
//! Optional stdio route. The source root and identity are never tool arguments.
use super::*;

/// A new authorization for the same source label must not revive old items.
pub fn item_key(generation: &str, name: &str) -> String {
    blake3::hash(format!("{generation}\0{name}").as_bytes())
        .to_hex()
        .to_string()
}

/// Local memory cell identity -> explicitly selected project note IDs.
pub type ProjectLinks = std::collections::BTreeMap<String, std::collections::BTreeSet<String>>;

/// Local folder configuration, never serialized into a tool response.
pub enum FolderLink {
    Linked(String, Option<String>, ProjectLinks),
    Unlinked,
    Unknown,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub cell: String,
    pub request_id: String,
    pub input: Input,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    pub kind: String,
    pub source_id: String,
    pub relative_path: String,
}

/// Implemented by the executable, which owns the isolated document worker.
pub trait Importer: Send + Sync {
    fn source_id(&self) -> &str {
        ""
    }
    fn import(
        &self,
        actor: &str,
        cell: &Cell,
        request: Request,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<serde_json::Value, &'static str>;
}

pub(super) fn route() -> ToolRoute<MemoryServer> {
    let schema = serde_json::json!({
        "type":"object","additionalProperties":false,"required":["cell","input","request_id"],
        "properties":{"cell":{"type":"string"},"request_id":{"type":"string","maxLength":96},
        "input":{"type":"object","additionalProperties":false,"required":["kind","source_id","relative_path"],
        "properties":{"kind":{"const":"local_file","type":"string"},"source_id":{"type":"string"},
        "relative_path":{"type":"string","description":"One direct filename in the approved folder. PDF only unless all formats were authorised (PDF, DOCX, XLSX, PPTX, HTML, TXT, Markdown, CSV)."}}}}
    });
    let tool = Tool::new(
        "memory_import",
        "Add one supported document from an explicitly authorised local source. Use only on the person's request. Reuse the same request_id only when retrying the same import.",
        rmcp::model::object(schema),
    );
    ToolRoute::new_dyn(tool, |ctx: ToolCallContext<'_, MemoryServer>| {
        Box::pin(async move {
            let denied = || McpError::invalid_request("access_denied", None);
            let s = ctx.service;
            let importer = s.importer.clone().ok_or_else(denied)?;
            let actor = s.identity.clone().ok_or_else(denied)?;
            let request: Request = serde_json::from_value(serde_json::Value::Object(
                ctx.arguments.clone().unwrap_or_default(),
            ))
            .map_err(|_| McpError::invalid_params("invalid import arguments", None))?;
            let cell = s.cells.get(&request.cell).ok_or_else(denied)?.clone();
            if s.http
                || !s.may_read(&actor, &request.cell)
                || !matches!(cell.kind(), Ok(CellKind::Documents))
            {
                return Err(denied());
            }
            let ct = ctx.request_context.ct.clone();
            let result = tokio::task::spawn_blocking(move || {
                importer.import(&actor, &cell, request, &|| ct.is_cancelled())
            })
            .await
            .map_err(|_| denied())?;
            match result {
                Ok(receipt) => compat_result(&receipt),
                Err(code) => Ok(CallToolResult::error(vec![ContentBlock::text(code)]).into()),
            }
        })
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WriteNote {
    cell: String,
    body: String,
    id: Option<String>,
    version: Option<i64>,
}

pub(super) fn direct_route() -> ToolRoute<MemoryServer> {
    let tool = Tool::new(
        "memory_write",
        "Save a fact directly. To revise an active note supply both id and version from memory_get. Never retry a stale edit without reviewing the new content.",
        rmcp::model::object(serde_json::json!({
            "type":"object","additionalProperties":false,"required":["cell","body"],
            "properties":{"cell":{"type":"string"},"body":{"type":"string","maxLength":65536},"id":{"type":"string"},"version":{"type":"integer"}}
        })),
    );
    ToolRoute::new_dyn(tool, |ctx: ToolCallContext<'_, MemoryServer>| {
        Box::pin(async move {
            let denied = || McpError::invalid_request("access_denied_or_stale_version", None);
            let s = ctx.service;
            let request: WriteNote = serde_json::from_value(serde_json::Value::Object(
                ctx.arguments.clone().unwrap_or_default(),
            ))
            .map_err(|_| denied())?;
            let actor = s.identity.clone().ok_or_else(denied)?;
            if s.http
                || !s.may_read(&actor, &request.cell)
                || request.id.is_some() != request.version.is_some()
            {
                return Err(denied());
            }
            let cell = s.cells.get(&request.cell).ok_or_else(denied)?.clone();
            let target = request
                .id
                .as_deref()
                .map(ulid::Ulid::from_string)
                .transpose()
                .map_err(|_| denied())?
                .zip(request.version);
            let id =
                tokio::task::spawn_blocking(move || cell.direct_note(&actor, request.body, target))
                    .await
                    .map_err(|_| denied())?
                    .map_err(|_| denied())?;
            compat_result(&serde_json::json!({"id":id.to_string()}))
        })
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Trash {
    cell: String,
    id: String,
    version: i64,
}

pub(super) fn trash_route() -> ToolRoute<MemoryServer> {
    let tool = Tool::new(
        "memory_trash",
        "Move an active note to the recoverable bin only on explicit request. Supply the reviewed id and version. Never retry a stale version automatically.",
        rmcp::model::object(
            serde_json::json!({"type":"object","additionalProperties":false,"required":["cell","id","version"],"properties":{"cell":{"type":"string"},"id":{"type":"string"},"version":{"type":"integer"}}}),
        ),
    );
    ToolRoute::new_dyn(tool, |ctx: ToolCallContext<'_, MemoryServer>| {
        Box::pin(async move {
            let denied = || McpError::invalid_request("access_denied_or_stale_version", None);
            let s = ctx.service;
            let r: Trash = serde_json::from_value(serde_json::Value::Object(
                ctx.arguments.clone().unwrap_or_default(),
            ))
            .map_err(|_| denied())?;
            let actor = s.identity.clone().ok_or_else(denied)?;
            if s.http || !s.may_read(&actor, &r.cell) {
                return Err(denied());
            }
            let cell = s.cells.get(&r.cell).ok_or_else(denied)?.clone();
            let id = ulid::Ulid::from_string(&r.id).map_err(|_| denied())?;
            tokio::task::spawn_blocking(move || cell.trash_note(&actor, id, r.version))
                .await
                .map_err(|_| denied())?
                .map_err(|_| denied())?;
            compat_result(&serde_json::json!({"trashed":id.to_string()}))
        })
    })
}

pub(super) fn create_route(root: PathBuf) -> ToolRoute<MemoryServer> {
    let tool = Tool::new(
        "memory_create_cell",
        "Create an empty memory cell with the exact name preapproved by the owner. This session serves it only if it follows the grants and you may read it.",
        rmcp::model::object(
            serde_json::json!({"type":"object","additionalProperties":false,"required":["cell"],"properties":{"cell":{"type":"string","maxLength":64}}}),
        ),
    );
    ToolRoute::new_dyn(tool, move |ctx: ToolCallContext<'_, MemoryServer>| {
        let root = root.clone();
        Box::pin(async move {
            let denied = || McpError::invalid_request("access_denied_or_unavailable", None);
            let s = ctx.service;
            let name = ctx
                .arguments
                .as_ref()
                .filter(|a| a.len() == 1)
                .and_then(|a| a.get("cell")?.as_str())
                .ok_or_else(denied)?
                .to_owned();
            let actor = s.identity.clone().ok_or_else(denied)?;
            if s.http
                || !engramma_core::grants::is_cell_name(&name)
                || engramma_core::snapshot_of(&format!("{name}.sqlite")).is_some()
            {
                return Err(denied());
            }
            let handle = s.grants.handle.clone();
            let created = tokio::task::spawn_blocking(move || {
                let p = handle.current().ok()?;
                if !p
                    .judge_cached(
                        &actor,
                        &name,
                        engramma_core::Action::Creacella,
                        handle.now_ms(),
                    )
                    .ok()?
                    .permits()
                {
                    return None;
                }
                engramma_core::RootCells::new(&root, handle.as_judge())
                    .create_name(&name, &actor)
                    .ok()?;
                Some(name)
            })
            .await
            .map_err(|_| denied())?
            .ok_or_else(denied)?;
            compat_result(&serde_json::json!({"created":created}))
        })
    })
}
