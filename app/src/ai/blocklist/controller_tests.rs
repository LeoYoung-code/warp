use super::*;
use crate::ai::agent::{AIAgentActionId, AnyFileContent, ReadFilesFailedFile, ReadFilesResult};

fn persist_read_result(result: ReadFilesResult) -> warp_multi_agent_api::Message {
    BlocklistAIController::byop_action_result_message(
        "request-1",
        &AIAgentActionResult {
            id: AIAgentActionId::from("read-call".to_string()),
            task_id: TaskId::new("task-1".to_string()),
            result: AIAgentActionResultType::ReadFiles(result),
        },
    )
}

fn persisted_json(message: &warp_multi_agent_api::Message) -> serde_json::Value {
    let Some(message::Message::ToolCallResult(result)) = &message.message else {
        panic!("expected tool call result")
    };
    assert_eq!(result.tool_call_id, "read-call");
    assert!(result.result.is_none());
    serde_json::from_str(&message.server_message_data).expect("valid BYOP result JSON")
}

#[test]
fn byop_read_result_persistence_keeps_partial_failure_metadata() {
    let message = persist_read_result(ReadFilesResult::Success {
        files: vec![FileContext::new(
            "ok.txt".to_string(),
            AnyFileContent::StringContent("hello".to_string()),
            None,
            None,
        )],
        failed_files: vec![ReadFilesFailedFile {
            path: "large.bin".to_string(),
            message: "File is too large".to_string(),
        }],
    });
    let result = persisted_json(&message);
    assert_eq!(message.task_id, "task-1");
    assert_eq!(result["status"], "partial_success");
    assert_eq!(result["files"][0]["content"], "hello");
    assert_eq!(result["failed_files"][0]["path"], "large.bin");
    assert_eq!(result["failed_files"][0]["message"], "File is too large");
}

#[test]
fn byop_read_result_persistence_keeps_success_and_full_failure_status() {
    let success = persist_read_result(ReadFilesResult::Success {
        files: Vec::new(),
        failed_files: Vec::new(),
    });
    assert_eq!(persisted_json(&success)["status"], "ok");
    let failure = persist_read_result(ReadFilesResult::Error(
        "missing.txt: File does not exist".to_string(),
    ));
    assert_eq!(persisted_json(&failure)["status"], "error");
    assert_eq!(
        persisted_json(&failure)["message"],
        "missing.txt: File does not exist"
    );
}

#[test]
#[serial_test::serial]
fn byop_persisted_failed_reads_redact_secrets_without_changing_local_result() {
    struct ResetSecretPatterns;
    impl Drop for ResetSecretPatterns {
        fn drop(&mut self) {
            crate::terminal::model::set_user_and_enterprise_secret_regexes(
                std::iter::empty(),
                std::iter::empty(),
            );
        }
    }
    crate::terminal::model::set_user_and_enterprise_secret_regexes(
        [&regex::Regex::new("zap-secret-fixture").expect("secret fixture pattern")],
        std::iter::empty(),
    );
    let _reset = ResetSecretPatterns;
    let failed_files = vec![ReadFilesFailedFile {
        path: "/tmp/zap-secret-fixture/file.bin".to_string(),
        message: "Cannot read zap-secret-fixture".to_string(),
    }];
    let result = ReadFilesResult::Success {
        files: vec![FileContext::new(
            "ok.txt".to_string(),
            AnyFileContent::StringContent("hello".to_string()),
            None,
            None,
        )],
        failed_files: failed_files.clone(),
    };
    let partial = persist_read_result(result.clone());
    assert!(!partial.server_message_data.contains("zap-secret-fixture"));
    assert!(partial.server_message_data.contains("******************"));
    let ReadFilesResult::Success {
        failed_files: original,
        ..
    } = result
    else {
        panic!("expected success")
    };
    assert_eq!(original, failed_files);
    let failure = persist_read_result(ReadFilesResult::Error(
        "/tmp/zap-secret-fixture: missing".to_string(),
    ));
    assert!(!failure.server_message_data.contains("zap-secret-fixture"));
    assert_eq!(persisted_json(&failure)["status"], "error");
}
