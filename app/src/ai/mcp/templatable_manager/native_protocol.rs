use std::collections::HashMap;
use std::time::Duration;

use reqwest::{Response, StatusCode};
use rmcp::model::{
    ClientInfo, ClientJsonRpcMessage, ClientRequest, ErrorCode, InitializeRequest, ProtocolVersion,
    RequestId, ServerJsonRpcMessage, ServerResult,
};

use crate::ai::mcp::http_client::build_client_with_headers;

type ReqwestHttpTransport = rmcp::transport::StreamableHttpClientTransport<reqwest::Client>;

const PREFLIGHT_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_PREFLIGHT_BYTES: usize = 1024 * 1024;

#[derive(Debug, PartialEq)]
pub(super) enum PreflightResponse {
    Http(ProtocolVersion),
    Sse,
    Unauthorized,
}

fn preflight_error(message: impl Into<String>) -> rmcp::RmcpError {
    rmcp::RmcpError::transport_creation::<ReqwestHttpTransport>(message.into())
}

/// 只使用当前 rmcp 已完整支持的 initialize 协议，拒绝未知版本与无关错误触发的重试。
pub(super) async fn negotiate_protocol(
    url: &str,
    headers: &HashMap<String, String>,
    access_token: Option<&str>,
    client_info: ClientInfo,
) -> Result<PreflightResponse, rmcp::RmcpError> {
    negotiate_protocol_with_timeout(url, headers, access_token, client_info, PREFLIGHT_TIMEOUT)
        .await
}

async fn negotiate_protocol_with_timeout(
    url: &str,
    headers: &HashMap<String, String>,
    access_token: Option<&str>,
    client_info: ClientInfo,
    timeout: Duration,
) -> Result<PreflightResponse, rmcp::RmcpError> {
    let supported = [ProtocolVersion::LATEST, ProtocolVersion::V_2024_11_05];
    let mut version = ProtocolVersion::LATEST;
    let mut attempted = Vec::new();
    loop {
        attempted.push(version.clone());
        let (status, message) =
            send_initialize_request(url, headers, access_token, &client_info, &version, timeout)
                .await?;
        match status {
            StatusCode::NOT_FOUND | StatusCode::METHOD_NOT_ALLOWED => {
                return Ok(PreflightResponse::Sse);
            }
            StatusCode::UNAUTHORIZED => return Ok(PreflightResponse::Unauthorized),
            status if status.is_server_error() || status == StatusCode::FORBIDDEN => {
                return Err(preflight_error(format!("Unexpected status code: {status}")));
            }
            _ => {}
        }
        match message {
            Some(ServerJsonRpcMessage::Response(response)) => {
                if response.id != RequestId::Number(0) {
                    return Err(preflight_error(
                        "MCP initialize response ID does not match request",
                    ));
                }
                if !status.is_success() {
                    return Err(preflight_error(format!("Unexpected status code: {status}")));
                }
                let ServerResult::InitializeResult(result) = response.result else {
                    return Err(preflight_error(
                        "MCP preflight did not return an initialize result",
                    ));
                };
                if !supported.contains(&result.protocol_version) {
                    return Err(preflight_error(format!(
                        "Unsupported MCP protocol version: {}",
                        result.protocol_version
                    )));
                }
                return Ok(PreflightResponse::Http(result.protocol_version));
            }
            Some(ServerJsonRpcMessage::Error(response)) => {
                if response.id != RequestId::Number(0) {
                    return Err(preflight_error(
                        "MCP initialize error ID does not match request",
                    ));
                }
                let server_supported = response
                    .error
                    .data
                    .as_ref()
                    .and_then(|data| data.get("supported"))
                    .and_then(|value| {
                        serde_json::from_value::<Vec<ProtocolVersion>>(value.clone()).ok()
                    });
                // INVALID_PARAMS 加 supported 列表是旧服务器明确拒绝协议版本的信号。
                // 不能因为普通 400 或任意 JSON-RPC 错误重复 initialize。
                if response.error.code == ErrorCode::INVALID_PARAMS {
                    if let Some(server_supported) = server_supported {
                        if let Some(next) = supported.iter().find(|candidate| {
                            !attempted.contains(candidate) && server_supported.contains(candidate)
                        }) {
                            version = next.clone();
                            continue;
                        }
                    }
                }
                return Err(preflight_error(format!(
                    "MCP initialize rejected with JSON-RPC error {}: {}",
                    response.error.code.0, response.error.message
                )));
            }
            Some(ServerJsonRpcMessage::Request(_) | ServerJsonRpcMessage::Notification(_))
            | None => {
                return Err(preflight_error(format!(
                    "MCP preflight returned no initialize response (HTTP {status})"
                )));
            }
        }
    }
}

async fn send_initialize_request(
    url: &str,
    headers: &HashMap<String, String>,
    access_token: Option<&str>,
    client_info: &ClientInfo,
    version: &ProtocolVersion,
    timeout: Duration,
) -> Result<(StatusCode, Option<ServerJsonRpcMessage>), rmcp::RmcpError> {
    let mut info = client_info.clone();
    info.protocol_version = version.clone();
    let message = ClientJsonRpcMessage::request(
        ClientRequest::InitializeRequest(InitializeRequest::new(info)),
        RequestId::Number(0),
    );
    // initialize 之前尚未协商版本，不携带用户配置中可能过时的版本请求头。
    let headers = headers
        .iter()
        .filter(|(name, _)| !name.eq_ignore_ascii_case("mcp-protocol-version"))
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect();
    let mut request = build_client_with_headers(&headers)?
        .post(url)
        .timeout(timeout)
        .header(http::header::ACCEPT, "text/event-stream, application/json")
        .json(&message);
    if let Some(access_token) = access_token {
        request = request.bearer_auth(access_token);
    }
    let response = request
        .send()
        .await
        .map_err(|err| preflight_error(format!("MCP preflight request failed: {err}")))?;
    let status = response.status();
    if matches!(
        status,
        StatusCode::NOT_FOUND
            | StatusCode::METHOD_NOT_ALLOWED
            | StatusCode::UNAUTHORIZED
            | StatusCode::FORBIDDEN
    ) || status.is_server_error()
    {
        return Ok((status, None));
    }
    let message = read_preflight_response(response).await?;
    Ok((status, message))
}

async fn read_preflight_response(
    mut response: Response,
) -> Result<Option<ServerJsonRpcMessage>, rmcp::RmcpError> {
    let is_sse = response
        .headers()
        .get(http::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| {
            value
                .split(';')
                .next()
                .is_some_and(|mime| mime.trim().eq_ignore_ascii_case("text/event-stream"))
        });
    let mut remaining = MAX_PREFLIGHT_BYTES;
    let mut body = Vec::new();
    let mut event_data = String::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|err| preflight_error(format!("MCP preflight response failed: {err}")))?
    {
        remaining = remaining
            .checked_sub(chunk.len())
            .ok_or_else(|| preflight_error("MCP preflight response exceeds 1 MiB"))?;
        body.extend_from_slice(&chunk);
        if !is_sse {
            continue;
        }
        while let Some(end) = body.iter().position(|byte| *byte == b'\n') {
            let line = std::str::from_utf8(&body[..end])
                .map_err(|_| preflight_error("Invalid UTF-8 in MCP preflight SSE"))?
                .trim_end_matches('\r');
            if line.is_empty() {
                if !event_data.is_empty() {
                    let message: ServerJsonRpcMessage = serde_json::from_str(&event_data)
                        .map_err(|_| preflight_error("Invalid JSON in MCP preflight SSE"))?;
                    event_data.clear();
                    if matches!(
                        message,
                        ServerJsonRpcMessage::Response(_) | ServerJsonRpcMessage::Error(_)
                    ) {
                        return Ok(Some(message));
                    }
                }
            } else if let Some(data) = line.strip_prefix("data:") {
                event_data.push_str(data.strip_prefix(' ').unwrap_or(data));
                event_data.push('\n');
            }
            body.drain(..=end);
        }
    }
    if is_sse {
        Ok(None)
    } else {
        serde_json::from_slice(&body)
            .map(Some)
            .map_err(|_| preflight_error("Invalid JSON-RPC MCP preflight response"))
    }
}

#[cfg(test)]
#[path = "native_protocol_tests.rs"]
mod tests;
