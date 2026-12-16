use super::*;

#[cfg(unix)]
#[test]
fn bash_startup_preserves_selected_binary_and_argv_zero() {
    use command::blocking::Command;
    use std::os::unix::fs::symlink;

    let root = tempfile::tempdir().unwrap();
    let bash = ["/bin/bash", "/usr/bin/bash"]
        .into_iter()
        .map(Path::new)
        .find(|path| path.exists())
        .expect("测试需要 Bash");
    for name in ["custom bash", r"it's a $shell\test"] {
        let dir = root.path().join(name);
        std::fs::create_dir(&dir).unwrap();
        let selected = dir.join("bash");
        symlink(bash, &selected).unwrap();
        let path = selected.to_str().unwrap();
        let mut args = arguments_for_session_spawning_command(path, ShellType::Bash);
        // 强制交互模式读取实际 rcfile，模拟从 Dock 启动时 PATH 只包含系统目录。
        args[1].push(r#" -i -c 'printf "\n%s\n%s\n" "$BASH" "$0"'"#);
        let output = Command::new(&selected)
            .args(args)
            .env_clear()
            .env("HOME", root.path())
            .env("PATH", "/usr/bin:/bin")
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        assert!(
            output
                .stdout
                .ends_with(format!("\n{path}\nbash\n").as_bytes()),
            "{output:?}"
        );
    }
}

#[test]
fn test_program_invalid_bash() {
    // This test assumes there is no bash binary at /some/weird/path/bash.
    let shell_path = "/some/weird/path/bash".to_owned();
    assert!(supported_shell_path_and_type(&shell_path).is_none());
}

#[test]
fn test_program_invalid_zsh() {
    // This test assumes there is no bash zsh at /some/weird/path/bash.
    let shell_path = "/some/weird/path/zsh".to_owned();
    assert!(supported_shell_path_and_type(&shell_path).is_none());
}

#[test]
fn test_program_unknown_shell() {
    let shell_path = "/some/weird/path/wtfsh".to_owned();
    assert!(supported_shell_path_and_type(&shell_path).is_none());
}

#[test]
fn test_trim_wsl_err_from_output() {
    assert_eq!(
        take_until_utf16_crlf(b"/bin/bash\n".to_vec()),
        b"/bin/bash\n".to_vec()
    );
    assert_eq!(
        take_until_utf16_crlf(b"/bin/bash\n\r\0\n\0W\0A\0R\0N\0I\0N\0G\0".to_vec()),
        b"/bin/bash\n".to_vec()
    );
}
