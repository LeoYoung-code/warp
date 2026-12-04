//! CLI 对话在浮窗和右侧分屏之间切换，终端始终拥有原会话与输入。

use super::*;

impl TerminalView {
    /// 从关联命令的快照提取主机，避免历史面板跟随后来连接的服务器变化。
    pub(crate) fn cli_subagent_host(&self, block_id: &BlockId, app: &AppContext) -> Option<String> {
        let (command, shell_host, session_id, was_local) = {
            let model = self.model.lock();
            let block = model.block_list().block_with_id(block_id)?;
            (
                block.command_to_string(),
                block.shell_host(),
                block.session_id(),
                block.restored_block_was_local(),
            )
        };
        if let Some(command) = parse_interactive_ssh_command(&command) {
            return command
                .host
                .map(|host| {
                    host.rsplit_once('@')
                        .map(|(_, hostname)| hostname.to_owned())
                        .unwrap_or(host)
                })
                .filter(|host| !host.trim().is_empty());
        }
        // SSH 命令的 shell_host 可能是本地启动宿主，只在会话或恢复数据明确为远端时使用。
        shell_host
            .filter(|_| was_local == Some(false))
            .map(|host| host.hostname)
            .or_else(|| {
                session_id
                    .and_then(|id| self.sessions.as_ref(app).get(id))
                    .filter(|session| !session.is_local())
                    .map(|session| session.hostname().to_owned())
            })
            .filter(|host| !host.is_empty())
    }

    pub(crate) fn cli_subagent_view(
        &self,
        block_id: &BlockId,
    ) -> Option<ViewHandle<CLISubagentView>> {
        self.cli_subagent_views.get(block_id).cloned()
    }

    pub(crate) fn dock_cli_subagent(
        &mut self,
        block_id: BlockId,
        pane_id: PaneId,
        focus: Option<PaneFocusHandle>,
        ctx: &mut ViewContext<Self>,
    ) {
        if let Some(view) = self.cli_subagent_views.get(&block_id) {
            let binding = view
                .as_ref(ctx)
                .is_live()
                .then(|| view.as_ref(ctx).conversation_id());
            view.update(ctx, |view, ctx| view.set_in_pane(true, ctx));
            if let Some(conversation_id) = binding {
                self.input.update(ctx, |input, ctx| {
                    input.bind_cli_subagent_pane(block_id.clone(), conversation_id, ctx);
                    input.set_cli_subagent_pane_focus(focus);
                });
            }
            self.cli_subagent_panes.insert(block_id, pane_id);
            ctx.notify();
        }
    }

    pub(crate) fn restore_cli_subagent_float(
        &mut self,
        block_id: &BlockId,
        ctx: &mut ViewContext<Self>,
    ) {
        if self.cli_subagent_panes.remove(block_id).is_some() {
            self.input.update(ctx, |input, ctx| {
                input.unbind_cli_subagent_pane(block_id, ctx)
            });
            if let Some(view) = self.cli_subagent_views.get(block_id) {
                view.update(ctx, |view, ctx| view.set_in_pane(false, ctx));
            }
            ctx.notify();
        }
    }

    pub(super) fn is_cli_subagent_input_docked(
        &self,
        model: &TerminalModel,
        app: &AppContext,
    ) -> bool {
        let block = model.block_list().active_block();
        self.cli_subagent_panes.contains_key(block.id())
            && self.input_config(app).input_type == InputType::AI
            && self.cli_subagent_views.get(block.id()).is_some_and(|view| {
                let view = view.as_ref(app);
                view.is_live()
                    && block.agent_interaction_metadata().is_some_and(|metadata| {
                        *metadata.conversation_id() == view.conversation_id()
                    })
            })
    }

    pub(crate) fn render_cli_subagent_pane_input(
        &self,
        block_id: &BlockId,
        app: &AppContext,
    ) -> Option<Box<dyn Element>> {
        let should_render = {
            let model = self.model.lock();
            model.active_block_id() == block_id
                && self.is_cli_subagent_input_docked(&model, app)
                && self.is_input_box_visible(&model, app)
        };
        should_render.then(|| self.render_input())
    }

    pub(crate) fn is_cli_subagent_current(&self, block_id: &BlockId, app: &AppContext) -> bool {
        let model = self.model.lock();
        let block = model.block_list().active_block();
        !model.is_read_only()
            && block.id() == block_id
            && block.is_active_and_long_running()
            && self.cli_subagent_views.get(block_id).is_some_and(|view| {
                let view = view.as_ref(app);
                view.is_live()
                    && block.agent_interaction_metadata().is_some_and(|metadata| {
                        *metadata.conversation_id() == view.conversation_id()
                    })
            })
    }

    pub(crate) fn focus_cli_subagent_pane_input(
        &mut self,
        block_id: &BlockId,
        ctx: &mut ViewContext<Self>,
    ) -> bool {
        let should_focus_input = {
            let model = self.model.lock();
            model.active_block_id() == block_id
                && self.is_cli_subagent_input_docked(&model, ctx)
                && self.is_input_box_visible(&model, ctx)
        };
        if should_focus_input {
            ctx.focus(&self.input);
        }
        should_focus_input
    }
}
