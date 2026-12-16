use serde_json::{json, Value};
use warp_multi_agent_api::call_mcp_tool_result::{self, success};
use warp_multi_agent_api::mcp_resource_content;

use super::*;

fn convert_mcp_response(response: Value) -> call_mcp_tool_result::Result {
    let result = serde_json::from_value(response).expect("有效的 MCP 响应");
    let converted =
        api::request::input::tool_call_result::Result::try_from(CallMCPToolResult::Success {
            result,
        })
        .expect("MCP 响应应能转换");
    let api::request::input::tool_call_result::Result::CallMcpTool(tool) = converted else {
        panic!("应返回 MCP 工具结果");
    };
    tool.result.expect("应包含工具结果")
}

fn mcp_success_results(response: Value) -> Vec<success::Result> {
    let call_mcp_tool_result::Result::Success(success) = convert_mcp_response(response) else {
        panic!("应返回成功结果");
    };
    success.results
}

#[test]
fn mcp_success_preserves_structured_content_without_text() {
    let records = json!({"记录": [{"id": 7, "name": "甲\n乙"}, null]});
    let results = mcp_success_results(json!({"content": [], "structuredContent": records}));
    let [entry] = results.as_slice() else {
        panic!("应仅返回一条结构化结果，实际为 {results:?}");
    };
    let Some(success::result::Result::Text(text)) = &entry.result else {
        panic!("结构化结果应使用 JSON 文本");
    };
    assert_eq!(serde_json::from_str::<Value>(&text.text).unwrap(), records);
}

#[test]
fn mcp_success_appends_structured_content_after_existing_items() {
    use success::result::{Image, Result, Text};

    let results = mcp_success_results(json!({
        "content": [
            {"type": "text", "text": "摘要"},
            {"type": "image", "data": "aW1hZ2U=", "mimeType": "image/png"},
            {"type": "resource", "resource": {
                "uri": "test://log", "text": "完成", "mimeType": "text/plain"
            }}
        ],
        "structuredContent": {"count": 2}
    }));
    let [summary, image, resource, structured] = results.as_slice() else {
        panic!("应保留三项原始内容并追加一项，实际为 {results:?}");
    };
    assert_eq!(
        summary.result,
        Some(Result::Text(Text {
            text: "摘要".into(),
        }))
    );
    assert_eq!(
        image.result,
        Some(Result::Image(Image {
            data: b"aW1hZ2U=".to_vec(),
            mime_type: "image/png".into(),
        }))
    );
    assert_eq!(
        resource.result,
        Some(Result::Resource(api::McpResourceContent {
            uri: "test://log".into(),
            content_type: Some(mcp_resource_content::ContentType::Text(
                mcp_resource_content::Text {
                    content: "完成".into(),
                    mime_type: "text/plain".into(),
                },
            )),
        }))
    );
    assert_eq!(
        structured.result,
        Some(Result::Text(Text {
            text: r#"{"count":2}"#.into(),
        }))
    );
}

#[test]
fn mcp_success_without_structured_content_preserves_text_only() {
    let results = mcp_success_results(json!({"content": [{"type": "text", "text": "原文"}]}));
    assert_eq!(
        results,
        vec![success::Result {
            result: Some(success::result::Result::Text(success::result::Text {
                text: "原文".into(),
            })),
        }]
    );
}

#[test]
fn mcp_success_does_not_repeat_matching_json_text() {
    let response = rmcp::model::CallToolResult::structured(json!({"id": 7}));
    let results = mcp_success_results(serde_json::to_value(response).unwrap());
    assert_eq!(
        results,
        vec![success::Result {
            result: Some(success::result::Result::Text(success::result::Text {
                text: r#"{"id":7}"#.into(),
            })),
        }]
    );
}

#[test]
fn mcp_structured_error_remains_an_error() {
    let result = convert_mcp_response(json!({
        "isError": true,
        "content": [{"type": "text", "text": "失败"}],
        "structuredContent": {"code": 42}
    }));
    assert_eq!(
        result,
        call_mcp_tool_result::Result::Error(call_mcp_tool_result::Error {
            message: r#"{"code":42}"#.into(),
        })
    );
}

#[test]
fn ask_user_question_skipped_by_auto_approve_converts_to_skipped_answers() {
    let result = api::request::input::tool_call_result::Result::from(
        AskUserQuestionResult::SkippedByAutoApprove {
            question_ids: vec!["q1".to_string(), "q2".to_string()],
        },
    );

    let api::request::input::tool_call_result::Result::AskUserQuestion(result) = result else {
        panic!("expected ask_user_question result");
    };

    let Some(api::ask_user_question_result::Result::Success(success)) = result.result else {
        panic!("expected success result");
    };

    assert_eq!(success.answers.len(), 2);
    assert_eq!(success.answers[0].question_id, "q1");
    assert_eq!(success.answers[1].question_id, "q2");
    assert!(matches!(
        success.answers[0].answer,
        Some(AskUserQuestionAnswer::Skipped(()))
    ));
    assert!(matches!(
        success.answers[1].answer,
        Some(AskUserQuestionAnswer::Skipped(()))
    ));
}
