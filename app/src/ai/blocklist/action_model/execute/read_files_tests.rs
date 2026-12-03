use super::*;
use crate::ai::agent::{AnyFileContent, FileContext, FileLocations};

fn file(path: &str, content: &str) -> FileContext {
    FileContext::new(
        path.to_string(),
        AnyFileContent::StringContent(content.to_string()),
        None,
        None,
    )
}

#[test]
fn partial_read_keeps_successes_and_failure_reasons() {
    let files = vec![file("ok.txt", "hello")];
    let failed_files = vec![ReadFilesFailedFile {
        path: "missing.txt".to_string(),
        message: "File does not exist".to_string(),
    }];
    assert_eq!(
        read_files_result(files.clone(), failed_files.clone()),
        ReadFilesResult::Success {
            files,
            failed_files
        }
    );
}

#[test]
fn all_failed_reads_report_each_actual_reason() {
    let result = read_files_result(
        Vec::new(),
        vec![
            ReadFilesFailedFile {
                path: "large.bin".to_string(),
                message: "File is too large".to_string(),
            },
            ReadFilesFailedFile {
                path: "missing.txt".to_string(),
                message: "File does not exist".to_string(),
            },
        ],
    );
    let ReadFilesResult::Error(message) = result else {
        panic!("expected read error")
    };
    assert!(message.contains("large.bin: File is too large"));
    assert!(message.contains("missing.txt: File does not exist"));
}

#[test]
fn remote_mixed_response_keeps_success_and_structured_error() {
    let result = read_remote_files_result(remote_server::proto::ReadFileContextResponse {
        file_contexts: vec![remote_server::proto::FileContextProto {
            file_name: "/remote/ok.txt".to_string(),
            content: Some(
                remote_server::proto::file_context_proto::Content::TextContent("hello".to_string()),
            ),
            line_count: 1,
            ..Default::default()
        }],
        failed_files: vec![remote_server::proto::FailedFileRead {
            path: "/remote/large.bin".to_string(),
            error: Some(remote_server::proto::FileOperationError {
                message: "File is too large".to_string(),
            }),
        }],
    });
    let ReadFilesResult::Success {
        files,
        failed_files,
    } = result
    else {
        panic!("expected partial read")
    };
    assert_eq!(files[0].file_name, "/remote/ok.txt");
    assert_eq!(failed_files[0].message, "File is too large");
}

#[test]
fn remote_response_without_content_is_a_failure() {
    let result = read_remote_files_result(remote_server::proto::ReadFileContextResponse {
        file_contexts: vec![remote_server::proto::FileContextProto {
            file_name: "/remote/empty-response.txt".to_string(),
            ..Default::default()
        }],
        failed_files: Vec::new(),
    });
    let ReadFilesResult::Error(message) = result else {
        panic!("expected missing content error")
    };
    assert!(message.contains("Remote server returned no file content"));
}

#[cfg(feature = "local_fs")]
fn read_temp_files(
    dir: &tempfile::TempDir,
    names: &[&str],
    max_file: Option<usize>,
    max_batch: Option<usize>,
) -> super::super::ReadFileContextResult {
    let locations = names
        .iter()
        .map(|name| FileLocations {
            name: dir.path().join(name).to_string_lossy().to_string(),
            lines: Vec::new(),
        })
        .collect::<Vec<_>>();
    async_io::block_on(read_local_file_context(
        &locations, None, None, max_file, max_batch,
    ))
    .expect("read files")
}

#[cfg(feature = "local_fs")]
#[test]
fn local_mixed_read_keeps_contents_and_distinguishes_missing_oversized_and_invalid_image() {
    let dir = tempfile::TempDir::new().expect("temp dir");
    std::fs::write(dir.path().join("ok.txt"), b"hello\n").expect("write text");
    std::fs::write(dir.path().join("large.bin"), vec![0u8; 65]).expect("write binary");
    std::fs::write(dir.path().join("broken.png"), b"broken image").expect("write image");
    let result = read_temp_files(
        &dir,
        &["ok.txt", "missing.txt", "large.bin", "broken.png"],
        Some(64),
        None,
    );
    assert_eq!(result.file_contexts.len(), 1);
    assert_eq!(
        result.file_contexts[0].content,
        AnyFileContent::StringContent("hello\n".to_string())
    );
    assert_eq!(result.failed_files.len(), 3);
    assert_eq!(result.failed_files[0].message, "File does not exist");
    assert!(result.failed_files[1]
        .message
        .contains("65 bytes > 64 byte limit"));
    assert!(result.failed_files[2]
        .message
        .contains("could not be processed as an image"));
}

#[cfg(feature = "local_fs")]
#[test]
fn exhausted_batch_budget_does_not_claim_later_text_file_was_read() {
    let dir = tempfile::TempDir::new().expect("temp dir");
    std::fs::write(dir.path().join("first.bin"), [0u8; 4]).expect("write binary");
    std::fs::write(dir.path().join("second.txt"), b"hello").expect("write text");
    let result = read_temp_files(&dir, &["first.bin", "second.txt"], Some(100), Some(4));
    assert_eq!(result.file_contexts.len(), 1);
    assert_eq!(result.failed_files.len(), 1);
    assert_eq!(
        result.failed_files[0].message,
        "File read byte budget is exhausted"
    );
}

#[cfg(feature = "local_fs")]
#[test]
fn directory_failure_does_not_discard_other_files() {
    let dir = tempfile::TempDir::new().expect("temp dir");
    std::fs::create_dir(dir.path().join("folder")).expect("create dir");
    std::fs::write(dir.path().join("ok.txt"), b"hello").expect("write text");
    let result = read_temp_files(&dir, &["folder", "ok.txt"], None, None);
    assert_eq!(result.file_contexts.len(), 1);
    assert_eq!(result.failed_files[0].message, "Path is not a regular file");
}
