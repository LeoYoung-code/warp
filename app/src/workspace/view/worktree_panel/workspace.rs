//! 工作树面板与窗口现有标签、创建弹窗之间的接线。
use std::collections::HashSet;
use std::path::PathBuf;

use warpui::{AppContext, EntityId, ViewContext};

use super::model::preferred_worktree_tab;
use super::{agent_activity_for_terminal, TerminalActivity, WorktreePanelEvent};
use crate::workspace::view::left_panel::{LeftPanelAction, ToolPanelView};
use crate::workspace::Workspace;

impl Workspace {
    pub(crate) fn toggle_worktree_panel(&mut self, ctx: &mut ViewContext<Self>) {
        if !cfg!(feature = "local_fs") {
            return;
        }
        let is_showing = self.left_panel_view.as_ref(ctx).active_view() == ToolPanelView::Worktrees;
        self.toggle_left_panel_view(&LeftPanelAction::Worktrees, is_showing, ctx);
    }

    pub(crate) fn update_worktree_panel_activity(&mut self, ctx: &mut ViewContext<Self>) {
        let terminals = self.worktree_terminal_activity(ctx);
        let active_tab_index = self.active_tab_index;
        self.worktree_panel.update(ctx, |panel, ctx| {
            panel.set_terminal_activity(terminals, active_tab_index, ctx);
        });
    }

    fn worktree_terminal_activity(&self, app: &AppContext) -> Vec<TerminalActivity> {
        let mut terminals = Vec::new();
        for (tab_index, tab) in self.tabs.iter().enumerate() {
            for terminal in tab.pane_group.as_ref(app).terminal_views(app) {
                let terminal = terminal.as_ref(app);
                let Some(cwd) = terminal.active_session_path_if_local(app) else {
                    continue;
                };
                let cwd = std::fs::canonicalize(&cwd).unwrap_or(cwd);
                terminals.push(TerminalActivity {
                    tab_index,
                    cwd,
                    agent: agent_activity_for_terminal(terminal, app),
                });
            }
        }
        terminals
    }

    pub(crate) fn handle_worktree_panel_event(
        &mut self,
        event: &WorktreePanelEvent,
        ctx: &mut ViewContext<Self>,
    ) {
        match event {
            WorktreePanelEvent::RequestTerminalActivity => self.update_worktree_panel_activity(ctx),
            WorktreePanelEvent::OpenWorktree(path) => self.open_worktree(path.clone(), ctx),
            WorktreePanelEvent::OpenWorktreeInNewTab(path) => {
                self.open_worktree_in_new_tab(path.clone(), ctx);
            }
            WorktreePanelEvent::NewWorktree { repository } => {
                self.open_new_worktree_modal(Some(repository.clone()), ctx);
            }
            WorktreePanelEvent::AddRepository => {
                let panel = self.worktree_panel.clone();
                ctx.open_file_picker(
                    move |result, ctx| {
                        let Ok(paths) = result else { return };
                        if let Some(path) = paths.into_iter().next() {
                            panel.update(ctx, |panel, ctx| panel.add_repository(path.into(), ctx));
                        }
                    },
                    warpui::platform::FilePickerConfiguration::new().folders_only(),
                );
            }
        }
    }

    pub(crate) fn open_new_worktree_modal(
        &mut self,
        repository: Option<PathBuf>,
        ctx: &mut ViewContext<Self>,
    ) {
        let cwd = repository.or_else(|| {
            self.active_session_view(ctx)
                .and_then(|view| view.as_ref(ctx).active_session_path_if_local(ctx))
        });
        self.new_worktree_modal.view.update(ctx, |modal, ctx| {
            modal.body().update(ctx, |body, ctx| body.on_open(cwd, ctx));
        });
        self.new_worktree_modal.open();
        self.current_workspace_state.is_new_worktree_modal_open = true;
        self.close_new_session_dropdown_menu(ctx);
        ctx.notify();
    }

    fn open_worktree(&mut self, worktree: PathBuf, ctx: &mut ViewContext<Self>) {
        let live_pane_groups: HashSet<EntityId> =
            self.tabs.iter().map(|tab| tab.pane_group.id()).collect();
        self.worktree_tabs
            .retain(|pane_group, _| live_pane_groups.contains(pane_group));
        let bound_tabs: Vec<usize> = self
            .tabs
            .iter()
            .enumerate()
            .filter(|(_, tab)| self.worktree_tabs.get(&tab.pane_group.id()) == Some(&worktree))
            .map(|(index, _)| index)
            .collect();
        let terminals = self.worktree_terminal_activity(ctx);
        let panel = self.worktree_panel.as_ref(ctx);
        let matching_tabs: Vec<usize> = terminals
            .iter()
            .filter(|terminal| panel.worktree_containing(&terminal.cwd) == Some(worktree.as_path()))
            .map(|terminal| terminal.tab_index)
            .collect();
        let active_tab_unbound_or_here = self
            .tabs
            .get(self.active_tab_index)
            .and_then(|tab| self.worktree_tabs.get(&tab.pane_group.id()))
            .is_none_or(|bound| bound == &worktree);
        let Some(index) = preferred_worktree_tab(
            self.active_tab_index,
            &bound_tabs,
            &matching_tabs,
            active_tab_unbound_or_here,
        ) else {
            self.open_worktree_in_new_tab(worktree, ctx);
            return;
        };
        if index == self.active_tab_index {
            self.focus_active_tab(ctx);
        } else {
            self.activate_tab(index, ctx);
        }
        self.open_left_panel(ctx);
        self.update_worktree_panel_activity(ctx);
    }

    fn open_worktree_in_new_tab(&mut self, worktree: PathBuf, ctx: &mut ViewContext<Self>) {
        let previous_tab_ids: HashSet<EntityId> =
            self.tabs.iter().map(|tab| tab.pane_group.id()).collect();
        self.open_directory_in_new_tab(worktree.clone(), ctx);
        // 建标签失败时，不把原标签误绑定到请求打开的工作树。
        if let Some(tab) = self
            .tabs
            .get(self.active_tab_index)
            .filter(|tab| !previous_tab_ids.contains(&tab.pane_group.id()))
        {
            self.worktree_tabs.insert(tab.pane_group.id(), worktree);
        }
        self.open_left_panel(ctx);
        self.update_worktree_panel_activity(ctx);
    }
}
