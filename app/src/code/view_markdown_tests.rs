use super::*;
use crate::code::editor_management::CodeManager;
use crate::notebooks::editor::keys::NotebookKeybindings;
use crate::terminal::local_shell::LocalShellState;
use std::{cell::Cell, rc::Rc, time::Duration};
use warp_editor::content::buffer::InitialBufferState;
use warpui::r#async::Timer;
use warpui::{platform::WindowStyle, App};

#[test]
fn remote_markdown_preview_focus_follows_the_visible_editor() {
    App::test((), |mut app| async move {
        crate::test_util::terminal::initialize_app_for_terminal_view(&mut app);
        app.add_singleton_model(NotebookKeybindings::new);
        app.add_singleton_model(warp_files::FileModel::new);
        app.add_singleton_model(GlobalBufferModel::new);
        app.add_singleton_model(|_| CodeManager::default());
        app.add_singleton_model(|_| LocalShellState::NotLoaded);
        let (window_id, handle) = app.add_window(WindowStyle::NotStealFocus, |ctx| {
            CodeView::new(
                CodeSource::New {
                    default_directory: None,
                },
                None,
                ctx,
            )
        });
        handle.update(&mut app, |view, ctx| {
            view.set_remote_markdown_rendered(true, ctx);
        });
        let rendered = handle.read(&app, |view, _| {
            view.tab_group[0]
                .rendered_markdown_view
                .clone()
                .expect("rendered preview")
        });
        app.read(|ctx| {
            assert!(ctx.check_view_or_child_focused(window_id, &rendered.id()));
        });
        handle.update(&mut app, |view, ctx| {
            view.set_remote_markdown_rendered(false, ctx);
        });
        handle.read(&app, |view, ctx| {
            assert!(view.tab_group[0].rendered_markdown_view.is_none());
            assert!(ctx.check_view_or_child_focused(window_id, &view.tab_group[0].editor_view.id()));
        });
    });
}

#[test]
fn local_markdown_toggle_captures_scroll_after_find_and_focus() {
    App::test((), |mut app| async move {
        crate::test_util::terminal::initialize_app_for_terminal_view(&mut app);
        app.add_singleton_model(NotebookKeybindings::new);
        app.add_singleton_model(warp_files::FileModel::new);
        app.add_singleton_model(GlobalBufferModel::new);
        app.add_singleton_model(|_| CodeManager::default());
        app.add_singleton_model(|_| LocalShellState::NotLoaded);
        let (window_id, handle) = app.add_window(WindowStyle::NotStealFocus, |ctx| {
            CodeView::new(
                CodeSource::New {
                    default_directory: None,
                },
                None,
                ctx,
            )
        });
        let text = (1..=200)
            .map(|section| format!("## SECTION-{section:03}\n\n用于滚动定位的正文。\n\n"))
            .collect::<String>();
        let editor = handle.update(&mut app, |view, ctx| {
            let tab = &mut view.tab_group[0];
            tab.path = Some("scroll-test.md".into());
            tab.editor_view.update(ctx, |local, ctx| {
                local.reset_with_state(InitialBufferState::plain_text(&text), ctx);
                local.set_new_file(false);
            });
            tab.editor_view.as_ref(ctx).editor().clone()
        });
        let (render_state, searcher) = editor.read(&app, |view, ctx| {
            (
                view.model.as_ref(ctx).render_state().clone(),
                view.searcher.clone(),
            )
        });
        app.read(|ctx| render_state.as_ref(ctx).layout_complete())
            .await;
        for _ in 0..3 {
            app.update(|ctx| {
                ctx.presenter(window_id).unwrap().borrow_mut().build_scene(
                    vec2f(900., 600.),
                    1.,
                    None,
                    ctx,
                );
            });
            Timer::after(Duration::from_millis(10)).await;
            app.read(|ctx| render_state.as_ref(ctx).layout_complete())
                .await;
        }
        let (search_tx, search_rx) = async_channel::unbounded();
        let find_bar = app.read(|ctx| {
            ctx.views_of_type::<crate::code::editor::find::view::CodeEditorFind>(window_id)
                .unwrap()
                .into_iter()
                .next()
                .unwrap()
        });
        find_bar.update(&mut app, |find, _ctx| find.set_open(true));
        app.update(|ctx| {
            ctx.subscribe_to_model(&searcher, move |_, event, _| {
                if matches!(event, warp_editor::search::SearchEvent::Updated) {
                    search_tx.try_send(()).unwrap();
                }
            });
        });
        searcher.update(&mut app, |searcher, ctx| {
            searcher.set_auto_select(true);
            searcher.set_query("SECTION-120", ctx);
        });
        search_rx.recv().await.unwrap();
        editor.update(&mut app, |view, ctx| view.close_find_bar(true, ctx));
        app.read(|ctx| render_state.as_ref(ctx).layout_complete())
            .await;
        let expected = handle.read(&app, |view, ctx| view.scroll_fraction(ctx).unwrap());
        assert!(
            expected > 0.4,
            "搜索定位后应位于文档中段，实际为 {expected}"
        );

        let emitted_fraction = Rc::new(Cell::new(None));
        let captured = emitted_fraction.clone();
        app.update(|ctx| {
            ctx.subscribe_to_view(&handle, move |_, event, _| {
                if let CodeViewEvent::Pane(PaneEvent::ReplaceWithFilePane {
                    scroll_fraction, ..
                }) = event
                {
                    captured.set(scroll_fraction.map(|fraction| fraction.into_inner()));
                }
            });
        });
        handle.update(&mut app, |view, ctx| {
            view.focus(ctx);
            view.handle_action(&CodeViewAction::RenderMarkdown, ctx);
        });
        assert_eq!(emitted_fraction.get(), Some(expected));
    });
}
