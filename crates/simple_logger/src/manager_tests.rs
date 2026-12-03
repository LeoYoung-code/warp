use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
};

use warpui::r#async::executor::Background;

use super::LogManager;
use crate::{path_with_suffix, RotationConfig};

fn temp_path(name: &str) -> PathBuf {
    static NEXT_ID: AtomicUsize = AtomicUsize::new(0);
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "simple-logger-tests-{name}-{}-{id}",
        std::process::id()
    ))
}
fn cleanup_log_path(log_path: &Path) {
    let _ = std::fs::remove_file(log_path);
    if let Some(parent) = log_path.parent() {
        let _ = std::fs::remove_dir_all(parent);
    }
}

#[test]
fn register_resolved_path_reuses_stale_entries_after_drop() {
    let mut manager = LogManager::new();
    let executor = Arc::new(Background::default());
    let log_path = temp_path("re-register").join("server.log");

    let logger = manager
        .register_resolved_path(log_path.clone(), executor.clone(), None)
        .expect("initial registration should succeed");

    drop(logger);

    let logger = manager
        .register_resolved_path(log_path.clone(), executor, None)
        .expect("stale entry should be reclaimed after the logger is dropped");
    drop(logger);
    cleanup_log_path(&log_path);
}

#[test]
fn register_resolved_path_rejects_duplicate_active_loggers() {
    let mut manager = LogManager::new();
    let executor = Arc::new(Background::default());
    let log_path = temp_path("collision").join("server.log");

    let logger = manager
        .register_resolved_path(log_path.clone(), executor.clone(), None)
        .expect("initial registration should succeed");
    assert!(
        manager
            .register_resolved_path(log_path.clone(), executor, None)
            .is_err(),
        "live logger should block duplicate registration"
    );

    drop(logger);
    cleanup_log_path(&log_path);
}

#[test]
fn register_reclaims_closed_logger() {
    let mut manager = LogManager::new();
    let executor = Arc::new(Background::default());
    let log_path = temp_path("close-reclaim").join("server.log");

    let logger = manager
        .register_resolved_path(log_path.clone(), executor.clone(), None)
        .expect("initial registration should succeed");

    // Close the channel without dropping the logger — the Arc<LogFileWriter> is still alive.
    logger.close();

    let new_logger = manager
        .register_resolved_path(log_path.clone(), executor, None)
        .expect("closed logger should be reclaimed even when Arc is still alive");

    drop(logger);
    drop(new_logger);
    cleanup_log_path(&log_path);
}

fn wait_for<T>(deadline_ms: u64, label: &str, mut predicate: impl FnMut() -> Option<T>) -> T {
    let start = instant::Instant::now();
    let deadline = std::time::Duration::from_millis(deadline_ms);
    loop {
        if let Some(value) = predicate() {
            return value;
        }
        if start.elapsed() >= deadline {
            panic!(
                "wait_for({label}) timed out after {} ms",
                deadline.as_millis()
            );
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[test]
fn simple_logger_with_rotation_rolls_active_file_over_when_threshold_exceeded() {
    let mut manager = LogManager::new();
    let executor = Arc::new(Background::default());
    let log_path = temp_path("rotation-rolls-over").join("server.log");

    let rotation = RotationConfig::new(256, 3).expect("config should construct");

    let logger = manager
        .register_resolved_path(log_path.clone(), executor.clone(), Some(rotation))
        .expect("registration should succeed");

    for i in 0..10 {
        logger.log(format!(
            "log line {i} padded out so each entry is comfortably over fifty bytes"
        ));
    }
    logger.close();
    drop(logger);

    let rotated = path_with_suffix(&log_path, 1);
    wait_for(2000, "rotated `.1` to appear", || {
        if rotated.exists() {
            Some(())
        } else {
            None
        }
    });

    assert!(
        rotated.exists(),
        "rotation should have produced {:?}",
        rotated
    );
    let rotated_contents = std::fs::read_to_string(&rotated).expect("read rotated file");
    assert!(
        rotated_contents.contains("log line"),
        "rotated file should contain log lines, got: {:?}",
        rotated_contents
    );

    let _ = std::fs::remove_file(&log_path);
    for n in 1..=3 {
        let _ = std::fs::remove_file(path_with_suffix(&log_path, n));
    }
    if let Some(parent) = log_path.parent() {
        let _ = std::fs::remove_dir_all(parent);
    }
}

#[test]
fn simple_logger_without_rotation_does_not_rotate_even_at_high_volume() {
    let mut manager = LogManager::new();
    let executor = Arc::new(Background::default());
    let log_path = temp_path("no-rotation").join("server.log");

    let logger = manager
        .register_resolved_path(log_path.clone(), executor.clone(), None)
        .expect("registration should succeed");

    for i in 0..50 {
        logger.log(format!(
            "log line {i} padded out so each entry is comfortably over fifty bytes"
        ));
    }
    logger.close();
    drop(logger);

    wait_for(2000, "active file to be non-empty", || {
        if log_path.metadata().map(|m| m.len() > 0).unwrap_or(false) {
            Some(())
        } else {
            None
        }
    });

    assert!(
        !path_with_suffix(&log_path, 1).exists(),
        "no rotation should occur when config is None"
    );

    let _ = std::fs::remove_file(&log_path);
    if let Some(parent) = log_path.parent() {
        let _ = std::fs::remove_dir_all(parent);
    }
}

#[test]
fn simple_logger_rotation_failure_preserves_active_log_content() {
    let mut manager = LogManager::new();
    let executor = Arc::new(Background::default());
    let dir = temp_path("rotation-failure-preserves");
    let log_path = dir.join("server.log");

    let blocked_target = path_with_suffix(&log_path, 1);
    std::fs::create_dir_all(&blocked_target).expect("create blocking dir");
    std::fs::write(blocked_target.join("placeholder"), b"sentinel").expect("populate blocking dir");

    let rotation = RotationConfig::new(256, 1).expect("config should construct");
    let logger = manager
        .register_resolved_path(log_path.clone(), executor.clone(), Some(rotation))
        .expect("registration should succeed");

    for i in 0..10 {
        logger.log(format!(
            "log line {i} padded out so each entry is comfortably over fifty bytes"
        ));
    }
    logger.close();
    drop(logger);

    wait_for(2000, "active log to flush", || {
        std::fs::metadata(&log_path)
            .ok()
            .filter(|m| m.len() > 0)
            .map(|_| ())
    });

    let preserved = std::fs::read_to_string(&log_path).expect("read active log");
    assert!(
        preserved.contains("log line"),
        "active log content must be preserved when rotation fails; got: {preserved:?}",
    );

    assert!(
        blocked_target.is_dir(),
        "blocking directory must remain intact after failed rotation",
    );
    assert!(
        blocked_target.join("placeholder").is_file(),
        "blocking directory's contents must be unchanged",
    );

    let _ = std::fs::remove_file(&log_path);
    let _ = std::fs::remove_dir_all(&blocked_target);
    if let Some(parent) = log_path.parent() {
        let _ = std::fs::remove_dir_all(parent);
    }
}
