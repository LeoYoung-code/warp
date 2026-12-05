use std::{io::Write, path::Path, sync::Arc, time::Duration};

use pathfinder_geometry::vector::vec2f;

#[cfg(feature = "local_fs")]
use repo_metadata::RepoMetadataModel;
use repo_metadata::{repositories::DetectedRepositories, watcher::DirectoryWatcher};
use warp_core::ui::appearance::Appearance;
#[cfg(feature = "local_fs")]
use warp_files::FileModel;
use warpui::{platform::WindowStyle, r#async::Timer, App, SingletonEntity, View};

use crate::terminal::keys::TerminalKeybindings;
use crate::{
    auth::{AuthManager, AuthStateProvider},
    cloud_object::model::persistence::ObjectStoreModel,
    notebooks::{editor::keys::NotebookKeybindings, file::is_markdown_file},
    search::files::model::FileSearchModel,
    settings_view::keybindings::KeybindingChangedNotifier,
    terminal::model::session::Session,
    test_util::settings::initialize_settings_for_tests,
    workspace::ActiveSession,
    workspaces::user_workspaces::UserWorkspaces,
    GlobalResourceHandles, GlobalResourceHandlesProvider,
};

use crate::notebooks::context_menu::MenuSource;

use super::{FileNotebookView, FileState};

fn init_app(app: &mut App) {
    initialize_settings_for_tests(app);

    let global_resource_handles = GlobalResourceHandles::mock(app);
    app.add_singleton_model(|_| GlobalResourceHandlesProvider::new(global_resource_handles));
    app.add_singleton_model(|_| Appearance::mock());
    app.add_singleton_model(|_| ActiveSession::default());
    app.add_singleton_model(|_| KeybindingChangedNotifier::new());
    app.add_singleton_model(DirectoryWatcher::new);
    app.add_singleton_model(|_| DetectedRepositories::default());
    #[cfg(feature = "local_fs")]
    app.add_singleton_model(RepoMetadataModel::new);
    app.add_singleton_model(FileSearchModel::new);
    app.add_singleton_model(FileModel::new);
    app.add_singleton_model(NotebookKeybindings::new);
    app.add_singleton_model(TerminalKeybindings::new);
    app.add_singleton_model(ObjectStoreModel::mock);
    app.add_singleton_model(|_| AuthStateProvider::new_for_test());
    app.add_singleton_model(AuthManager::new_for_test);
    app.add_singleton_model(|ctx| UserWorkspaces::mock(vec![], ctx));
    #[cfg(feature = "voice_input")]
    app.add_singleton_model(voice_input::VoiceInput::new);
}

#[test]
fn test_load_local() {
    App::test((), |mut app| async move {
        init_app(&mut app);
        let (_, handle) = app.add_window(WindowStyle::NotStealFocus, FileNotebookView::new);
        let session = Arc::new(Session::test());
        handle
            .update(&mut app, |file_notebook, ctx| {
                file_notebook.open_local("../README.md", Some(session), ctx);

                let file_id = file_notebook
                    .file_id
                    .expect("File should be opened and have a file_id");

                let future_handle = FileModel::as_ref(ctx)
                    .get_future_handle(file_id)
                    .expect("Loading future should be present");

                ctx.await_spawned_future(future_handle.future_id())
            })
            .await;

        app.read(|ctx| {
            assert_eq!(&handle.as_ref(ctx).title(), "README.md");
            let location = handle
                .as_ref(ctx)
                .location
                .as_ref()
                .expect("Location should be set");
            assert_eq!(location.breadcrumbs, "..");

            let editor = handle.as_ref(ctx).editor.as_ref(ctx);
            assert!(!editor.is_editable(ctx));
            // We don't want to check the actual README contents, but it should be clearly non-empty.
            assert!(editor.markdown(ctx).len() > 4);

            // Rendering should not panic.
            handle.as_ref(ctx).render(ctx);
        });
    });
}

#[test]
fn test_loaded_markdown_restores_scroll_after_real_viewport_layout() {
    App::test((), |mut app| async move {
        init_app(&mut app);
        let mut file = tempfile::Builder::new().suffix(".md").tempfile().unwrap();
        for section in 1..=220 {
            writeln!(
                file,
                "## 第 {section:03} 节：位置标记 SECTION-{section:03}\n\n这是用于滚动恢复测试的中文正文。\n\n- 项目 {section}\n- 数字自然排序示例：file2、file10\n\n```rust\nlet section = {section};\n```\n"
            )
            .unwrap();
        }
        let (window_id, handle) = app.add_window(WindowStyle::NotStealFocus, FileNotebookView::new);
        handle
            .update(&mut app, |view, ctx| {
                view.set_pending_scroll_fraction(Some(0.65));
                assert_eq!(
                    view.scroll_fraction(ctx),
                    Some(0.65),
                    "读取完成前切回源码也应保留目标比例"
                );
                view.open_local(file.path(), Some(Arc::new(Session::test())), ctx);
                let file_id = view.file_id.expect("应开始读取 Markdown 文件");
                // 文件视图先处理 FileLoaded；此回调同步核验 set_content 刚提交的目标。
                ctx.subscribe_to_model(&FileModel::handle(ctx), move |view, _, event, ctx| {
                    if event.file_id() == file_id
                        && matches!(event, warp_files::FileModelEvent::FileLoaded { .. })
                    {
                        assert_eq!(view.scroll_fraction(ctx), Some(0.65));
                    }
                });
                let future = FileModel::as_ref(ctx)
                    .get_future_handle(file_id)
                    .expect("应存在文件读取任务");
                ctx.await_spawned_future(future.future_id())
            })
            .await;

        let render_state = handle.read(&app, |view, ctx| {
            assert!(matches!(view.file_state, FileState::Loaded(_)));
            view.editor
                .as_ref(ctx)
                .model()
                .as_ref(ctx)
                .render_state()
                .clone()
        });
        app.read(|ctx| render_state.as_ref(ctx).layout_complete())
            .await;
        handle.read(&app, |view, ctx| {
            let fraction = view.scroll_fraction(ctx).unwrap();
            assert!(
                (fraction - 0.65).abs() < 0.02,
                "异步读取和布局期间切回源码也应保留目标比例，实际为 {fraction}"
            );
        });

        // 使用真实的元素布局和异步尺寸重排，覆盖零宽视口到可见预览的完整链路。
        for _ in 0..3 {
            app.update(|ctx| {
                let presenter = ctx.presenter(window_id).unwrap();
                presenter
                    .borrow_mut()
                    .build_scene(vec2f(900., 600.), 1., None, ctx);
            });
            Timer::after(Duration::from_millis(10)).await;
            app.read(|ctx| render_state.as_ref(ctx).layout_complete())
                .await;
        }

        app.read(|ctx| {
            let actual = render_state.as_ref(ctx).scroll_fraction();
            assert!(
                (actual - 0.65).abs() < 0.02,
                "真实布局后应保留滚动比例，实际为 {actual}"
            );
        });
    });
}

#[test]
fn test_load_before_session() {
    // There might not be a session if:
    // * Restoring a file notebook, since terminal panes won't have bootstrapped yet
    // * Only notebooks are open
    App::test((), |mut app| async move {
        init_app(&mut app);
        let (window_id, handle) = app.add_window(WindowStyle::NotStealFocus, FileNotebookView::new);

        // Open a file we know exists to verify that the view can render.
        handle
            .update(&mut app, |file_notebook, ctx| {
                file_notebook.open_local("../README.md", None, ctx);
                match &file_notebook.file_state {
                    FileState::Loading(source) => {
                        assert_eq!(source.local_path(), Some(Path::new("../README.md")))
                    }
                    other => panic!("Expected FileState::Loading, got {other:?}"),
                }

                let file_id = file_notebook
                    .file_id
                    .expect("File should be opened and have a file_id");

                let future_handle = FileModel::as_ref(ctx)
                    .get_future_handle(file_id)
                    .expect("Loading future should be present");

                ctx.await_spawned_future(future_handle.future_id())
            })
            .await;

        handle.read(&app, |view, _| {
            let expected_path = dunce::canonicalize("../README.md").expect("Path exists");

            assert_eq!(view.title(), expected_path.display().to_string());
            assert!(view.location.is_none());

            match &view.file_state {
                FileState::Loaded(source) => {
                    assert_eq!(source.local_path(), Some(expected_path.as_path()));
                }
                other => panic!("Expected FileState::Loaded, got {other:?}"),
            };
        });

        // Once a local session is available, the view should use it.
        let session = Arc::new(Session::test());
        ActiveSession::handle(&app).update(&mut app, |active_session, ctx| {
            active_session.set_session_for_test(window_id, session.clone(), Some("."), None, ctx);
        });

        handle.read(&app, |view, _| {
            assert_eq!(&view.title(), "README.md");
            // The location should be set, but the exact breadcrumbs depend on where the repo
            // is located.
            assert!(view.location.is_some());
        });
    });
}

#[test]
fn test_load_static() {
    App::test((), |mut app| async move {
        init_app(&mut app);
        let (_, handle) = app.add_window(WindowStyle::NotStealFocus, FileNotebookView::new);

        handle.update(&mut app, |file_notebook, ctx| {
            file_notebook.open_static("Test Title", "Test Content", ctx);
            assert!(file_notebook.file_id.is_none());

            assert!(matches!(file_notebook.file_state, FileState::Loaded(_)));
            assert_eq!(file_notebook.title(), "Test Title");
            assert!(file_notebook.location.is_none());

            let editor = file_notebook.editor.as_ref(ctx);
            assert!(!editor.is_editable(ctx));
            // We don't want to check the actual README contents, but it should be clearly non-empty.
            assert!(editor.markdown(ctx).len() > 4);

            // Rendering should not panic.
            file_notebook.render(ctx);
        });
    });
}

#[test]
fn test_markdown_file_detection() {
    assert!(is_markdown_file("README.md"));
    assert!(is_markdown_file("DATABASE.MD"));
    assert!(is_markdown_file("notes.markdown"));
    assert!(is_markdown_file("README"));
    assert!(is_markdown_file("license"));
    assert!(is_markdown_file("CHANGELOG"));
    assert!(is_markdown_file("ReadMe"));

    assert!(!is_markdown_file("README.txt"));
    assert!(!is_markdown_file("main.rs"));
    assert!(!is_markdown_file("notes"));
}

#[test]
fn test_file_notebook_mermaid_context_menu_does_not_show_copy_image() {
    App::test((), |mut app| async move {
        init_app(&mut app);
        let (_, handle) = app.add_window(WindowStyle::NotStealFocus, FileNotebookView::new);

        handle.update(&mut app, |file_notebook, ctx| {
            file_notebook.open_static("Test Title", "```mermaid\ngraph TD\nA --> B\n```", ctx);

            let source = MenuSource::RichTextEditor {
                parent_offset: vec2f(0., 0.),
                editor: file_notebook.editor.clone(),
            };
            file_notebook.context_menu.show_context_menu(source, ctx);

            let item_names = file_notebook.context_menu.item_names(ctx);
            assert!(!item_names.contains(&"Copy image"));
        });
    });
}

#[test]
fn test_markdown_toggle_shortcut_only_handled_for_toggleable_files() {
    App::test((), |mut app| async move {
        init_app(&mut app);
        app.update(super::init);
        let (window_id, handle) = app.add_window(WindowStyle::NotStealFocus, FileNotebookView::new);
        let session = Arc::new(Session::test());
        let keystroke =
            warpui::keymap::Keystroke::parse(super::TOGGLE_MARKDOWN_DISPLAY_MODE_KEY_BINDING)
                .unwrap();
        let press_shortcut = |app: &App| {
            app.dispatch_keystroke(window_id, &[handle.id()], &keystroke, false)
                .unwrap()
        };

        assert!(
            !press_shortcut(&app),
            "a pane with no file has no raw view to switch to"
        );

        handle.update(&mut app, |file_notebook, ctx| {
            file_notebook.open_local("../README.md", Some(session.clone()), ctx);
        });
        assert!(
            press_shortcut(&app),
            "a rendered Markdown file should be toggleable from the keyboard"
        );

        handle.update(&mut app, |file_notebook, ctx| {
            file_notebook.open_local("../Cargo.toml", Some(session), ctx);
        });
        assert!(
            !press_shortcut(&app),
            "a file without a Rendered/Raw toggle should not respond to the shortcut"
        );
    });
}

#[cfg(target_os = "macos")]
#[test]
fn markdown_preview_scrolls_wide_tables_and_keeps_paragraphs_wrapped() {
    use crate::notebooks::editor::view::EditorViewAction;
    use warp_editor::render::model::{BlockItem, WidthSetting};
    use warpui::{units::Pixels, TypedActionView};

    // 默认测试字体返回空字形，无法验证真实换行；用原生字体验证实际排版。
    // 表格开关的测试覆盖是线程局部状态，局部单线程池使并行布局也处于同一覆盖范围。
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap();
    pool.install(|| {
        App::test((), |mut app| async move {
            app.update(|ctx| {
                warpui::fonts::Cache::handle(ctx).update(ctx, |cache, _ctx| {
                    *cache =
                        warpui::fonts::Cache::new(Box::new(warpui::platform::mac::FontDB::new()));
                    cache
                        .get_or_load_system_font("Menlo")
                        .expect("应能加载等宽字体");
                    cache
                        .get_or_load_system_font("Helvetica")
                        .expect("应能加载界面字体");
                });
            });
            init_app(&mut app);
            let _tables = crate::features::FeatureFlag::MarkdownTables.override_enabled(true);
            let paragraph =
                "Markdown paragraphs should wrap at the viewport width. 中文正文应自动换行。 "
                    .repeat(100);
            let columns = (1..=12)
                .map(|n| format!("Wide table column {n} 中文列"))
                .collect::<Vec<_>>();
            let markdown = format!(
                "| {} |\n| {} |\n| {} |\n\n{paragraph}\n",
                columns.join(" | "),
                vec!["---"; columns.len()].join(" | "),
                columns.join(" | "),
            );
            let (window_id, view) =
                app.add_window(WindowStyle::NotStealFocus, FileNotebookView::new);
            let (editor, state) = view.update(&mut app, |view, ctx| {
                view.open_static("wide-table.md", &markdown, ctx);
                let editor = view.editor.clone();
                let state = editor
                    .as_ref(ctx)
                    .model()
                    .as_ref(ctx)
                    .render_state()
                    .clone();
                (editor, state)
            });
            app.read(|ctx| state.as_ref(ctx).layout_complete()).await;
            for _ in 0..3 {
                app.update(|ctx| {
                    ctx.presenter(window_id).unwrap().borrow_mut().build_scene(
                        vec2f(400., 300.),
                        1.,
                        None,
                        ctx,
                    );
                });
                Timer::after(Duration::from_millis(10)).await;
                app.read(|ctx| state.as_ref(ctx).layout_complete()).await;
            }
            app.read(|ctx| {
                let state = state.as_ref(ctx);
                assert_eq!(state.width_setting(), WidthSetting::FitViewport);
                let horizontal = state.scroll_data_horizontal();
                let content = state.content();
                let table = content
                    .block_items()
                    .find_map(|block| match block {
                        BlockItem::Table(table) => Some(table),
                        _ => None,
                    })
                    .expect("完整解析与布局后应保留富表格");
                assert!(
                    horizontal.total_size > horizontal.visible_px,
                    "宽表格应超出视口：总宽={}，视口={}，表格固有宽={}",
                    horizontal.total_size.as_f32(),
                    horizontal.visible_px.as_f32(),
                    table.width().as_f32(),
                );
                assert_eq!(
                    table.viewport_width(horizontal.visible_px),
                    table.width(),
                    "宽表格应由外层滚动，不再产生内层横滚"
                );
                let paragraph = content
                    .block_items()
                    .find_map(|block| match block {
                        BlockItem::Paragraph(paragraph) => Some(paragraph),
                        _ => None,
                    })
                    .expect("应保留普通正文段落");
                assert!(paragraph.height().as_f32() > paragraph.first_line_height() * 2.);
                assert!(
                    paragraph.width() <= horizontal.visible_px,
                    "正文应继续按视口换行"
                );
            });
            editor.update(&mut app, |editor, ctx| {
                editor.handle_action(&EditorViewAction::ScrollHorizontal(Pixels::new(-120.)), ctx);
            });
            let scrolled = app.read(|ctx| state.as_ref(ctx).scroll_data_horizontal().scroll_start);
            assert!(scrolled > Pixels::zero(), "横向动作应滚动宽表格");
            editor.update(&mut app, |editor, ctx| {
                editor.handle_action(
                    &EditorViewAction::ScrollHorizontal(Pixels::new(1_000_000.)),
                    ctx,
                );
            });
            app.read(|ctx| {
                assert_eq!(
                    state.as_ref(ctx).scroll_data_horizontal().scroll_start,
                    Pixels::zero()
                )
            });
        })
    });
}
