//! The agent's online change (specification 20 §7; specification 34, "Online change as a
//! request"): `runtime.compile_reload` and `runtime.reload` build the project and send its program
//! image with `bytecode.reload`, with `accept_broken_bindings: true` when the agent accepts the
//! bindings of the runtime's HMI that the new program breaks (specification 39 §16.4 item 6).

use std::fs;

use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{json, Value as JsonValue};

use super::{issue_cap, AgentCommandError, AgentServer};

impl AgentServer {
    pub(super) fn runtime_compile_reload(
        &self,
        params: RuntimeCompileReloadParams,
    ) -> Result<JsonValue, AgentCommandError> {
        let issues_limit = issue_cap::validate_issue_limit(params.issues_limit)?;
        let project_root = self.resolve_project_root(params.runtime.project.as_deref())?;
        let sources_root = params
            .runtime
            .sources_root
            .as_deref()
            .map(|path| self.resolve_project_source(&project_root, path))
            .transpose()?;
        let mut payload = match crate::workflow::compile_reload_payload(
            &self.workspace_root,
            &project_root,
            sources_root.as_deref(),
            params.runtime.endpoint,
            params.runtime.token,
            params.runtime.accept_broken_bindings,
            issues_limit,
        ) {
            Ok(payload) => payload,
            Err(error) => {
                let mut error = AgentCommandError::from_anyhow(error);
                error.message = issue_cap::bound_issue_lines(&error.message, issues_limit);
                return Err(error);
            }
        };
        if let Some(limit) = issues_limit {
            issue_cap::apply_issue_cap(&mut payload, limit);
        }
        Ok(payload)
    }

    pub(super) fn runtime_reload(
        &self,
        params: RuntimeReloadParams,
    ) -> Result<JsonValue, AgentCommandError> {
        let project_root = self.resolve_project_root(params.project.as_deref())?;
        let sources_root = params
            .sources_root
            .as_deref()
            .map(|path| self.resolve_project_subpath(&project_root, path))
            .transpose()?;
        let build = crate::build::build_json_payload(Some(project_root.clone()), sources_root)
            .map_err(AgentCommandError::from_anyhow)?;
        let program_path = project_root.join(trust_runtime::native::PROGRAM_IMAGE_FILE);
        let image = fs::read(&program_path).map_err(|error| {
            AgentCommandError::io(
                format!("failed to read '{}': {error}", program_path.display()),
                json!({
                    "path": program_path.display().to_string(),
                }),
            )
        })?;
        let control = crate::ctl::call_control_request(
            Some(project_root),
            params.endpoint,
            params.token,
            "bytecode.reload",
            Some(crate::workflow::reload_params(
                &image,
                params.accept_broken_bindings,
            )),
        )
        .map_err(AgentCommandError::from_anyhow)?;
        Ok(json!({
            "build": build,
            "reload": {
                "endpoint": control.endpoint,
                "result": control.result,
                "response": control.raw_response,
            }
        }))
    }
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub(super) struct RuntimeReloadParams {
    project: Option<String>,
    sources_root: Option<String>,
    endpoint: Option<String>,
    token: Option<String>,
    /// Accepts the bindings of the runtime's HMI that the new program breaks (specification 39
    /// §16.4 item 6): the reload then runs, and its result lists them (`broken`). Without it, a
    /// program that breaks one is refused with the bindings named.
    #[serde(default)]
    accept_broken_bindings: bool,
}

/// `runtime.compile_reload` — the runtime transaction params plus the
/// contract's opt-in `issues_limit` cap (`runtime.reload` shares the runtime
/// params but carries no top-level `issues` list, so it takes no cap).
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub(super) struct RuntimeCompileReloadParams {
    #[serde(flatten)]
    runtime: RuntimeReloadParams,
    issues_limit: Option<u64>,
}
