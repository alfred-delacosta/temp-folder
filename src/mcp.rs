use crate::config::{McpAuthMode, McpConfig};
use crate::state::{
    AppState, OpsError, decode_upload_content, is_loopback_host, parse_delete_mode,
};
use axum::Router;
use axum::extract::Request;
use axum::http::{StatusCode, header};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::Response;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{
    CallToolResult, ContentBlock, Implementation, ProtocolVersion, ServerCapabilities, ServerConfig,
};
use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
};
use rmcp::{ErrorData as McpError, ServerHandler, schemars, tool, tool_handler, tool_router};
use serde::Deserialize;
use std::net::SocketAddr;
use std::sync::Arc;

#[derive(Clone)]
pub struct TempFolderMcp {
    state: AppState,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct PathArgs {
    /// Relative path inside the temp folder, using `/` separators.
    path: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct DownloadArgs {
    /// Relative path inside the temp folder.
    path: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct UploadArgs {
    /// File name to write. Path components are stripped; use `folder` for a subfolder.
    name: String,
    /// File contents as text or base64, matching `encoding`.
    content: String,
    /// `text` (default) or `base64`.
    #[serde(default)]
    encoding: Option<String>,
    /// Optional relative subfolder inside the temp folder.
    #[serde(default)]
    folder: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct DeleteArgs {
    /// Relative path inside the temp folder.
    path: String,
    /// Optional override: `trash` or `permanent`. Defaults to the app Settings mode.
    #[serde(default)]
    mode: Option<String>,
}

#[tool_router]
impl TempFolderMcp {
    pub fn new(state: AppState) -> Self {
        Self { state }
    }

    #[tool(
        description = "List files in the managed temp folder with name, relative path, size in bytes, and seconds left before expiry (null when the timer is off)."
    )]
    fn list_files(&self) -> Result<CallToolResult, McpError> {
        let listed = self.state.list_file_entries();
        ok_json(&listed)
    }

    #[tool(
        description = "Download a file from the temp folder. Text files are returned as UTF-8 text; binary files as base64. Files larger than 10 MiB are rejected."
    )]
    fn download_file(
        &self,
        Parameters(args): Parameters<DownloadArgs>,
    ) -> Result<CallToolResult, McpError> {
        match self.state.download_bytes(&args.path) {
            Ok(file) => ok_json(&file),
            Err(err) => tool_error(err),
        }
    }

    #[tool(
        description = "Upload a file into the temp folder. Uses the same naming and collision rules as the web upload, records entered-at for the countdown, and notifies the live UI."
    )]
    fn upload_file(
        &self,
        Parameters(args): Parameters<UploadArgs>,
    ) -> Result<CallToolResult, McpError> {
        let encoding = args.encoding.as_deref().unwrap_or("text");
        let bytes = match decode_upload_content(&args.content, encoding) {
            Ok(bytes) => bytes,
            Err(err) => return tool_error(err),
        };
        match self
            .state
            .upload_bytes(&args.name, &bytes, args.folder.as_deref())
        {
            Ok(path) => ok_json(&serde_json::json!({ "ok": true, "path": path })),
            Err(err) => tool_error(err),
        }
    }

    #[tool(
        description = "Delete a file from the temp folder. Optional mode is trash or permanent; when omitted, the Settings deletion mode is used. Updates the live UI."
    )]
    fn delete_file(
        &self,
        Parameters(args): Parameters<DeleteArgs>,
    ) -> Result<CallToolResult, McpError> {
        let mode = match parse_delete_mode(args.mode.as_deref()) {
            Ok(mode) => mode,
            Err(err) => return tool_error(err),
        };
        match self.state.delete_relative(&args.path, mode) {
            Ok(()) => ok_json(&serde_json::json!({ "ok": true, "path": args.path })),
            Err(err) => tool_error(err),
        }
    }

    #[tool(
        description = "Open a file with the host machine default application, same as the web UI Open action."
    )]
    fn open_file(
        &self,
        Parameters(args): Parameters<PathArgs>,
    ) -> Result<CallToolResult, McpError> {
        match self.state.open_relative(&args.path) {
            Ok(()) => ok_json(&serde_json::json!({ "ok": true, "path": args.path })),
            Err(err) => tool_error(err),
        }
    }

    #[tool(
        description = "Reveal a file in the host machine file manager, same as the web UI Open in folder action."
    )]
    fn reveal_file(
        &self,
        Parameters(args): Parameters<PathArgs>,
    ) -> Result<CallToolResult, McpError> {
        match self.state.reveal_relative(&args.path) {
            Ok(()) => ok_json(&serde_json::json!({ "ok": true, "path": args.path })),
            Err(err) => tool_error(err),
        }
    }
}

#[tool_handler]
impl ServerHandler for TempFolderMcp {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(
            ServerCapabilities::builder()
                .enable_tools()
                .build(),
        )
        .with_server_info(Implementation::new(
            "temp-folder",
            env!("CARGO_PKG_VERSION"),
        ))
        .with_protocol_version(ProtocolVersion::V_2024_11_05)
        .with_instructions(
            "Temp Folder Manager MCP tools for listing, downloading, uploading, deleting, opening, and revealing files inside the managed temp folder only."
                .to_string(),
        )
    }
}

fn ok_json<T: serde::Serialize>(value: &T) -> Result<CallToolResult, McpError> {
    let text = serde_json::to_string_pretty(value)
        .map_err(|err| McpError::internal_error(err.to_string(), None))?;
    Ok(CallToolResult::success(vec![ContentBlock::text(text)]))
}

fn tool_error(err: OpsError) -> Result<CallToolResult, McpError> {
    Ok(CallToolResult::error(vec![ContentBlock::text(
        err.to_string(),
    )]))
}

#[derive(Clone)]
struct McpAuthState {
    mode: McpAuthMode,
    token: String,
}

pub fn authorize_mcp_request(
    mode: McpAuthMode,
    expected_token: &str,
    headers: &axum::http::HeaderMap,
) -> bool {
    match mode {
        McpAuthMode::None => true,
        McpAuthMode::Token => extract_bearer(headers)
            .map(|provided| provided == expected_token.trim())
            .unwrap_or(false),
    }
}

fn extract_bearer(headers: &axum::http::HeaderMap) -> Option<String> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    value
        .strip_prefix("Bearer ")
        .or_else(|| value.strip_prefix("bearer "))
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

async fn mcp_auth_middleware(
    axum::extract::State(auth): axum::extract::State<McpAuthState>,
    request: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    if authorize_mcp_request(auth.mode, &auth.token, request.headers()) {
        Ok(next.run(request).await)
    } else {
        Err(StatusCode::UNAUTHORIZED)
    }
}

/// Start the MCP Streamable HTTP listener on its own host/port when enabled and valid.
pub fn spawn_mcp_server(state: AppState) {
    let mcp = state.config.mcp.clone();
    if !mcp.enabled {
        tracing::info!("MCP server disabled (MCP_ENABLED=false)");
        return;
    }
    if let Err(err) = mcp.validate_for_listen() {
        tracing::error!("MCP server not started: {err}");
        return;
    }
    if mcp.auth == McpAuthMode::None {
        if is_loopback_host(&mcp.host) {
            tracing::warn!(
                "MCP server auth is off (MCP_AUTH=none); anyone who can reach http://{}:{}/mcp can use the tools",
                mcp.host,
                mcp.port
            );
        } else {
            tracing::warn!(
                "MCP server auth is off (MCP_AUTH=none) and MCP_HOST={} is not loopback; the MCP endpoint is wide open on the network",
                mcp.host
            );
        }
    }

    tokio::spawn(async move {
        if let Err(err) = serve_mcp(state, mcp).await {
            tracing::error!("MCP server stopped: {err}");
        }
    });
}

async fn serve_mcp(state: AppState, mcp: McpConfig) -> Result<(), String> {
    let service = StreamableHttpService::new(
        {
            let shared = state.clone();
            move || Ok(TempFolderMcp::new(shared.clone()))
        },
        Arc::new(LocalSessionManager::default()),
        StreamableHttpServerConfig::default().with_json_response(true),
    );
    let app = Router::new()
        .route_service("/mcp", service)
        .layer(from_fn_with_state(
            McpAuthState {
                mode: mcp.auth,
                token: mcp.token.clone(),
            },
            mcp_auth_middleware,
        ));

    let addr: SocketAddr = format!("{}:{}", mcp.host, mcp.port)
        .parse()
        .map_err(|err| format!("invalid MCP bind address: {err}"))?;
    tracing::info!(
        "MCP server listening on http://{addr}/mcp (auth={})",
        mcp.auth.as_str()
    );
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .map_err(|err| err.to_string())?;
    axum::serve(listener, app)
        .await
        .map_err(|err| err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    #[test]
    fn token_auth_accepts_matching_bearer() {
        let mut headers = axum::http::HeaderMap::new();
        headers.insert(
            header::AUTHORIZATION,
            HeaderValue::from_static("Bearer sixteen-chars!!!"),
        );
        assert!(authorize_mcp_request(
            McpAuthMode::Token,
            "sixteen-chars!!!",
            &headers
        ));
        assert!(!authorize_mcp_request(
            McpAuthMode::Token,
            "sixteen-chars!!!",
            &axum::http::HeaderMap::new()
        ));
    }

    #[test]
    fn none_auth_allows_missing_header() {
        assert!(authorize_mcp_request(
            McpAuthMode::None,
            "",
            &axum::http::HeaderMap::new()
        ));
    }
}
