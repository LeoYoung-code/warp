use super::*;
use crate::ai::agent::task::TaskId;
use crate::ai::agent::{
    AIAgentActionId, AIAgentActionResult, AIAgentActionResultType, FileContext, ReadFilesFailedFile,
};

fn action(result: ReadFilesResult) -> AIAgentActionResult {
    AIAgentActionResult {
        id: AIAgentActionId::from("read-call".to_string()),
        task_id: TaskId::new("task-1".to_string()),
        result: AIAgentActionResultType::ReadFiles(result),
    }
}

#[test]
fn byop_partial_read_serializes_success_and_failure_without_fake_files() {
    let result = action(ReadFilesResult::Success {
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
    let serialized = super::super::serialize_action_result(&result).expect("serialize read result");
    let value: Value = serde_json::from_str(&serialized).expect("valid JSON");
    assert_eq!(value["status"], "partial_success");
    assert_eq!(
        value["files"],
        json!([{ "path": "ok.txt", "content": "hello" }])
    );
    assert_eq!(
        value["failed_files"],
        json!([{ "path": "large.bin", "message": "File is too large" }])
    );
}

#[test]
fn byop_read_success_and_full_failure_keep_correct_status() {
    assert_eq!(
        serialize_client_result(&ReadFilesResult::Success {
            files: Vec::new(),
            failed_files: Vec::new()
        })["status"],
        "ok"
    );
    assert_eq!(
        serialize_client_result(&ReadFilesResult::Error(
            "missing.txt: File does not exist".to_string()
        )),
        json!({ "status": "error", "message": "missing.txt: File does not exist" })
    );
    assert_eq!(
        serialize_client_result(&ReadFilesResult::Cancelled)["status"],
        "cancelled"
    );
}
