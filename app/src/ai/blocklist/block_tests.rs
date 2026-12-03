use super::{
    AIBlock, AIBlockEvent, CollapsibleElementState, CollapsibleExpansionState, TextLocation,
};
use crate::ai::agent::conversation::{AIConversation, AIConversationId};
use crate::ai::blocklist::history_model::{BlocklistAIHistoryEvent, BlocklistAIHistoryModel};
use crate::settings::AISettings;
use crate::terminal::safe_mode_settings::{SafeModeSettings, SecretDisplayMode};
use crate::test_util::ai_agent_tasks::{create_api_task, create_message};
use crate::test_util::settings::initialize_settings_for_tests;
use crate::test_util::{add_window_with_terminal, terminal::initialize_app_for_terminal_view};
use crate::util::link_detection::LinkLocation;
use settings::Setting;
use std::cell::RefCell;
use std::rc::Rc;
use warpui::elements::SecretRange;
use warpui::{App, SingletonEntity};

#[test]
fn reasoning_auto_collapses_when_user_has_not_manually_toggled() {
    App::test((), |mut app| async move {
        initialize_settings_for_tests(&mut app);
        let mut state = CollapsibleElementState::default();
        app.update(|ctx| {
            state.finish_reasoning(ctx);
        });

        assert!(matches!(
            state.expansion_state,
            CollapsibleExpansionState::Collapsed
        ));
    });
}

#[test]
fn always_show_thinking_stays_expanded_after_finish() {
    App::test((), |mut app| async move {
        initialize_settings_for_tests(&mut app);
        AISettings::handle(&app).update(&mut app, |settings, ctx| {
            settings
                .thinking_display_mode
                .set_value(crate::settings::ThinkingDisplayMode::AlwaysShow, ctx)
                .unwrap();
        });

        let mut state = CollapsibleElementState::default();
        app.update(|ctx| {
            state.finish_reasoning(ctx);
        });

        assert!(matches!(
            state.expansion_state,
            CollapsibleExpansionState::Expanded {
                is_finished: true,
                scroll_pinned_to_bottom: false
            }
        ));
    });
}

#[test]
fn manual_collapse_while_streaming_stays_collapsed_after_finish() {
    App::test((), |mut app| async move {
        initialize_settings_for_tests(&mut app);
        let mut state = CollapsibleElementState::default();

        state.toggle_expansion();
        app.update(|ctx| {
            state.finish_reasoning(ctx);
        });

        assert!(matches!(
            state.expansion_state,
            CollapsibleExpansionState::Collapsed
        ));
    });
}

#[test]
fn manual_reexpand_while_streaming_stays_expanded_after_finish() {
    App::test((), |mut app| async move {
        initialize_settings_for_tests(&mut app);
        let mut state = CollapsibleElementState::default();

        state.toggle_expansion();
        state.toggle_expansion();
        app.update(|ctx| {
            state.finish_reasoning(ctx);
        });

        assert!(matches!(
            state.expansion_state,
            CollapsibleExpansionState::Expanded {
                is_finished: true,
                scroll_pinned_to_bottom: false
            }
        ));
    });
}

#[test]
fn dismiss_ai_tooltips_emits_only_for_open_tooltips() {
    App::test((), |mut app| async move {
        initialize_app_for_terminal_view(&mut app);
        let terminal = add_window_with_terminal(&mut app, None);
        let mut message = create_message("tooltip-message", "tooltip-task");
        message.request_id = "tooltip-request".to_owned();
        let conversation = AIConversation::new_restored(
            AIConversationId::new(),
            vec![create_api_task("tooltip-task", vec![message])],
            None,
        )
        .unwrap();
        let conversation_id = conversation.id();
        let task_id = conversation.get_root_task_id().clone();
        let exchange_id = conversation.all_exchanges()[0].id;
        BlocklistAIHistoryModel::handle(&app).update(&mut app, |history, ctx| {
            history.restore_conversations(terminal.id(), vec![conversation], ctx);
            ctx.emit(BlocklistAIHistoryEvent::AppendedExchange {
                conversation_id,
                task_id,
                exchange_id,
                terminal_view_id: terminal.id(),
                is_hidden: false,
                response_stream_id: None,
            });
        });
        let window_id = app.update(|ctx| terminal.window_id(ctx));
        let blocks = app.views_of_type::<AIBlock>(window_id).unwrap();
        assert_eq!(blocks.len(), 1);
        let block = &blocks[0];
        let events = Rc::new(RefCell::new(Vec::new()));
        let recorded_events = events.clone();
        app.update(|ctx| {
            ctx.subscribe_to_view(block, move |_, event, _| match event {
                AIBlockEvent::DismissLinkTooltip => recorded_events.borrow_mut().push("link"),
                AIBlockEvent::DismissSecretTooltip => recorded_events.borrow_mut().push("secret"),
                _ => {}
            });
        });
        block.update(&mut app, |block, ctx| block.dismiss_ai_tooltips(ctx));
        assert!(events.borrow().is_empty());
        block.update(&mut app, |block, ctx| {
            let location = TextLocation::Query { input_index: 0 };
            block.detected_links_state.link_location_open_tooltip = Some(LinkLocation {
                link_range: 0..3,
                location: location.clone(),
            });
            block.secret_redaction_state.show_secret_tooltip(
                &location,
                &SecretRange {
                    char_range: 0..3,
                    byte_range: 0..3,
                },
            );
            block.dismiss_ai_tooltips(ctx);
        });
        assert_eq!(*events.borrow(), ["link", "secret"]);
        block.update(&mut app, |block, ctx| block.dismiss_ai_tooltips(ctx));
        assert_eq!(*events.borrow(), ["link", "secret"]);

        // query 重扫会清掉本地位置，必须同时通知父浮层，后续关闭不能再重复通知。
        events.borrow_mut().clear();
        block.update(&mut app, |block, ctx| {
            let location = TextLocation::Query { input_index: 0 };
            block.detected_links_state.link_location_open_tooltip = Some(LinkLocation {
                link_range: 0..3,
                location,
            });
            block.secret_redaction_state.show_secret_tooltip(
                &location,
                &SecretRange {
                    char_range: 0..3,
                    byte_range: 0..3,
                },
            );
            block.run_secret_redaction_on_user_query(conversation_id, ctx);
            assert!(block
                .detected_links_state
                .link_location_open_tooltip
                .is_none());
            assert!(block
                .secret_redaction_state
                .open_tooltip_location()
                .is_none());
        });
        assert_eq!(*events.borrow(), ["link", "secret"]);
        block.update(&mut app, |block, ctx| {
            block.run_secret_redaction_on_user_query(conversation_id, ctx);
            block.dismiss_ai_tooltips(ctx);
        });
        assert_eq!(*events.borrow(), ["link", "secret"]);

        SafeModeSettings::handle(&app).update(&mut app, |settings, ctx| {
            settings.safe_mode_enabled.set_value(true, ctx).unwrap();
            settings
                .secret_display_mode
                .set_value(SecretDisplayMode::Asterisks, ctx)
                .unwrap();
        });
        events.borrow_mut().clear();
        block.update(&mut app, |block, ctx| {
            let location = TextLocation::Output {
                section_index: 0,
                line_index: 0,
            };
            block.secret_redaction_state.show_secret_tooltip(
                &location,
                &SecretRange {
                    char_range: 0..3,
                    byte_range: 0..3,
                },
            );
            block.handle_complete_output(&Default::default(), ctx);
            assert!(block
                .secret_redaction_state
                .open_tooltip_location()
                .is_none());
        });
        assert_eq!(*events.borrow(), ["secret"]);
        block.update(&mut app, |block, ctx| {
            block.handle_complete_output(&Default::default(), ctx);
            block.dismiss_ai_tooltips(ctx);
        });
        assert_eq!(*events.borrow(), ["secret"]);
    });
}
