// SPDX-License-Identifier: Apache-2.0
//! Optional stdio route. The source root and identity are never tool arguments.
use super::*;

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
        "relative_path":{"type":"string","description":"A single PDF filename within the approved folder."}}}}
    });
    let tool = Tool::new(
        "memory_import",
        "Add one PDF from an explicitly authorised local source. Use only on the person's request. Reuse the same request_id only when retrying the same import.",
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
