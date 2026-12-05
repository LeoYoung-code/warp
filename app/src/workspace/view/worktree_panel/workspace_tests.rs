//! 使用真实窗口、工具面板和事件订阅验证工作树入口接线。
use std::path::PathBuf;

use warp_core::features::FeatureFlag;
use warpui::{App, EntityId, TypedActionView};

use super::{initialize_app, mock_workspace, set_left_panel_visibility_across_tabs};
use crate::workspace::view::left_panel::ToolPanelView;
use crate::workspace::view::worktree_panel::WorktreePanelAction;
use crate::workspace::WorkspaceAction;

#[cfg(feature = "local_fs")]
#[test]
fn worktrees_toggle_and_tab_navigation_render_the_real_panel_without_losing_zap_tools() {
    let _conversation_list = FeatureFlag::AgentViewConversationListView.override_enabled(false);
    App::test((), |mut app| async move {
        initialize_app(&mut app);
        let workspace = mock_workspace(&mut app);
        let window_id = app.read(|ctx| workspace.window_id(ctx));
        let worktree = PathBuf::from("/__warp_worktree_panel_test__/linked");

        // 只绑定现有的测试标签，不访问 Git 或创建实际工作目录。
        let target_tab = workspace.update(&mut app, |view, ctx| {
            set_left_panel_visibility_across_tabs(false, ctx);
            view.add_terminal_tab(false, ctx);
            let target_tab = view.active_tab_index;
            let pane_group = view.active_tab_pane_group().clone();
            view.worktree_tabs.insert(pane_group.id(), worktree.clone());
            pane_group.update(ctx, |group, ctx| group.set_left_panel_open(false, ctx));
            view.activate_tab(0, ctx);
            view.close_left_panel(ctx);
            view.handle_action(&WorkspaceAction::ToggleWorktreePanel, ctx);
            target_tab
        });

        let panel_ids = workspace.read(&app, |view, ctx| {
            for tool in [
                ToolPanelView::Worktrees,
                ToolPanelView::SshManager,
                ToolPanelView::SkillManager,
            ] {
                assert!(
                    view.left_panel_views.contains(&tool),
                    "工具入口必须保留：{tool:?}"
                );
            }
            assert!(view.active_tab_pane_group().as_ref(ctx).left_panel_open);
            assert_eq!(
                view.left_panel_view.as_ref(ctx).active_view(),
                ToolPanelView::Worktrees
            );
            (view.left_panel_view.id(), view.worktree_panel.id())
        });

        let assert_panel_rendered =
            |app: &mut App, (left_panel, worktree_panel): (EntityId, EntityId)| {
                app.update(|ctx| {
                    let presenter = ctx.presenter(window_id).unwrap();
                    presenter.borrow_mut().build_scene(
                        pathfinder_geometry::vector::vec2f(1200., 800.),
                        1.,
                        None,
                        ctx,
                    );
                    let ancestors = presenter.borrow().ancestors(worktree_panel);
                    assert!(
                        ancestors.contains(&left_panel),
                        "实际工作树视图必须渲染在工具面板内"
                    );
                    assert!(
                        ancestors.contains(&workspace.id()),
                        "工作树视图必须属于当前窗口"
                    );
                });
            };
        assert_panel_rendered(&mut app, panel_ids);

        // 走面板 action -> emit -> Workspace 订阅的完整路径；目标标签此前关闭了工具面板。
        let panel = workspace.read(&app, |view, _| view.worktree_panel.clone());
        panel.update(&mut app, |panel, ctx| {
            panel.handle_action(&WorktreePanelAction::OpenWorktree(worktree), ctx);
        });
        workspace.read(&app, |view, ctx| {
            assert_eq!(view.active_tab_index, target_tab);
            assert!(view.active_tab_pane_group().as_ref(ctx).left_panel_open);
            assert_eq!(
                view.left_panel_view.as_ref(ctx).active_view(),
                ToolPanelView::Worktrees
            );
        });
        assert_panel_rendered(&mut app, panel_ids);

        // 再次触发入口可关闭，并能重新打开同一个实际面板。
        workspace.update(&mut app, |view, ctx| {
            view.handle_action(&WorkspaceAction::ToggleWorktreePanel, ctx);
            assert!(!view.active_tab_pane_group().as_ref(ctx).left_panel_open);
            view.handle_action(&WorkspaceAction::ToggleWorktreePanel, ctx);
            assert!(view.active_tab_pane_group().as_ref(ctx).left_panel_open);
        });
        assert_panel_rendered(&mut app, panel_ids);
    });
}
