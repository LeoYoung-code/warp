use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::http::{HeaderMap, Response};
use axum::response::IntoResponse as _;
use axum::routing::post;
use axum::{Json, Router};
use futures::StreamExt as _;
use serde_json::{json, Value};

use super::*;

fn client_info() -> ClientInfo {
    ClientInfo::default()
}

fn initialize_result(version: &str) -> Value {
    json!({
        "jsonrpc": "2.0", "id": 0,
        "result": {
            "protocolVersion": version,
            "capabilities": {},
            "serverInfo": { "name": "test", "version": "1" }
        }
    })
}

async fn serve(app: Router) -> (String, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/mcp", listener.local_addr().unwrap());
    let task = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (url, task)
}

#[tokio::test]
async fn preflight_sends_default_or_custom_user_agent_and_omits_protocol_header() {
    for user_agent in [None, Some("my-mcp-client/2")] {
        let app = Router::new().route(
            "/mcp",
            post(
                move |headers: HeaderMap, Json(request): Json<Value>| async move {
                    assert_eq!(
                        headers[http::header::USER_AGENT],
                        user_agent.unwrap_or("Zap-MCP-Client/1.0")
                    );
                    assert_eq!(headers[http::header::AUTHORIZATION], "Bearer test-token");
                    assert_eq!(headers["x-test-header"], "retained");
                    assert!(!headers.contains_key("mcp-protocol-version"));
                    assert_eq!(request["id"], 0);
                    assert_eq!(request["method"], "initialize");
                    Json(initialize_result("2025-03-26"))
                },
            ),
        );
        let (url, task) = serve(app).await;
        let mut headers = HashMap::from([
            ("x-test-header".to_owned(), "retained".to_owned()),
            ("MCP-Protocol-Version".to_owned(), "2099-01-01".to_owned()),
        ]);
        if let Some(user_agent) = user_agent {
            headers.insert("user-agent".to_owned(), user_agent.to_owned());
        }
        let result = negotiate_protocol(&url, &headers, Some("test-token"), client_info()).await;
        task.abort();
        assert_eq!(
            result.unwrap(),
            PreflightResponse::Http(ProtocolVersion::LATEST)
        );
    }
}

#[tokio::test]
async fn preflight_negotiates_supported_legacy_version_once() {
    let versions = Arc::new(Mutex::new(Vec::new()));
    let captured = versions.clone();
    let app = Router::new().route(
        "/mcp",
        post(move |Json(request): Json<Value>| {
            captured
                .lock()
                .unwrap()
                .push(request["params"]["protocolVersion"].clone());
            async move {
                if request["params"]["protocolVersion"] == "2025-03-26" {
                    (
                        StatusCode::BAD_REQUEST,
                        Json(json!({
                            "jsonrpc": "2.0", "id": 0,
                            "error": {"code": -32602, "message": "Unsupported protocol version",
                                "data": {"supported": ["2024-11-05"]}}
                        })),
                    )
                } else {
                    (StatusCode::OK, Json(initialize_result("2024-11-05")))
                }
            }
        }),
    );
    let (url, task) = serve(app).await;
    let result = negotiate_protocol(&url, &HashMap::new(), None, client_info()).await;
    task.abort();
    assert_eq!(
        result.unwrap(),
        PreflightResponse::Http(ProtocolVersion::V_2024_11_05)
    );
    assert_eq!(
        *versions.lock().unwrap(),
        vec![json!("2025-03-26"), json!("2024-11-05")]
    );
}

#[tokio::test]
async fn preflight_accepts_legacy_counteroffer() {
    let app = Router::new().route(
        "/mcp",
        post(|| async { Json(initialize_result("2024-11-05")) }),
    );
    let (url, task) = serve(app).await;
    let result = negotiate_protocol(&url, &HashMap::new(), None, client_info()).await;
    task.abort();
    assert_eq!(
        result.unwrap(),
        PreflightResponse::Http(ProtocolVersion::V_2024_11_05)
    );
}

#[tokio::test]
async fn preflight_reads_fragmented_sse_before_connection_closes() {
    let app = Router::new().route(
        "/mcp",
        post(|| async {
            let data = format!(
                ": heartbeat\r\n\r\ndata: {{\"jsonrpc\":\"2.0\",\"method\":\"notifications/message\",\"params\":{{\"level\":\"info\",\"data\":\"starting\"}}}}\r\n\r\ndata: {}\r\n\r\n",
                initialize_result("2025-03-26")
            );
            let stream = futures::stream::iter(
                data.into_bytes()
                    .into_iter()
                    .map(|byte| Ok::<_, std::io::Error>(vec![byte])),
            )
            .chain(futures::stream::pending());
            Response::builder()
                .header(http::header::CONTENT_TYPE, "text/event-stream; charset=utf-8")
                .body(Body::from_stream(stream))
                .unwrap()
        }),
    );
    let (url, task) = serve(app).await;
    let result = tokio::time::timeout(
        Duration::from_secs(2),
        negotiate_protocol(&url, &HashMap::new(), None, client_info()),
    )
    .await;
    task.abort();
    assert_eq!(
        result
            .expect("preflight must not wait for SSE EOF")
            .unwrap(),
        PreflightResponse::Http(ProtocolVersion::LATEST)
    );
}

#[tokio::test]
async fn preflight_does_not_retry_unrelated_or_uncorrelated_errors() {
    for (code, id, supported, expected_requests) in [
        (-32602, json!(99), json!(["2024-11-05"]), 1),
        (-32602, Value::Null, json!(["2024-11-05"]), 1),
        (-32603, json!(0), json!(["2024-11-05"]), 1),
        (-32602, json!(0), json!(["2099-01-01"]), 1),
        (-32602, json!(0), json!(["2024-11-05"]), 2),
    ] {
        let requests = Arc::new(Mutex::new(0));
        let captured = requests.clone();
        let app = Router::new().route(
            "/mcp",
            post(move || {
                *captured.lock().unwrap() += 1;
                let id = id.clone();
                let supported = supported.clone();
                async move {
                    Json(json!({
                        "jsonrpc": "2.0", "id": id,
                        "error": {"code": code, "message": "rejected", "data": {"supported": supported}}
                    }))
                }
            }),
        );
        let (url, task) = serve(app).await;
        let result = negotiate_protocol(&url, &HashMap::new(), None, client_info()).await;
        task.abort();
        assert!(result.is_err());
        assert_eq!(*requests.lock().unwrap(), expected_requests);
    }
}

#[tokio::test]
async fn preflight_rejects_invalid_success_responses() {
    for reply in [
        "{}".to_owned(),
        "not JSON".to_owned(),
        initialize_result("2099-01-01").to_string(),
        {
            let mut result = initialize_result("2025-03-26");
            result["id"] = json!(99);
            result.to_string()
        },
    ] {
        let app = Router::new().route(
            "/mcp",
            post(move || {
                let reply = reply.clone();
                async move { ([(http::header::CONTENT_TYPE, "application/json")], reply) }
            }),
        );
        let (url, task) = serve(app).await;
        let result = negotiate_protocol(&url, &HashMap::new(), None, client_info()).await;
        task.abort();
        assert!(result.is_err());
    }
}

#[tokio::test]
async fn preflight_preserves_http_transport_and_auth_signals() {
    for (status, expected) in [
        (StatusCode::NOT_FOUND, Some(PreflightResponse::Sse)),
        (StatusCode::METHOD_NOT_ALLOWED, Some(PreflightResponse::Sse)),
        (
            StatusCode::UNAUTHORIZED,
            Some(PreflightResponse::Unauthorized),
        ),
        (StatusCode::FORBIDDEN, None),
        (StatusCode::INTERNAL_SERVER_ERROR, None),
    ] {
        let app = Router::new().route("/mcp", post(move || async move { status }));
        let (url, task) = serve(app).await;
        let result = negotiate_protocol(&url, &HashMap::new(), None, client_info()).await;
        task.abort();
        match expected {
            Some(expected) => assert_eq!(result.unwrap(), expected),
            None => assert!(result.is_err()),
        }
    }
}

#[tokio::test]
async fn preflight_deadline_includes_response_body() {
    let app = Router::new().route(
        "/mcp",
        post(|| async {
            let stream = futures::stream::once(async {
                tokio::time::sleep(Duration::from_millis(250)).await;
                Ok::<_, std::io::Error>(initialize_result("2025-03-26").to_string())
            });
            Response::builder()
                .header(http::header::CONTENT_TYPE, "application/json")
                .body(Body::from_stream(stream))
                .unwrap()
                .into_response()
        }),
    );
    let (url, task) = serve(app).await;
    let result = negotiate_protocol_with_timeout(
        &url,
        &HashMap::new(),
        None,
        client_info(),
        Duration::from_millis(30),
    )
    .await;
    task.abort();
    assert!(result.is_err());
}

#[tokio::test]
async fn preflight_bounds_response_size() {
    let app = Router::new().route(
        "/mcp",
        post(|| async { " ".repeat(MAX_PREFLIGHT_BYTES + 1) }),
    );
    let (url, task) = serve(app).await;
    let result = negotiate_protocol(&url, &HashMap::new(), None, client_info()).await;
    task.abort();
    assert!(result.unwrap_err().to_string().contains("1 MiB"));
}
