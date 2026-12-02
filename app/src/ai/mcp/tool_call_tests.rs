use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use futures::future::{pending, ready};
use rmcp::model::{CallToolRequestParam, ErrorData};
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::{ServiceError, ServiceExt as _};
use serde_json::{json, Value};
use tokio::sync::{oneshot, Notify};
use tokio::task::JoinHandle;

use super::call_tool_with_deadline_inner;

#[derive(Clone, Copy)]
enum Reply {
    Success,
    ToolError,
    ProtocolError,
    HttpError,
    WrongId,
    EmptySse,
    StuckSend,
}

struct ServerState {
    reply: Reply,
    calls: AtomicUsize,
    cancellations: AtomicUsize,
    request_seen: Notify,
    cancelled: Notify,
}

struct TestServer {
    uri: String,
    state: Arc<ServerState>,
    task: JoinHandle<()>,
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn start_server(reply: Reply) -> TestServer {
    let state = Arc::new(ServerState {
        reply,
        calls: AtomicUsize::new(0),
        cancellations: AtomicUsize::new(0),
        request_seen: Notify::new(),
        cancelled: Notify::new(),
    });
    let router = Router::new()
        .route("/mcp", post(handle_post))
        .with_state(state.clone());
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let uri = format!("http://{}/mcp", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });
    TestServer { uri, state, task }
}

async fn handle_post(
    State(state): State<Arc<ServerState>>,
    Json(request): Json<Value>,
) -> Response {
    match request["method"].as_str().unwrap() {
        "initialize" => Json(json!({
            "jsonrpc": "2.0",
            "id": request["id"],
            "result": {
                "protocolVersion": "2025-03-26",
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "deadline-test", "version": "1"}
            }
        }))
        .into_response(),
        "notifications/initialized" => StatusCode::ACCEPTED.into_response(),
        "notifications/cancelled" => {
            state.cancellations.fetch_add(1, Ordering::SeqCst);
            state.cancelled.notify_one();
            StatusCode::ACCEPTED.into_response()
        }
        "tools/call" => {
            state.calls.fetch_add(1, Ordering::SeqCst);
            state.request_seen.notify_one();
            if request["params"]["name"] == "succeed" {
                return tool_result(request["id"].clone(), false);
            }
            match state.reply {
                Reply::Success => tool_result(request["id"].clone(), false),
                Reply::ToolError => tool_result(request["id"].clone(), true),
                Reply::ProtocolError => Json(json!({
                    "jsonrpc": "2.0", "id": request["id"],
                    "error": {"code": -32602, "message": "test protocol error"}
                }))
                .into_response(),
                Reply::HttpError => StatusCode::BAD_GATEWAY.into_response(),
                Reply::WrongId => tool_result(json!("unrelated"), false),
                Reply::EmptySse => ([("content-type", "text/event-stream")], "").into_response(),
                Reply::StuckSend => pending().await,
            }
        }
        _ => StatusCode::BAD_REQUEST.into_response(),
    }
}

fn tool_result(id: Value, is_error: bool) -> Response {
    Json(json!({
        "jsonrpc": "2.0", "id": id,
        "result": {"content": [{"type": "text", "text": "completed"}], "isError": is_error}
    }))
    .into_response()
}

fn params(name: &str) -> CallToolRequestParam {
    CallToolRequestParam {
        name: name.to_owned().into(),
        arguments: None,
    }
}

#[tokio::test]
async fn deadline_includes_connecting_without_dispatch() {
    let result = call_tool_with_deadline_inner(params("test"), pending(), ready(()), pending).await;
    assert!(result.unwrap_err().to_string().contains("工具尚未派发"));
}

#[tokio::test]
async fn connection_error_is_preserved() {
    let result = call_tool_with_deadline_inner(
        params("test"),
        ready(Err(ServiceError::McpError(ErrorData::internal_error(
            "test connection error",
            None,
        )))),
        pending(),
        pending,
    )
    .await;
    assert!(result
        .unwrap_err()
        .to_string()
        .contains("test connection error"));
}

#[tokio::test]
async fn successful_and_error_results_complete_without_retry() {
    for reply in [
        Reply::Success,
        Reply::ToolError,
        Reply::ProtocolError,
        Reply::HttpError,
    ] {
        let server = start_server(reply).await;
        let service =
            ().serve(StreamableHttpClientTransport::from_uri(server.uri.clone()))
                .await
                .unwrap();
        let result = tokio::time::timeout(
            Duration::from_secs(5),
            call_tool_with_deadline_inner(
                params("test"),
                ready(Ok(service.peer().clone())),
                pending(),
                pending,
            ),
        )
        .await
        .unwrap();
        match reply {
            Reply::Success => assert_eq!(result.unwrap().is_error, Some(false)),
            Reply::ToolError => assert_eq!(result.unwrap().is_error, Some(true)),
            Reply::ProtocolError => assert!(result
                .unwrap_err()
                .to_string()
                .contains("test protocol error")),
            Reply::HttpError => assert!(result.is_err()),
            Reply::WrongId | Reply::EmptySse | Reply::StuckSend => unreachable!(),
        }
        assert_eq!(server.state.calls.load(Ordering::SeqCst), 1);
        assert_eq!(server.state.cancellations.load(Ordering::SeqCst), 0);
        service.cancellation_token().cancel();
    }
}

#[tokio::test]
async fn missing_response_is_bounded_and_never_replays_the_tool() {
    for reply in [Reply::WrongId, Reply::EmptySse, Reply::StuckSend] {
        let server = start_server(reply).await;
        let service =
            ().serve(StreamableHttpClientTransport::from_uri(server.uri.clone()))
                .await
                .unwrap();
        let (expire, deadline) = oneshot::channel();
        let task = tokio::spawn(call_tool_with_deadline_inner(
            params("test"),
            ready(Ok(service.peer().clone())),
            async { deadline.await.unwrap() },
            || ready(()),
        ));
        tokio::time::timeout(Duration::from_secs(5), server.state.request_seen.notified())
            .await
            .unwrap();
        expire.send(()).unwrap();
        let result = tokio::time::timeout(Duration::from_secs(5), task)
            .await
            .unwrap()
            .unwrap();
        assert!(result.unwrap_err().to_string().contains("结果未知"));
        assert_eq!(server.state.calls.load(Ordering::SeqCst), 1);
        service.cancellation_token().cancel();
    }
}

#[tokio::test]
async fn timeout_cancels_only_the_request_and_keeps_other_calls_usable() {
    let server = start_server(Reply::WrongId).await;
    let service =
        ().serve(StreamableHttpClientTransport::from_uri(server.uri.clone()))
            .await
            .unwrap();
    let (expire, deadline) = oneshot::channel();
    let task = tokio::spawn(call_tool_with_deadline_inner(
        params("test"),
        ready(Ok(service.peer().clone())),
        async { deadline.await.unwrap() },
        pending,
    ));
    tokio::time::timeout(Duration::from_secs(5), server.state.request_seen.notified())
        .await
        .unwrap();
    expire.send(()).unwrap();
    assert!(tokio::time::timeout(Duration::from_secs(5), task)
        .await
        .unwrap()
        .unwrap()
        .is_err());
    tokio::time::timeout(Duration::from_secs(5), server.state.cancelled.notified())
        .await
        .unwrap();
    let result = tokio::time::timeout(
        Duration::from_secs(5),
        call_tool_with_deadline_inner(
            params("succeed"),
            ready(Ok(service.peer().clone())),
            pending(),
            pending,
        ),
    )
    .await
    .unwrap();
    assert!(result.is_ok());
    assert_eq!(server.state.calls.load(Ordering::SeqCst), 2);
    assert_eq!(server.state.cancellations.load(Ordering::SeqCst), 1);
    service.cancellation_token().cancel();
}
