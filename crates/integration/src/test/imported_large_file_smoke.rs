use super::{new_builder, Builder};
use regex::Regex;
use warp::{
    integration_testing::{
        goto_line::{
            assert_cursor_at_line, assert_file_editor_text, assert_goto_line_dialog_is_open,
            open_goto_line_dialog,
        },
        step::new_step_with_default_assertions,
        tab::assert_pane_title,
        terminal::{
            execute_command_for_single_terminal_in_tab, util::ExpectedExitStatus,
            wait_until_bootstrapped_single_pane_for_tab,
        },
        view_getters::{pane_group_view, workspace_view},
    },
    workspace::WorkspaceAction,
};
use warpui::async_assert_eq;

use crate::util::write_all_rc_files_for_test;

fn large_file_content() -> String {
    let padding = "x".repeat(1024);
    (1..=512)
        .map(|line| format!("LINE-{line:04} {padding} 中文内容"))
        .collect::<Vec<_>>()
        .join("\n")
}

// 验证较大文件的真实打开、导航与编辑流程；超长单行阈值由布局单元测试覆盖。
pub fn test_imported_large_file_remains_editable() -> Builder {
    let original = large_file_content();
    let edited = original.replace("LINE-0512 ", "edited LINE-0512 ");

    new_builder()
        .with_setup(|utils| {
            let test_dir = utils.test_dir();
            write_all_rc_files_for_test(&test_dir, format!("cd {}", test_dir.display()));
            std::fs::write(test_dir.join("large_file.txt"), large_file_content())
                .expect("应创建隔离测试文件");
        })
        .with_step(wait_until_bootstrapped_single_pane_for_tab(0))
        .with_step(new_step_with_default_assertions("打开文件树").with_action(
            |app, window_id, _| {
                let workspace = workspace_view(app, window_id);
                app.update(|ctx| {
                    ctx.dispatch_typed_action_for_view(
                        window_id,
                        workspace.id(),
                        &WorkspaceAction::ToggleProjectExplorer,
                    );
                });
            },
        ))
        .with_step(
            new_step_with_default_assertions("通过文件树打开较大文件")
                .with_click_on_saved_position("file_tree_item:large_file.txt")
                .add_named_assertion("文件已打开为编辑器面板", |app, window_id| {
                    pane_group_view(app, window_id, 0).read(app, |group, _ctx| {
                        async_assert_eq!(group.pane_count(), 2, "应同时存在终端和编辑器")
                    })
                }),
        )
        .with_step(
            new_step_with_default_assertions("检查文件名和完整内容")
                .add_assertion(assert_pane_title(
                    0,
                    1,
                    Regex::new(r"large_file\.txt$").unwrap(),
                ))
                .add_named_assertion("缓冲区内容未截断", assert_file_editor_text(original)),
        )
        .with_step(
            new_step_with_default_assertions("打开跳行对话框")
                .with_action(|app, window_id, _| open_goto_line_dialog(app, window_id))
                .add_assertion(assert_goto_line_dialog_is_open(true)),
        )
        .with_step(
            new_step_with_default_assertions("通过对话框跳至第512行")
                .with_typed_characters(&["512"])
                .with_keystrokes(&["enter"])
                .add_assertion(assert_goto_line_dialog_is_open(false))
                .add_assertion(assert_cursor_at_line(512)),
        )
        .with_step(
            new_step_with_default_assertions("编辑远端行并验证完整内容")
                .with_typed_characters(&["edited "])
                .add_named_assertion(
                    "远端行可编辑且其余内容完整",
                    assert_file_editor_text(edited),
                ),
        )
        .with_step(
            new_step_with_default_assertions("切回终端").with_action(|app, window_id, _| {
                pane_group_view(app, window_id, 0).update(app, |group, ctx| {
                    group.focus_active_session(ctx);
                });
            }),
        )
        .with_step(execute_command_for_single_terminal_in_tab(
            0,
            "printf 'large-file-ok\\n'".to_owned(),
            ExpectedExitStatus::Success,
            Regex::new("large-file-ok").unwrap(),
        ))
}
