use simple_logger::manager::resolve_log_path;
use std::path::PathBuf;

use uuid::Uuid;

/// MCP 每个活动日志最多 10 MiB，保留 5 份历史；单条日志不拆分。
#[cfg(not(target_family = "wasm"))]
pub fn mcp_log_rotation_config() -> Option<simple_logger::RotationConfig> {
    simple_logger::RotationConfig::new(10 * 1024 * 1024, 5)
}

pub fn relative_log_file_path_from_uuid(uuid: &Uuid) -> PathBuf {
    PathBuf::from(format!("{uuid}.log"))
}

/// The path to the file where an MCP server's log gets written.
pub fn log_file_path_from_uuid(uuid: &Uuid) -> PathBuf {
    resolve_log_path("mcp", relative_log_file_path_from_uuid(uuid))
}
