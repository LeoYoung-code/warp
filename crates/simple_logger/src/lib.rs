use std::{
    path::PathBuf,
    sync::{Arc, Weak},
};

use async_channel::Sender;
use async_fs::OpenOptions;
use futures::AsyncWriteExt as _;
use warpui::r#async::executor::{Background, BackgroundTask};

pub mod manager;

/// 按字节数轮转日志；每条日志写完再轮转，保证单条内容完整。
#[derive(Debug, Clone, Copy)]
pub struct RotationConfig {
    max_file_size_bytes: u64,
    max_rotation: usize,
}

impl RotationConfig {
    /// 大小或保留数量为零时关闭轮转，兼容已有日志调用方。
    pub fn new(max_file_size_bytes: u64, max_rotation: usize) -> Option<Self> {
        if max_file_size_bytes == 0 || max_rotation == 0 {
            None
        } else {
            Some(Self {
                max_file_size_bytes,
                max_rotation,
            })
        }
    }

    pub fn max_file_size_bytes(&self) -> u64 {
        self.max_file_size_bytes
    }

    pub fn max_rotation(&self) -> usize {
        self.max_rotation
    }
}

/// Shared state for a [`SimpleLogger`].
///
/// When all [`SimpleLogger`] clones are dropped, this is dropped too, which closes
/// the logging channel and lets the background writing task finish.
///
/// We also support explicit shutdown via [`SimpleLogger::close`]. That allows a
/// caller to mark a log stream as finished immediately, even if some incidental
/// clones are still alive briefly in background tasks or callback state.
pub(crate) struct LogFileWriter {
    log_tx: Sender<String>,
    _logging_task: BackgroundTask,
}

impl LogFileWriter {
    /// Returns true if the underlying channel has been closed.
    ///
    /// A closed writer is logically dead even if some [`Arc`] handles still
    /// exist, because it can no longer accept new log lines.
    pub(crate) fn is_closed(&self) -> bool {
        self.log_tx.is_closed()
    }
}

/// A simple file-based logger for server stderr output.
/// Writes timestamped log entries to a file asynchronously.
#[derive(Clone)]
pub struct SimpleLogger {
    // Cheaply cloneable reference to the log file writer.
    writer: Arc<LogFileWriter>,
}

impl SimpleLogger {
    /// Creates a new logger that writes to the specified file path.
    pub(crate) fn new(
        log_path: PathBuf,
        executor: Arc<Background>,
        rotation: Option<RotationConfig>,
    ) -> Self {
        let (log_tx, log_rx) = async_channel::unbounded::<String>();

        if let Some(directory) = log_path.parent() {
            let _ = std::fs::create_dir_all(directory);
        }

        let logging_task = executor.spawn(async move {
            let mut log_file = match open_truncated(&log_path).await {
                Ok(log_file) => log_file,
                Err(e) => {
                    log::warn!("Could not open file for logging: {:?}. {:?}", &log_path, e);
                    return;
                }
            };
            let mut written_bytes: u64 = 0;
            loop {
                match log_rx.recv().await {
                    Ok(log_line) => {
                        let formatted = format!(
                            "{} | {}\n",
                            chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f"),
                            log_line
                        );
                        let bytes = formatted.as_bytes();
                        let _ = log_file.write_all(bytes).await;
                        // Flush after each line to ensure logs are visible immediately
                        let _ = log_file.flush().await;
                        written_bytes = written_bytes.saturating_add(bytes.len() as u64);

                        if let Some(config) = rotation {
                            if written_bytes >= config.max_file_size_bytes {
                                // Windows 不允许重命名打开的文件，先关闭再轮转。
                                drop(log_file);
                                let rotation_failed =
                                    match perform_rotation(&log_path, config.max_rotation).await {
                                        Ok(()) => false,
                                        Err(e) => {
                                            log::warn!(
                                                "SimpleLogger: rotation failed for {:?}: {e}; \
                                             preserving existing log content and continuing \
                                             in append mode",
                                                &log_path,
                                            );
                                            true
                                        }
                                    };
                                // 轮转失败时保留已有内容，不能用截断方式重新打开。
                                let reopen = if rotation_failed {
                                    open_append(&log_path).await
                                } else {
                                    open_truncated(&log_path).await
                                };
                                log_file = match reopen {
                                    Ok(f) => f,
                                    Err(e) => {
                                        log::warn!(
                                            "SimpleLogger: failed to reopen {:?} after \
                                             rotation: {e}",
                                            &log_path,
                                        );
                                        return;
                                    }
                                };
                                written_bytes = if rotation_failed {
                                    async_fs::metadata(&log_path)
                                        .await
                                        .map(|m| m.len())
                                        .unwrap_or(0)
                                } else {
                                    0
                                };
                            }
                        }
                    }
                    Err(e) => {
                        log::warn!("SimpleLogger: channel closed: {e}");
                        break;
                    }
                }
            }

            // Final flush
            let _ = log_file.flush().await;
        });

        Self {
            writer: Arc::new(LogFileWriter {
                log_tx,
                _logging_task: logging_task,
            }),
        }
    }

    /// Log a message to the file.
    pub fn log(&self, message: String) {
        let _ = self.writer.log_tx.try_send(message);
    }

    /// Explicitly close the logger channel before all clones are dropped.
    ///
    /// This is useful when the caller wants "this log stream is finished" to be
    /// a first-class state, rather than waiting for every clone to be dropped.
    /// For example, a failed connection attempt may want to write a final error
    /// line, close the stream immediately, and let a later retry reclaim the
    /// same log path even if some transient clones have not been dropped yet.
    ///
    /// This is a no-op if the channel is already closed. Shutdown also happens
    /// automatically when the last [`SimpleLogger`] clone is dropped.
    pub fn close(&self) {
        self.writer.log_tx.close();
    }

    /// Returns a weak reference to the shared writer, used by [`manager::LogManager`]
    /// to track liveness without preventing shutdown.
    pub(crate) fn downgrade(&self) -> Weak<LogFileWriter> {
        Arc::downgrade(&self.writer)
    }
}

async fn open_truncated(path: &std::path::Path) -> std::io::Result<async_fs::File> {
    OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(path)
        .await
}

async fn open_append(path: &std::path::Path) -> std::io::Result<async_fs::File> {
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .await
}

pub(crate) async fn perform_rotation(
    base_path: &std::path::Path,
    max_rotation: usize,
) -> std::io::Result<()> {
    let oldest = path_with_suffix(base_path, max_rotation);
    if let Err(e) = async_fs::remove_file(&oldest).await {
        if e.kind() != std::io::ErrorKind::NotFound {
            log::debug!(
                "SimpleLogger: could not remove oldest rotation {:?}: {e}",
                oldest
            );
        }
    }

    for n in (1..max_rotation).rev() {
        let src = path_with_suffix(base_path, n);
        let dst = path_with_suffix(base_path, n + 1);
        if let Err(e) = async_fs::rename(&src, &dst).await {
            if e.kind() != std::io::ErrorKind::NotFound {
                log::debug!("SimpleLogger: could not rotate {:?} -> {:?}: {e}", src, dst,);
            }
        }
    }

    if base_path.exists() {
        async_fs::rename(base_path, path_with_suffix(base_path, 1)).await?;
    }

    Ok(())
}

pub(crate) fn path_with_suffix(base: &std::path::Path, n: usize) -> PathBuf {
    let mut s = base.as_os_str().to_owned();
    s.push(format!(".{n}"));
    PathBuf::from(s)
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;
