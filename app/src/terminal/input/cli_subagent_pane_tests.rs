use super::*;

#[test]
fn cli_subagent_pane_stale_binding_preserves_draft_and_does_not_create_local_conversation() {
    App::test((), |mut app| async move {
        initialize_app(&mut app);
        let terminal = add_window_with_bootstrapped_terminal(&mut app, None, None).await;
        let input = terminal.read(&app, |view, _| view.input().clone());
        let conversation_count = app.read(|ctx| {
            BlocklistAIHistoryModel::as_ref(ctx)
                .all_live_conversations()
                .len()
        });
        input.update(&mut app, |input, ctx| {
            input
                .ai_input_model
                .update(ctx, |model, ctx| model.set_input_type(InputType::AI, ctx));
            input.clear_buffer_and_reset_undo_stack(ctx);
            input.user_insert("不要发送到本地终端", ctx);
            input.bind_cli_subagent_pane(BlockId::new(), AIConversationId::new(), ctx);
            input.submit_ai_query(None, ctx);
            assert_eq!(input.buffer_text(ctx), "不要发送到本地终端");
            assert_eq!(
                BlocklistAIHistoryModel::as_ref(ctx)
                    .all_live_conversations()
                    .len(),
                conversation_count,
            );
        });
    });
}
