use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

use super::{path_with_suffix, perform_rotation, RotationConfig};

fn temp_dir(name: &str) -> PathBuf {
    static NEXT_ID: AtomicUsize = AtomicUsize::new(0);
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "simple-logger-rotation-{name}-{}-{id}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).expect("failed to create test temp dir");
    dir
}

fn write_file(path: &Path, contents: &[u8]) {
    fs::write(path, contents).expect("failed to write test fixture file");
}

fn read_to_string(path: &Path) -> String {
    fs::read_to_string(path).expect("failed to read file")
}

#[test]
fn rotation_config_zero_max_size_disables() {
    assert!(RotationConfig::new(0, 5).is_none());
}

#[test]
fn rotation_config_zero_max_rotation_disables() {
    assert!(RotationConfig::new(10 * 1024 * 1024, 0).is_none());
}

#[test]
fn rotation_config_both_zero_disables() {
    assert!(RotationConfig::new(0, 0).is_none());
}

#[test]
fn rotation_config_positive_values_construct() {
    let c = RotationConfig::new(1024, 5).expect("positive values should construct");
    assert_eq!(c.max_file_size_bytes(), 1024);
    assert_eq!(c.max_rotation(), 5);
}

#[test]
fn path_with_suffix_appends_dot_n_without_replacing_extension() {
    let base = Path::new("/tmp/foo/bar.log");
    let p = path_with_suffix(base, 3);
    assert_eq!(p, PathBuf::from("/tmp/foo/bar.log.3"));
}

#[test]
fn path_with_suffix_preserves_compound_extensions() {
    let base = Path::new("/tmp/foo/server.stderr.log");
    let p = path_with_suffix(base, 1);
    assert_eq!(p, PathBuf::from("/tmp/foo/server.stderr.log.1"));
}

#[test]
fn path_with_suffix_handles_no_extension() {
    let base = Path::new("/tmp/foo/logfile");
    let p = path_with_suffix(base, 7);
    assert_eq!(p, PathBuf::from("/tmp/foo/logfile.7"));
}

#[tokio::test]
async fn rotate_promotes_active_file_to_dot_one_when_no_prior_rotations() {
    let dir = temp_dir("first-rotation");
    let base = dir.join("server.log");
    write_file(&base, b"hello\n");

    perform_rotation(&base, 5)
        .await
        .expect("rotation should succeed");

    assert!(!base.exists(), "active file must be gone after rotation");
    assert_eq!(read_to_string(&path_with_suffix(&base, 1)), "hello\n");
    assert!(!path_with_suffix(&base, 2).exists());
}

#[tokio::test]
async fn rotate_shifts_prior_rotations_up_by_one() {
    let dir = temp_dir("shift");
    let base = dir.join("srv.log");
    write_file(&base, b"current\n");
    write_file(&path_with_suffix(&base, 1), b"previous\n");

    perform_rotation(&base, 5)
        .await
        .expect("rotation should succeed");

    assert!(!base.exists());
    assert_eq!(read_to_string(&path_with_suffix(&base, 1)), "current\n");
    assert_eq!(read_to_string(&path_with_suffix(&base, 2)), "previous\n");
    assert!(!path_with_suffix(&base, 3).exists());
}

#[tokio::test]
async fn rotate_discards_oldest_file_when_at_cap() {
    let dir = temp_dir("cap");
    let base = dir.join("server.log");
    write_file(&base, b"current\n");
    for n in 1..=3 {
        write_file(
            &path_with_suffix(&base, n),
            format!("rotated-{n}\n").as_bytes(),
        );
    }

    perform_rotation(&base, 3)
        .await
        .expect("rotation should succeed");

    assert!(!base.exists());
    assert_eq!(read_to_string(&path_with_suffix(&base, 1)), "current\n");
    assert_eq!(read_to_string(&path_with_suffix(&base, 2)), "rotated-1\n");
    assert_eq!(read_to_string(&path_with_suffix(&base, 3)), "rotated-2\n");
    assert!(!path_with_suffix(&base, 4).exists());
}

#[tokio::test]
async fn rotate_with_max_rotation_one_overwrites_dot_one() {
    let dir = temp_dir("max-one");
    let base = dir.join("server.log");
    write_file(&base, b"second\n");
    write_file(&path_with_suffix(&base, 1), b"first\n");

    perform_rotation(&base, 1)
        .await
        .expect("rotation should succeed");

    assert!(!base.exists());
    assert_eq!(read_to_string(&path_with_suffix(&base, 1)), "second\n");
    assert!(!path_with_suffix(&base, 2).exists());
}

#[tokio::test]
async fn rotate_tolerates_missing_intermediate_files() {
    let dir = temp_dir("sparse");
    let base = dir.join("server.log");
    write_file(&base, b"current\n");
    write_file(&path_with_suffix(&base, 4), b"old\n");

    perform_rotation(&base, 5)
        .await
        .expect("rotation should succeed despite gaps");

    assert!(!base.exists());
    assert_eq!(read_to_string(&path_with_suffix(&base, 1)), "current\n");
    assert!(!path_with_suffix(&base, 2).exists());
    assert!(!path_with_suffix(&base, 3).exists());
    assert!(!path_with_suffix(&base, 4).exists());
    assert_eq!(read_to_string(&path_with_suffix(&base, 5)), "old\n");
}

#[tokio::test]
async fn rotate_no_op_when_active_file_missing_but_still_shifts_rotated() {
    let dir = temp_dir("no-active");
    let base = dir.join("server.log");
    write_file(&path_with_suffix(&base, 1), b"one\n");
    write_file(&path_with_suffix(&base, 2), b"two\n");

    perform_rotation(&base, 5)
        .await
        .expect("rotation should succeed with no active file");

    assert!(!base.exists());
    assert!(!path_with_suffix(&base, 1).exists());
    assert_eq!(read_to_string(&path_with_suffix(&base, 2)), "one\n");
    assert_eq!(read_to_string(&path_with_suffix(&base, 3)), "two\n");
}

#[tokio::test]
async fn three_consecutive_rotations_preserve_order_and_discard_oldest() {
    let dir = temp_dir("three-rotations");
    let base = dir.join("server.log");

    write_file(&base, b"v1\n");
    perform_rotation(&base, 3).await.unwrap();
    assert_eq!(read_to_string(&path_with_suffix(&base, 1)), "v1\n");

    write_file(&base, b"v2\n");
    perform_rotation(&base, 3).await.unwrap();
    assert_eq!(read_to_string(&path_with_suffix(&base, 1)), "v2\n");
    assert_eq!(read_to_string(&path_with_suffix(&base, 2)), "v1\n");

    write_file(&base, b"v3\n");
    perform_rotation(&base, 3).await.unwrap();
    assert_eq!(read_to_string(&path_with_suffix(&base, 1)), "v3\n");
    assert_eq!(read_to_string(&path_with_suffix(&base, 2)), "v2\n");
    assert_eq!(read_to_string(&path_with_suffix(&base, 3)), "v1\n");

    write_file(&base, b"v4\n");
    perform_rotation(&base, 3).await.unwrap();
    assert_eq!(read_to_string(&path_with_suffix(&base, 1)), "v4\n");
    assert_eq!(read_to_string(&path_with_suffix(&base, 2)), "v3\n");
    assert_eq!(read_to_string(&path_with_suffix(&base, 3)), "v2\n");
    assert!(!path_with_suffix(&base, 4).exists());
}
