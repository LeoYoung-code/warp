//! 右侧 AI 对话面板依附于来源终端，不新建终端或 Agent 会话。

use super::*;
use crate::terminal::model::block::BlockId;
use pane::cli_subagent_pane::CLISubagentPane;

impl PaneGroup {
    pub(crate) fn open_cli_subagent_pane(
        &mut self,
        source_pane_id: TerminalPaneId,
        block_id: BlockId,
        ctx: &mut ViewContext<Self>,
    ) -> Option<PaneId> {
        if !FeatureFlag::CLISubagentSplitPane.is_enabled() {
            return None;
        }
        let source = self.terminal_view_from_pane_id(source_pane_id, ctx)?;
        let existing = self
            .panes_of::<CLISubagentPane>()
            .find(|pane| pane.source_terminal_id() == source.id() && pane.block_id() == &block_id)
            .map(PaneContent::id);
        if let Some(pane_id) = existing {
            self.focus_pane_by_id(pane_id, ctx);
            return Some(pane_id);
        }

        let conversation = source.as_ref(ctx).cli_subagent_view(&block_id)?;
        let pane = CLISubagentPane::new(&source, block_id.clone(), conversation, ctx);
        // 先确认分屏插入成功，再隐藏原浮窗；失败时保留原展示。
        let pane_id = self.add_pane(
            Direction::Right,
            Some(source_pane_id.into()),
            Box::new(pane),
            false,
            ctx,
        )?;
        source.update(ctx, |source, ctx| {
            source.dock_cli_subagent(
                block_id,
                pane_id,
                Some(focus_state::PaneFocusHandle::new(
                    pane_id,
                    self.focus_state.clone(),
                )),
                ctx,
            );
        });
        self.focus_pane_by_id(pane_id, ctx);
        Some(pane_id)
    }

    pub(super) fn close_cli_subagent_pane(&mut self, pane_id: PaneId, ctx: &mut ViewContext<Self>) {
        if !self.has_pane_id(pane_id) {
            return;
        }
        self.focus_next_terminal_pane_and_activate_session(pane_id, PaneRemovalReason::Close, ctx);
        // 临时展示容器直接移除，避免撤销关闭时恢复第二个同会话面板。
        self.cleanup_closed_pane(pane_id, ctx);
        self.handle_pane_count_change(ctx);
    }

    pub(super) fn remove_cli_subagent_panes(
        &mut self,
        terminal_view_id: EntityId,
        ctx: &mut ViewContext<Self>,
    ) {
        let panes = self
            .panes_of::<CLISubagentPane>()
            .filter(|pane| pane.source_terminal_id() == terminal_view_id)
            .map(PaneContent::id)
            .collect::<Vec<_>>();
        for pane_id in panes {
            self.close_cli_subagent_pane(pane_id, ctx);
        }
    }

    pub(super) fn remove_cli_subagent_pane_for_block(
        &mut self,
        terminal_view_id: EntityId,
        block_id: &BlockId,
        ctx: &mut ViewContext<Self>,
    ) {
        let pane = self
            .panes_of::<CLISubagentPane>()
            .find(|pane| {
                pane.source_terminal_id() == terminal_view_id && pane.block_id() == block_id
            })
            .map(PaneContent::id);
        if let Some(pane_id) = pane {
            self.close_cli_subagent_pane(pane_id, ctx);
        }
    }
}

#[cfg(test)]
#[path = "cli_subagent_panes_tests.rs"]
mod tests;
