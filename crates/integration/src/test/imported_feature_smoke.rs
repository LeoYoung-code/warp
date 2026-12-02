//! 在隔离的 Zsh 与真实 PTY 中验收本次移植的补全和 CLI Agent 识别。

use std::fs;
use std::time::Duration;

use settings::Setting as _;
use warp::features::FeatureFlag;
use warp::integration_testing::input::{input_contains_string, tab_completions_menu_is_open};
use warp::integration_testing::step::new_step_with_default_assertions;
use warp::integration_testing::terminal::util::{
    current_shell_starter_and_version, ExpectedExitStatus,
};
use warp::integration_testing::terminal::{
    assert_active_block_received_precmd, execute_command_for_single_terminal_in_tab,
    execute_long_running_command, run_completer, wait_until_bootstrapped_single_pane_for_tab,
};
use warp::integration_testing::view_getters::{
    single_input_suggestions_view_for_tab, single_input_view_for_tab, single_terminal_view_for_tab,
};
use warp::settings::InputSettings;
use warp::terminal::shell::ShellType;
use warp::terminal::CLIAgent;
use warpui::integration::TestStep;
use warpui::{async_assert, async_assert_eq, SingletonEntity};

use crate::util::{write_rc_files_for_test, ShellRcType};
use crate::Builder;

fn zsh_builder() -> Builder {
    FeatureFlag::NativeShellCompletions.set_enabled(true);
    FeatureFlag::AgentView.set_enabled(false);
    FeatureFlag::HOANotifications.set_enabled(false);
    Builder::new().set_should_run_test(|| {
        current_shell_starter_and_version().0.shell_type() == ShellType::Zsh
    })
}

fn configure_completions(builtin: bool, native: bool) -> TestStep {
    TestStep::new("配置补全来源并固定终端输入模式").with_action(move |app, window_id, _| {
        InputSettings::handle(app).update(app, |settings, ctx| {
            settings
                .warp_completions_enabled
                .set_value(builtin, ctx)
                .unwrap();
            settings
                .native_shell_completions_enabled
                .set_value(native, ctx)
                .unwrap();
            settings
                .completions_open_while_typing
                .set_value(false, ctx)
                .unwrap();
        });
        single_input_view_for_tab(app, window_id, 0).update(app, |input, ctx| {
            input.set_input_mode_terminal(true, ctx);
        });
    })
}

fn reset_input() -> TestStep {
    TestStep::new("关闭补全并清空草稿")
        .with_keystrokes(&["escape"])
        .with_action(|app, window_id, _| {
            single_input_view_for_tab(app, window_id, 0).update(app, |input, ctx| {
                input.clear_buffer_and_reset_undo_stack(ctx);
                input.set_input_mode_terminal(true, ctx);
            });
        })
}

fn assert_candidates(expected: &'static [&'static str]) -> TestStep {
    new_step_with_default_assertions("核对真实补全候选")
        .set_timeout(Duration::from_secs(15))
        .add_named_assertion("候选来自预期来源", move |app, window_id| {
            single_input_suggestions_view_for_tab(app, window_id, 0).read(app, |view, _| {
                async_assert!(
                    expected.iter().all(|expected| view
                        .items()
                        .iter()
                        .any(|item| item.text().contains(*expected))),
                    "补全候选不完整，实际候选：{:?}",
                    view.items()
                        .iter()
                        .map(|item| item.text())
                        .collect::<Vec<_>>()
                )
            })
        })
}

pub fn test_imported_native_completion_sources() -> Builder {
    zsh_builder()
        .with_setup(|utils| {
            let dir = utils.test_dir();
            fs::create_dir_all(dir.join("zap-smoke-one")).unwrap();
            fs::create_dir_all(dir.join("zap-smoke-two")).unwrap();
            write_rc_files_for_test(
                &dir,
                "autoload -Uz compinit\ncompinit -u -D\nfunction zap_smoke_command() { :; }\nfunction _zap_smoke_command() { compadd -- native-one native-two; }\ncompdef _zap_smoke_command zap_smoke_command\n",
                [ShellRcType::Zsh],
            );
        })
        .with_step(wait_until_bootstrapped_single_pane_for_tab(0))
        .with_step(configure_completions(false, true))
        .with_step(execute_command_for_single_terminal_in_tab(0, "cd \"$HOME\"".to_owned(), ExpectedExitStatus::Success, ()))
        .with_step(run_completer(0, "zap_smoke_command n").set_timeout(Duration::from_secs(15)))
        .with_step(assert_candidates(&["native-one", "native-two"]))
        .with_step(reset_input())
        .with_step(configure_completions(true, true))
        .with_step(run_completer(0, "zap_smoke_command n").set_timeout(Duration::from_secs(15)))
        .with_step(assert_candidates(&["native-one", "native-two"]))
        .with_step(reset_input())
        .with_step(configure_completions(true, false))
        .with_step(run_completer(0, "cd ./zap-smoke-").set_timeout(Duration::from_secs(15)))
        .with_step(assert_candidates(&["zap-smoke-one", "zap-smoke-two"]))
        .with_step(reset_input())
        .with_step(configure_completions(false, false))
        .with_step(
            new_step_with_default_assertions("关闭两种来源后不生成补全")
                .with_typed_characters(&["zap_smoke_command n"])
                .with_keystrokes(&["tab"])
                .set_post_step_pause(Duration::from_millis(250))
                .add_assertion(tab_completions_menu_is_open(0, false))
                .add_assertion(input_contains_string(0, "zap_smoke_command n".to_owned())),
        )
        .with_step(reset_input())
        .with_step(execute_command_for_single_terminal_in_tab(0, "printf '%s\\n' sources-ok".to_owned(), ExpectedExitStatus::Success, "sources-ok"))
}

fn native_failure_builder(rc: &'static str) -> Builder {
    zsh_builder()
        .with_setup(move |utils| {
            let dir = utils.test_dir();
            fs::create_dir_all(dir.join("zap-smoke-one")).unwrap();
            fs::create_dir_all(dir.join("zap-smoke-two")).unwrap();
            write_rc_files_for_test(&dir, rc, [ShellRcType::Zsh]);
        })
        .with_step(wait_until_bootstrapped_single_pane_for_tab(0))
        .with_step(configure_completions(false, true))
        .with_step(execute_command_for_single_terminal_in_tab(
            0,
            "cd \"$HOME\"".to_owned(),
            ExpectedExitStatus::Success,
            (),
        ))
        .with_step(
            run_completer(0, "zap_smoke_missing ./zap-smoke-").set_timeout(Duration::from_secs(15)),
        )
        .with_step(assert_candidates(&["zap-smoke-one", "zap-smoke-two"]))
        .with_step(reset_input())
        .with_step(execute_command_for_single_terminal_in_tab(
            0,
            "printf '%s\\n' fallback-pty-ok".to_owned(),
            ExpectedExitStatus::Success,
            "fallback-pty-ok",
        ))
}

pub fn test_imported_native_completion_without_compinit() -> Builder {
    native_failure_builder("unfunction _generic 2>/dev/null || true\n")
}

pub fn test_imported_native_completion_error_fallback() -> Builder {
    native_failure_builder(
        "autoload -Uz compinit\ncompinit -u -D\nfunction _generic() { return 1; }\n",
    )
}

fn assert_active_cli_agent(expected: Option<CLIAgent>) -> TestStep {
    TestStep::new("核对运行中命令的 Agent 识别").add_named_assertion(
        "识别结果与认证命令语义一致",
        move |app, window_id| {
            single_terminal_view_for_tab(app, window_id, 0).read(app, |view, ctx| {
                async_assert_eq!(view.active_cli_agent(ctx), expected)
            })
        },
    )
}

pub fn test_imported_cli_agent_auth_detection() -> Builder {
    FeatureFlag::HoaCodeReview.set_enabled(true);
    zsh_builder()
        .with_setup(|utils| {
            let dir = utils.test_dir();
            let bin = dir.join("smoke-bin");
            fs::create_dir_all(&bin).unwrap();
            for agent in ["codex", "claude"] {
                let path = bin.join(agent);
                fs::write(
                    &path,
                    "#!/bin/sh\nprintf '%s\\n' fake-agent-ready\nsleep 60\n",
                )
                .unwrap();
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt as _;
                    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
                }
            }
            write_rc_files_for_test(
                &dir,
                "export PATH=\"$HOME/smoke-bin:$PATH\"\n",
                [ShellRcType::Zsh],
            );
        })
        .with_step(wait_until_bootstrapped_single_pane_for_tab(0))
        .with_step(configure_completions(true, false))
        .with_step(execute_long_running_command(
            0,
            "codex login status".to_owned(),
        ))
        .with_step(assert_active_cli_agent(None))
        .with_step(
            new_step_with_default_assertions("结束认证命令")
                .with_keystrokes(&["ctrl-c"])
                .add_assertion(assert_active_block_received_precmd(0, 0)),
        )
        .with_step(execute_long_running_command(
            0,
            "claude auth status".to_owned(),
        ))
        .with_step(assert_active_cli_agent(None))
        .with_step(
            new_step_with_default_assertions("结束另一认证命令")
                .with_keystrokes(&["ctrl-c"])
                .add_assertion(assert_active_block_received_precmd(0, 0)),
        )
        .with_step(execute_long_running_command(
            0,
            "\"$HOME/smoke-bin/codex\" --smoke-session".to_owned(),
        ))
        .with_step(assert_active_cli_agent(Some(CLIAgent::Codex)))
        .with_step(
            new_step_with_default_assertions("结束正常 Agent 命令")
                .with_keystrokes(&["ctrl-c"])
                .add_assertion(assert_active_block_received_precmd(0, 0)),
        )
        .with_step(execute_command_for_single_terminal_in_tab(
            0,
            "printf '%s\\n' cli-smoke-ok".to_owned(),
            ExpectedExitStatus::Success,
            "cli-smoke-ok",
        ))
}
