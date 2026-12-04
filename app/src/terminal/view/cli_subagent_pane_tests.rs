use super::*;
use crate::terminal::{shell::ShellType, ShellHost};

fn live_cli_subagent(
    app: &mut App,
) -> (ViewHandle<TerminalView>, BlockId, TaskId, AIConversationId) {
    initialize_app_for_terminal_view(app);
    let handles = crate::GlobalResourceHandles::mock(app);
    app.add_singleton_model(|_| crate::GlobalResourceHandlesProvider::new(handles));
    let terminal = add_window_with_terminal(app, None);
    let block_id = terminal.update(app, |view, _| {
        let mut model = view.model.lock();
        model.init_shell(InitShellValue {
            session_id: 0.into(),
            shell: "zsh".to_owned(),
            ..Default::default()
        });
        model.bootstrapped(BootstrappedValue {
            shell: "zsh".to_owned(),
            ..Default::default()
        });
        model.simulate_long_running_block("ssh test-server", "remote output");
        model.active_block_id().clone()
    });
    let task_id = TaskId::new("live-ssh-task".to_string());
    let conversation =
        build_restored_conversation_with_cli_subagent_for_test(block_id.clone(), task_id.clone());
    let conversation_id = conversation.id();
    terminal.update(app, |view, ctx| {
        view.restore_conversation_after_view_creation(
            RestoredAIConversation::new(conversation),
            true,
            ctx,
        );
        {
            let mut model = view.model.lock();
            assert_eq!(model.active_block_id(), &block_id);
            model
                .block_list_mut()
                .active_block_mut()
                .set_agent_interaction_mode(AgentInteractionMetadata::new(
                    None,
                    conversation_id,
                    Some(task_id.clone()),
                    Some(LongRunningCommandControlState::Agent {
                        is_blocked: false,
                        should_hide_responses: false,
                    }),
                    false,
                    false,
                ));
        }
        view.create_cli_subagent_view(
            block_id.clone(),
            conversation_id,
            task_id.clone(),
            CLISubagentViewMode::Live,
            None,
            ctx,
        );
        view.input.update(ctx, |input, ctx| {
            input.set_input_mode_agent(true, ctx);
            input.editor().update(ctx, |editor, ctx| {
                editor.set_buffer_text("保留这段草稿", ctx)
            });
        });
    });
    (terminal, block_id, task_id, conversation_id)
}

#[test]
fn cli_subagent_pane_keeps_draft_and_paste_in_original_input() {
    App::test((), |mut app| async move {
        let (terminal, block_id, _, _) = live_cli_subagent(&mut app);
        terminal.update(&mut app, |view, ctx| {
            let input_id = view.input.id();
            let conversation_id = view.cli_subagent_views[&block_id].id();
            view.dock_cli_subagent(block_id.clone(), PaneId::dummy_pane_id(), None, ctx);
            assert_eq!(view.input.id(), input_id);
            assert_eq!(view.input.as_ref(ctx).buffer_text(ctx), "保留这段草稿");
            assert!(view
                .render_cli_subagent_pane_input(&block_id, ctx)
                .is_some());
            assert_eq!(view.input_size_at_last_frame(ctx), Some(Vector2F::zero()));
            {
                let model = view.model.lock();
                assert!(view.is_input_box_visible(&model, ctx));
                assert!(!view.is_input_box_visible_in_terminal(&model, ctx));
            }
            ctx.focus(&view.input);
            ctx.clipboard()
                .write(ClipboardContent::plain_text("追加".to_string()));
            view.paste(false, ctx);
            assert!(view.input.as_ref(ctx).buffer_text(ctx).contains("追加"));
            view.restore_cli_subagent_float(&block_id, ctx);
            assert_eq!(view.cli_subagent_views[&block_id].id(), conversation_id);
            assert!(!view.input.as_ref(ctx).is_bound_to_cli_subagent_pane());
            assert!(view
                .input
                .as_ref(ctx)
                .buffer_text(ctx)
                .contains("保留这段草稿"));
        });
    });
}

#[test]
fn cli_subagent_pane_finishes_read_only_without_replacing_view_or_blocking_next_input() {
    App::test((), |mut app| async move {
        let (terminal, block_id, task_id, conversation_id) = live_cli_subagent(&mut app);
        terminal.update(&mut app, |view, ctx| {
            let original_id = view.cli_subagent_views[&block_id].id();
            view.dock_cli_subagent(block_id.clone(), PaneId::dummy_pane_id(), None, ctx);
            assert!(view.input.as_ref(ctx).is_bound_to_cli_subagent_pane());
            view.handle_cli_subagent_controller_event(
                view.cli_subagent_controller.clone(),
                &CLISubagentEvent::FinishedSubagent {
                    block_id: block_id.clone(),
                    task_id,
                    conversation_id: Some(conversation_id),
                    initial_requested_command_action_id: None,
                },
                ctx,
            );
            let current = &view.cli_subagent_views[&block_id];
            assert_eq!(current.id(), original_id);
            assert!(current.as_ref(ctx).is_in_pane());
            assert!(!current.as_ref(ctx).is_live());
            assert!(!view.input.as_ref(ctx).is_bound_to_cli_subagent_pane());
            assert!(view
                .render_cli_subagent_pane_input(&block_id, ctx)
                .is_none());
            assert_eq!(view.input.as_ref(ctx).buffer_text(ctx), "保留这段草稿");
        });
    });
}

#[test]
fn cli_subagent_pane_duplicate_spawn_keeps_original_live_view_and_binding() {
    App::test((), |mut app| async move {
        let (terminal, block_id, task_id, conversation_id) = live_cli_subagent(&mut app);
        terminal.update(&mut app, |view, ctx| {
            view.dock_cli_subagent(block_id.clone(), PaneId::dummy_pane_id(), None, ctx);
            let original_id = view.cli_subagent_views[&block_id].id();
            view.create_cli_subagent_view(
                block_id.clone(),
                conversation_id,
                task_id,
                CLISubagentViewMode::Live,
                None,
                ctx,
            );
            assert_eq!(view.cli_subagent_views[&block_id].id(), original_id);
            assert!(view.cli_subagent_views[&block_id].as_ref(ctx).is_in_pane());
            assert!(view.input.as_ref(ctx).is_bound_to_cli_subagent_pane());
        });
    });
}

#[test]
fn cli_subagent_host_uses_bound_ssh_destination_instead_of_local_shell_host() {
    App::test((), |mut app| async move {
        let (terminal, _, _, _) = live_cli_subagent(&mut app);
        for (command, hostname) in [
            ("ssh -p 2222 deploy@mac-mini", "mac-mini"),
            (
                "ssh -i '/tmp/ssh identity' deploy@build-server",
                "build-server",
            ),
            (
                "ssh -p 2200 -i '/tmp/identity key' ops@10.0.0.8",
                "10.0.0.8",
            ),
        ] {
            terminal.update(&mut app, |view, ctx| {
                let block_id = {
                    let mut model = view.model.lock();
                    model.finish_block();
                    model.simulate_long_running_block(command, "remote output");
                    model
                        .block_list_mut()
                        .active_block_mut()
                        .set_shell_host(ShellHost {
                            shell_type: ShellType::Zsh,
                            user: "local-user".to_owned(),
                            hostname: "local-workstation".to_owned(),
                        });
                    model.active_block_id().clone()
                };
                assert_eq!(
                    view.cli_subagent_host(&block_id, ctx).as_deref(),
                    Some(hostname),
                    "面板主机应来自 SSH 目标，不能采用执行 ssh 命令的本地宿主"
                );
            });
        }
    });
}

#[test]
fn cli_subagent_host_does_not_label_unknown_connection_with_local_hostname() {
    App::test((), |mut app| async move {
        let (terminal, _, _, _) = live_cli_subagent(&mut app);
        terminal.update(&mut app, |view, ctx| {
            let block_id = {
                let mut model = view.model.lock();
                model.finish_block();
                model.simulate_long_running_block("connect-company-server", "remote output");
                let block = model.block_list_mut().active_block_mut();
                block.set_shell_host(ShellHost {
                    shell_type: ShellType::Zsh,
                    user: "local-user".to_owned(),
                    hostname: "local-workstation".to_owned(),
                });
                // 未识别的连接没有对应远端 Session，不能用本地命令宿主冒充服务器。
                block.set_session_id(u64::MAX.into());
                model.active_block_id().clone()
            };
            assert_eq!(view.cli_subagent_host(&block_id, ctx), None);
        });
    });
}

#[test]
fn cli_subagent_host_remains_bound_to_previous_ssh_block_after_new_connection() {
    App::test((), |mut app| async move {
        let (terminal, original_block_id, _, _) = live_cli_subagent(&mut app);
        terminal.update(&mut app, |view, ctx| {
            let original_host = view.cli_subagent_host(&original_block_id, ctx);
            assert_eq!(original_host.as_deref(), Some("test-server"));
            let next_block_id = {
                let mut model = view.model.lock();
                model.finish_block();
                model.simulate_long_running_block("ssh another-server", "another output");
                model.active_block_id().clone()
            };
            assert_ne!(original_block_id, next_block_id);
            assert_eq!(
                view.cli_subagent_host(&original_block_id, ctx),
                original_host
            );
            assert_eq!(
                view.cli_subagent_host(&next_block_id, ctx).as_deref(),
                Some("another-server")
            );
        });
    });
}
