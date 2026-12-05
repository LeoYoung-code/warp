use chrono::Local;
use warp_multi_agent_api as api;
use warpui::{platform::WindowStyle, App};

use crate::{
    ai::{
        agent::{conversation::AIConversationId, task::TaskId, AIAgentInput, UserQueryMode},
        blocklist::{
            block::cli_controller::LongRunningCommandControlState,
            RequestInputForTest as RequestInput, ResponseStreamId, SerializedBlockListItem,
        },
        llms::LLMId,
    },
    terminal::{
        model::block::{
            AgentInteractionMetadata, AgentViewVisibility, SerializedAIMetadata, SerializedBlock,
        },
        shell::{ShellName, ShellType},
        view::load_ai_conversation::RestoredAIConversation,
        MockTerminalManager, ShellLaunchState,
    },
    test_util::{
        ai_agent_tasks::{
            create_api_subtask, create_api_task, create_message, create_subagent_tool_call_message,
        },
        terminal::initialize_app_for_terminal_view,
    },
    GlobalResourceHandles, GlobalResourceHandlesProvider,
};

use super::*;

struct Fixture {
    group: ViewHandle<PaneGroup>,
    source_pane_id: TerminalPaneId,
    source: ViewHandle<TerminalView>,
    block_id: BlockId,
}

fn restored_cli_data() -> (BlockId, AIConversation, Vec<SerializedBlockListItem>) {
    let block_id = BlockId::new();
    let task_id = TaskId::new("ssh-agent-task".to_string());
    let conversation_id = AIConversationId::new();
    let conversation = AIConversation::new_restored(
        conversation_id,
        vec![
            create_api_task(
                "root-task",
                vec![create_subagent_tool_call_message(
                    "ssh-agent-call",
                    "root-task",
                    &task_id.to_string(),
                    Some(api::message::tool_call::subagent::Metadata::Cli(
                        api::message::tool_call::subagent::CliSubagent {
                            command_id: block_id.to_string(),
                        },
                    )),
                )],
            ),
            create_api_subtask(
                &task_id.to_string(),
                "root-task",
                vec![create_message("ssh-agent-answer", &task_id.to_string())],
            ),
        ],
        None,
    )
    .expect("应能构造 CLI Agent 历史会话");

    // 使用真实序列化 metadata，让恢复逻辑校验 block、conversation 与 task 的归属。
    let mut block = SerializedBlock::new_for_test(b"ssh test-server".to_vec(), b"output".to_vec());
    block.id = block_id.clone();
    block.ai_metadata = Some(
        serde_json::to_string(&Some(Into::<SerializedAIMetadata>::into(
            AgentInteractionMetadata::new(
                None,
                conversation_id,
                Some(task_id),
                Some(LongRunningCommandControlState::Agent {
                    is_blocked: false,
                    should_hide_responses: false,
                }),
                false,
                false,
            ),
        )))
        .expect("应能序列化 CLI Agent metadata"),
    );
    block.agent_view_visibility =
        Some(AgentViewVisibility::new_from_conversation(conversation_id).into());
    let blocks = vec![SerializedBlockListItem::from(block)];
    (block_id, conversation, blocks)
}

fn source_pane(
    conversation: AIConversation,
    blocks: &[SerializedBlockListItem],
    tips: ModelHandle<TipsCompleted>,
    ctx: &mut ViewContext<PaneGroup>,
) -> (TerminalPane, ViewHandle<TerminalView>) {
    let manager = MockTerminalManager::create_model(
        ShellLaunchState::ShellSpawned {
            available_shell: None,
            display_name: ShellName::blank(),
            shell_type: ShellType::Zsh,
        },
        TerminalViewResources {
            tips_completed: tips,
            model_event_sender: None,
        },
        Some(&blocks.to_vec()),
        None,
        Vector2F::new(1024., 768.),
        ctx.window_id(),
        ctx,
    );
    let source = manager.as_ref(ctx).view();
    source.update(ctx, |source, ctx| {
        source.restore_conversation_after_view_creation(
            RestoredAIConversation::new(conversation),
            true,
            ctx,
        );
    });
    let pane = TerminalPane::new(
        Uuid::new_v4().as_bytes().to_vec(),
        manager,
        source.clone(),
        None,
        ctx,
    );
    (pane, source)
}

fn fixture(app: &mut App) -> Fixture {
    initialize_app_for_terminal_view(app);
    let handles = GlobalResourceHandles::mock(app);
    app.add_singleton_model(|_| GlobalResourceHandlesProvider::new(handles));
    let (block_id, conversation, blocks) = restored_cli_data();

    let tips = app.add_model(|_| Default::default());
    let banner = app.add_model(|_| BannerState::default());
    let (_, group) = app.add_window(WindowStyle::NotStealFocus, |ctx| {
        let (pane, _) = source_pane(conversation, &blocks, tips.clone(), ctx);
        PaneGroup::new_from_existing_pane(Box::new(pane), tips, banner, None, ctx)
    });
    let (source_pane_id, source) = group.read(app, |group, ctx| {
        let id = group.active_session_id(ctx).expect("应存在来源终端");
        let source = group
            .terminal_view_from_pane_id(id, ctx)
            .expect("应能定位来源终端视图");
        assert!(source.as_ref(ctx).cli_subagent_view(&block_id).is_some());
        (id, source)
    });
    Fixture {
        group,
        source_pane_id,
        source,
        block_id,
    }
}

#[test]
fn cli_subagent_pane_reuses_existing_view_and_deduplicates_open() {
    App::test((), |mut app| async move {
        let _enabled = FeatureFlag::CLISubagentSplitPane.override_enabled(true);
        let fixture = fixture(&mut app);
        let original = fixture.source.read(&app, |source, _| {
            source.cli_subagent_view(&fixture.block_id).unwrap()
        });

        let first = fixture.group.update(&mut app, |group, ctx| {
            group
                .open_cli_subagent_pane(fixture.source_pane_id, fixture.block_id.clone(), ctx)
                .expect("应展开到来源终端右侧")
        });
        let second = fixture.group.update(&mut app, |group, ctx| {
            group
                .open_cli_subagent_pane(fixture.source_pane_id, fixture.block_id.clone(), ctx)
                .expect("再次展开应定位既有面板")
        });

        assert_eq!(first, second);
        fixture.group.read(&app, |group, ctx| {
            assert_eq!(group.panes_of::<CLISubagentPane>().count(), 1);
            assert_eq!(group.panes.visible_pane_count(), 2);
            assert_eq!(group.focused_pane_id(ctx), first);
            let pane = group.panes_of::<CLISubagentPane>().next().unwrap();
            assert_eq!(pane.source_terminal_id(), fixture.source.id());
            assert_eq!(pane.block_id(), &fixture.block_id);
            assert!(!pane.snapshot(ctx).is_persisted());
        });
        fixture.source.read(&app, |source, ctx| {
            let current = source.cli_subagent_view(&fixture.block_id).unwrap();
            assert_eq!(current.id(), original.id());
            assert!(current.as_ref(ctx).is_in_pane());
            assert!(
                current.is_focused(ctx),
                "只读对话展开后真实焦点应进入右侧内容"
            );
        });
    });
}

#[test]
fn closing_cli_subagent_pane_restores_float_without_recreating_conversation() {
    App::test((), |mut app| async move {
        let _enabled = FeatureFlag::CLISubagentSplitPane.override_enabled(true);
        let fixture = fixture(&mut app);
        let original = fixture.source.read(&app, |source, _| {
            source.cli_subagent_view(&fixture.block_id).unwrap()
        });
        let pane_id = fixture.group.update(&mut app, |group, ctx| {
            group
                .open_cli_subagent_pane(fixture.source_pane_id, fixture.block_id.clone(), ctx)
                .unwrap()
        });

        fixture.group.update(&mut app, |group, ctx| {
            group.close_pane(pane_id, ctx);
        });

        fixture.group.read(&app, |group, _| {
            assert!(!group.has_pane_id(pane_id));
            assert_eq!(group.panes.visible_pane_count(), 1);
            assert_eq!(group.panes_of::<CLISubagentPane>().count(), 0);
        });
        fixture.source.read(&app, |source, ctx| {
            let current = source.cli_subagent_view(&fixture.block_id).unwrap();
            assert_eq!(current.id(), original.id());
            assert!(!current.as_ref(ctx).is_in_pane());
        });

        let reopened = fixture.group.update(&mut app, |group, ctx| {
            group
                .open_cli_subagent_pane(fixture.source_pane_id, fixture.block_id.clone(), ctx)
                .unwrap()
        });
        assert_ne!(reopened, pane_id);
        fixture.group.read(&app, |group, _| {
            assert_eq!(group.panes_of::<CLISubagentPane>().count(), 1);
        });
    });
}

#[test]
fn closing_source_terminal_removes_associated_cli_subagent_pane() {
    App::test((), |mut app| async move {
        let _enabled = FeatureFlag::CLISubagentSplitPane.override_enabled(true);
        let fixture = fixture(&mut app);
        let pane_id = fixture.group.update(&mut app, |group, ctx| {
            group
                .open_cli_subagent_pane(fixture.source_pane_id, fixture.block_id.clone(), ctx)
                .unwrap()
        });

        fixture.group.update(&mut app, |group, ctx| {
            group.close_pane(fixture.source_pane_id.into(), ctx);
        });

        fixture.group.read(&app, |group, _| {
            assert!(!group.has_pane_id(pane_id));
            assert_eq!(group.panes_of::<CLISubagentPane>().count(), 0);
        });
    });
}

#[test]
fn cli_subagent_pane_does_not_open_for_missing_block_or_disabled_feature() {
    App::test((), |mut app| async move {
        let enabled = FeatureFlag::CLISubagentSplitPane.override_enabled(true);
        let fixture = fixture(&mut app);
        fixture.group.update(&mut app, |group, ctx| {
            assert_eq!(
                group.open_cli_subagent_pane(fixture.source_pane_id, BlockId::new(), ctx),
                None
            );
            assert_eq!(group.panes.visible_pane_count(), 1);
        });
        drop(enabled);
        let _disabled = FeatureFlag::CLISubagentSplitPane.override_enabled(false);
        fixture.group.update(&mut app, |group, ctx| {
            assert_eq!(
                group
                    .open_cli_subagent_pane(fixture.source_pane_id, fixture.block_id.clone(), ctx,),
                None
            );
            assert_eq!(group.panes.visible_pane_count(), 1);
        });
    });
}

#[test]
fn cli_subagent_panes_keep_two_source_terminals_isolated() {
    App::test((), |mut app| async move {
        let _enabled = FeatureFlag::CLISubagentSplitPane.override_enabled(true);
        let fixture = fixture(&mut app);
        let (second_block_id, conversation, blocks) = restored_cli_data();
        let (second_source_pane_id, second_source) =
            fixture.group.update(&mut app, |group, ctx| {
                let (pane, source) =
                    source_pane(conversation, &blocks, group.tips_completed.clone(), ctx);
                let id = pane.terminal_pane_id();
                group
                    .add_pane(
                        Direction::Right,
                        Some(fixture.source_pane_id.into()),
                        Box::new(pane),
                        false,
                        ctx,
                    )
                    .expect("应能插入第二个来源终端");
                (id, source)
            });

        let (first_ai_pane_id, second_ai_pane_id) = fixture.group.update(&mut app, |group, ctx| {
            assert_eq!(
                group.open_cli_subagent_pane(fixture.source_pane_id, second_block_id.clone(), ctx,),
                None,
                "一个终端不能展开另一个终端所属的 block"
            );
            let first = group
                .open_cli_subagent_pane(fixture.source_pane_id, fixture.block_id.clone(), ctx)
                .unwrap();
            let second = group
                .open_cli_subagent_pane(second_source_pane_id, second_block_id.clone(), ctx)
                .unwrap();
            assert_ne!(first, second);
            assert_eq!(group.panes_of::<CLISubagentPane>().count(), 2);
            assert_eq!(group.panes.visible_pane_count(), 4);
            (first, second)
        });

        fixture.group.update(&mut app, |group, ctx| {
            group.close_pane(first_ai_pane_id, ctx);
            assert!(group.has_pane_id(second_ai_pane_id));
            assert_eq!(group.panes_of::<CLISubagentPane>().count(), 1);
        });
        fixture.source.read(&app, |source, ctx| {
            assert!(!source
                .cli_subagent_view(&fixture.block_id)
                .unwrap()
                .as_ref(ctx)
                .is_in_pane());
        });
        second_source.read(&app, |source, ctx| {
            let view = source.cli_subagent_view(&second_block_id).unwrap();
            assert!(view.as_ref(ctx).is_in_pane());
            assert_ne!(
                view.as_ref(ctx).conversation_id(),
                fixture
                    .source
                    .as_ref(ctx)
                    .cli_subagent_view(&fixture.block_id)
                    .unwrap()
                    .as_ref(ctx)
                    .conversation_id()
            );
        });
    });
}

#[test]
fn moving_source_terminal_recovers_float_and_removes_its_cli_subagent_pane() {
    App::test((), |mut app| async move {
        let _enabled = FeatureFlag::CLISubagentSplitPane.override_enabled(true);
        let fixture = fixture(&mut app);
        let original = fixture.source.read(&app, |source, _| {
            source.cli_subagent_view(&fixture.block_id).unwrap()
        });
        let (_, conversation, blocks) = restored_cli_data();
        let remaining_source_id = fixture.group.update(&mut app, |group, ctx| {
            let (pane, _) = source_pane(conversation, &blocks, group.tips_completed.clone(), ctx);
            let id = pane.terminal_pane_id();
            group
                .add_pane(
                    Direction::Right,
                    Some(fixture.source_pane_id.into()),
                    Box::new(pane),
                    false,
                    ctx,
                )
                .unwrap();
            id
        });
        let pane_id = fixture.group.update(&mut app, |group, ctx| {
            group
                .open_cli_subagent_pane(fixture.source_pane_id, fixture.block_id.clone(), ctx)
                .unwrap()
        });

        let moved_pane = fixture.group.update(&mut app, |group, ctx| {
            group
                .remove_pane_for_move(&fixture.source_pane_id.into(), ctx)
                .expect("移动来源终端时应返回原终端 Pane")
        });

        assert_eq!(moved_pane.as_pane().id(), fixture.source_pane_id.into());
        fixture.group.read(&app, |group, _| {
            assert!(!group.has_pane_id(pane_id));
            assert_eq!(group.panes_of::<CLISubagentPane>().count(), 0);
            assert!(group.has_pane_id(remaining_source_id.into()));
            assert_eq!(group.panes.visible_pane_count(), 1);
        });
        fixture.source.read(&app, |source, ctx| {
            let current = source.cli_subagent_view(&fixture.block_id).unwrap();
            assert_eq!(current.id(), original.id());
            assert!(!current.as_ref(ctx).is_in_pane());
        });
    });
}

#[test]
fn temporarily_detaching_tab_keeps_cli_subagent_docked_after_reattach() {
    App::test((), |mut app| async move {
        let _enabled = FeatureFlag::CLISubagentSplitPane.override_enabled(true);
        let fixture = fixture(&mut app);
        let original = fixture.source.read(&app, |source, _| {
            source.cli_subagent_view(&fixture.block_id).unwrap()
        });
        let pane_id = fixture.group.update(&mut app, |group, ctx| {
            group
                .open_cli_subagent_pane(fixture.source_pane_id, fixture.block_id.clone(), ctx)
                .unwrap()
        });

        fixture
            .group
            .update(&mut app, |group, ctx| group.detach_panes(ctx));
        fixture.source.read(&app, |source, ctx| {
            let current = source.cli_subagent_view(&fixture.block_id).unwrap();
            assert_eq!(current.id(), original.id());
            assert!(current.as_ref(ctx).is_in_pane());
        });
        fixture.group.update(&mut app, |group, ctx| {
            group.reattach_panes(ctx);
            assert_eq!(
                group.open_cli_subagent_pane(fixture.source_pane_id, fixture.block_id.clone(), ctx),
                Some(pane_id),
                "重新挂载应复用原有 AI Pane"
            );
            assert_eq!(group.panes_of::<CLISubagentPane>().count(), 1);
        });
    });
}

#[test]
fn streaming_message_updates_continue_on_the_same_docked_conversation_view() {
    App::test((), |mut app| async move {
        let _enabled = FeatureFlag::CLISubagentSplitPane.override_enabled(true);
        let fixture = fixture(&mut app);
        let original = fixture.source.read(&app, |source, _| {
            source.cli_subagent_view(&fixture.block_id).unwrap()
        });
        let conversation_id = original.read(&app, |view, _| view.conversation_id());
        let stream_id = ResponseStreamId::new_for_test();
        let task_id = TaskId::new("ssh-agent-task".to_string());
        let history = app.update(|ctx| BlocklistAIHistoryModel::handle(ctx));
        history.update(&mut app, |history, ctx| {
            history
                .conversation_mut(&conversation_id)
                .unwrap()
                .update_for_new_request_input(
                    RequestInput {
                        conversation_id,
                        input_messages: HashMap::from([(
                            task_id.clone(),
                            vec![AIAgentInput::UserQuery {
                                query: "继续检查服务器".to_string(),
                                context: Default::default(),
                                static_query_type: None,
                                referenced_attachments: Default::default(),
                                user_query_mode: UserQueryMode::default(),
                                running_command: None,
                                intended_agent: None,
                            }],
                        )]),
                        working_directory: None,
                        model_id: LLMId::from("test-model"),
                        coding_model_id: LLMId::from("test-coding-model"),
                        cli_agent_model_id: LLMId::from("test-cli-model"),
                        computer_use_model_id: LLMId::from("test-computer-use-model"),
                        shared_session_response_initiator: None,
                        request_start_ts: Local::now(),
                        supported_tools_override: None,
                    },
                    stream_id.clone(),
                    fixture.source.id(),
                    ctx,
                )
                .expect("应能在原 CLI 子任务创建新一轮流式输出");
            history.initialize_output_for_response_stream(
                &stream_id,
                conversation_id,
                fixture.source.id(),
                api::response_event::StreamInit {
                    request_id: "ssh-agent-stream".to_string(),
                    conversation_id: String::new(),
                    run_id: String::new(),
                },
                ctx,
            );
        });

        let mut first_message = create_message("streaming-answer", &task_id.to_string());
        first_message.message = Some(api::message::Message::AgentOutput(
            api::message::AgentOutput {
                text: "第一段".to_string(),
            },
        ));
        history.update(&mut app, |history, ctx| {
            history
                .apply_client_actions(
                    &stream_id,
                    vec![api::ClientAction {
                        action: Some(api::client_action::Action::AddMessagesToTask(
                            api::client_action::AddMessagesToTask {
                                task_id: task_id.to_string(),
                                messages: vec![first_message.clone()],
                            },
                        )),
                    }],
                    conversation_id,
                    fixture.source.id(),
                    ctx,
                )
                .expect("展开前应能接收第一段输出");
        });

        let pane_id = fixture.group.update(&mut app, |group, ctx| {
            group
                .open_cli_subagent_pane(fixture.source_pane_id, fixture.block_id.clone(), ctx)
                .unwrap()
        });
        first_message.message = Some(api::message::Message::AgentOutput(
            api::message::AgentOutput {
                text: "第二段".to_string(),
            },
        ));
        history.update(&mut app, |history, ctx| {
            history
                .apply_client_actions(
                    &stream_id,
                    vec![api::ClientAction {
                        action: Some(api::client_action::Action::AppendToMessageContent(
                            api::client_action::AppendToMessageContent {
                                task_id: task_id.to_string(),
                                message: Some(first_message),
                                mask: Some(prost_types::FieldMask {
                                    paths: vec!["agent_output.text".to_string()],
                                }),
                            },
                        )),
                    }],
                    conversation_id,
                    fixture.source.id(),
                    ctx,
                )
                .expect("展开后应继续接收第二段输出");
        });

        history.read(&app, |history, _| {
            let task = history
                .conversation(&conversation_id)
                .unwrap()
                .get_task(&task_id)
                .unwrap();
            let answer = task
                .source()
                .unwrap()
                .messages
                .iter()
                .find(|message| message.id == "streaming-answer")
                .unwrap();
            let Some(api::message::Message::AgentOutput(output)) = answer.message.as_ref() else {
                panic!("流式消息应为 AgentOutput");
            };
            assert_eq!(output.text, "第一段第二段");
        });
        fixture.source.read(&app, |source, ctx| {
            let current = source.cli_subagent_view(&fixture.block_id).unwrap();
            assert_eq!(current.id(), original.id());
            assert!(current.as_ref(ctx).is_in_pane());
            let _ = current.as_ref(ctx).render(ctx);
        });
        fixture
            .group
            .update(&mut app, |group, ctx| group.close_pane(pane_id, ctx));
        fixture.source.read(&app, |source, ctx| {
            let current = source.cli_subagent_view(&fixture.block_id).unwrap();
            assert_eq!(current.id(), original.id());
            assert!(!current.as_ref(ctx).is_in_pane());
            let _ = current.as_ref(ctx).render(ctx);
        });
    });
}

#[test]
fn divider_drag_follows_mouse_events_before_relayout() {
    App::test((), |mut app| async move {
        let _enabled = FeatureFlag::CLISubagentSplitPane.override_enabled(true);
        let fixture = fixture(&mut app);
        fixture.group.update(&mut app, |group, ctx| {
            let peer = group
                .open_cli_subagent_pane(fixture.source_pane_id, fixture.block_id.clone(), ctx)
                .expect("应创建实际分屏");
            let presenter = ctx.presenter(ctx.window_id()).unwrap();
            let mut presenter = presenter.borrow_mut();
            let positions = presenter.position_cache_mut();
            positions.start();
            positions.cache_position_indefinitely(
                PaneId::from(fixture.source_pane_id).position_id(),
                RectF::new(Vector2F::zero(), Vector2F::new(500., 768.)),
            );
            positions.cache_position_indefinitely(
                peer.position_id(),
                RectF::new(Vector2F::new(500., 0.), Vector2F::new(500., 768.)),
            );
            positions.end();
            drop(presenter);
            let PaneNode::Branch(branch) = &group.panes.root else {
                panic!("应存在分屏分支");
            };
            group.start_resizing(
                DraggedBorder {
                    border_id: branch.divider_ids()[0],
                    direction: SplitDirection::Horizontal,
                    start_mouse_location: Vector2F::new(500., 300.),
                    anchor: None,
                },
                ctx,
            );
            // 不执行重新布局，连续三个鼠标事件都必须计入最终位置。
            group.resize_pane(Vector2F::new(510., 300.), ctx);
            group.resize_pane(Vector2F::new(520., 300.), ctx);
            group.resize_pane(Vector2F::new(530., 300.), ctx);
            let PaneNode::Branch(branch) = &group.panes.root else {
                panic!("应保留分屏分支");
            };
            float_cmp::assert_approx_eq!(f32, branch.nodes[0].0 .0, 1.06, epsilon = 0.0001);
            float_cmp::assert_approx_eq!(f32, branch.nodes[1].0 .0, 0.94, epsilon = 0.0001);
        });
    });
}
