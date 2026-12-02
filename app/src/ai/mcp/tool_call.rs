use std::future::Future;
use std::time::Duration;

use futures::future::{select, Either};
use futures::FutureExt as _;
use rmcp::model::{
    CallToolRequest, CallToolRequestParam, CallToolResult, CancelledNotificationParam,
    ClientRequest, ErrorData, ServerResult,
};
use rmcp::service::PeerRequestOptions;
use rmcp::{Peer, RoleClient, ServiceError};
use warpui::r#async::Timer;

// 与上游保持一致：总预算包含连接、请求派发和等待响应。
const TOOL_CALL_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const CANCELLATION_TIMEOUT: Duration = Duration::from_secs(5);

pub(super) async fn call_tool_with_deadline(
    params: CallToolRequestParam,
    connect: impl Future<Output = Result<Peer<RoleClient>, ServiceError>>,
) -> Result<CallToolResult, ServiceError> {
    call_tool_with_deadline_inner(
        params,
        connect,
        Timer::after(TOOL_CALL_TIMEOUT).map(|_| ()),
        || Timer::after(CANCELLATION_TIMEOUT).map(|_| ()),
    )
    .await
}

async fn call_tool_with_deadline_inner<Connect, Deadline, CancellationDeadline, CancellationTimer>(
    params: CallToolRequestParam,
    connect: Connect,
    deadline: Deadline,
    cancellation_deadline: CancellationDeadline,
) -> Result<CallToolResult, ServiceError>
where
    Connect: Future<Output = Result<Peer<RoleClient>, ServiceError>>,
    Deadline: Future<Output = ()>,
    CancellationDeadline: FnOnce() -> CancellationTimer,
    CancellationTimer: Future<Output = ()>,
{
    let mut dispatch_started = false;
    let mut cancellation = None;
    let completed = {
        let operation = async {
            let peer = connect.await?;
            dispatch_started = true;
            // 将期限放在 rmcp 的派发和取消路径之外，避免发送阻塞拖住超时处理。
            let request = ClientRequest::CallToolRequest(CallToolRequest::new(params));
            let handle = peer
                .send_cancellable_request(request, PeerRequestOptions::no_options())
                .await?;
            cancellation = Some((peer, handle.id.clone()));
            match handle.await_response().await? {
                ServerResult::CallToolResult(result) => Ok(result),
                _ => Err(ServiceError::UnexpectedResponse),
            }
        };
        match select(Box::pin(operation), Box::pin(deadline)).await {
            Either::Left((result, _)) => Some(result),
            Either::Right(((), _)) => None,
        }
    };
    if let Some(result) = completed {
        return result;
    }

    if let Some((peer, request_id)) = cancellation {
        let cancel = peer.notify_cancelled(CancelledNotificationParam {
            request_id,
            reason: Some("MCP 工具调用超过总等待期限".to_owned()),
        });
        // 取消通知本身也可能阻塞，不能让它延长整个请求的等待时间。
        let _ = select(Box::pin(cancel), Box::pin(cancellation_deadline())).await;
    }

    let message = if dispatch_started {
        "MCP 工具调用超时，工具可能已经执行，结果未知，请勿自动重试。"
    } else {
        "MCP 连接超时，工具尚未派发。"
    };
    Err(ServiceError::McpError(ErrorData::internal_error(
        message, None,
    )))
}

#[cfg(test)]
#[path = "tool_call_tests.rs"]
mod tests;
