use super::*;
use crate::terminal::session_settings::{
    SessionSettings, WorkingDirectoryConfig, WorkingDirectoryMode, WorkingDirectoryPerSourceConfig,
};
use ::settings::Setting;

#[cfg(feature = "local_tty")]
#[test]
fn tab_config_routes_inherited_and_explicit_directories_to_terminal_panes() {
    App::test((), |mut app| async move {
        initialize_app(&mut app);
        let workspace = mock_workspace(&mut app);
        let test_root = tempfile::tempdir().unwrap();
        let root = test_root.path().canonicalize().unwrap();
        let inherited = root.join("继承目录");
        let explicit = root.join("显式目录");
        let split = root.join("分屏目录");
        for directory in [&inherited, &explicit, &split] {
            std::fs::create_dir(directory).unwrap();
        }
        SessionSettings::handle(&app).update(&mut app, |settings, ctx| {
            settings
                .working_directory_config
                .set_value(
                    WorkingDirectoryConfig {
                        advanced_mode: true,
                        split_pane: WorkingDirectoryPerSourceConfig {
                            mode: WorkingDirectoryMode::CustomDir,
                            custom_dir: split.to_string_lossy().into_owned(),
                        },
                        ..Default::default()
                    },
                    ctx,
                )
                .unwrap();
        });
        let source: crate::tab_configs::TabConfig = serde_json::from_value(serde_json::json!({
            "name": "来源标签",
            "panes": [{
                "id": "source",
                "type": "terminal",
                "directory": inherited,
            }],
        }))
        .unwrap();
        workspace.update(&mut app, |workspace, ctx| {
            workspace.open_tab_config_with_params(source, HashMap::new(), None, ctx);
        });
        let target: crate::tab_configs::TabConfig = serde_json::from_value(serde_json::json!({
            "name": "目标标签",
            "panes": [
                {"id": "root", "split": "horizontal", "children": ["inherited", "explicit"]},
                {"id": "inherited", "type": "terminal"},
                {"id": "explicit", "type": "terminal", "directory": explicit},
            ],
        }))
        .unwrap();
        let window_id = app.read(|ctx| workspace.window_id(ctx));
        app.dispatch_typed_action(
            window_id,
            &[workspace.id()],
            &WorkspaceAction::SelectTabConfig(target),
        );
        let panes = workspace.read(&app, |workspace, _| {
            assert_eq!(workspace.tab_count(), 3);
            workspace.active_tab_pane_group().clone()
        });
        let directories = panes.read(&app, |panes, ctx| {
            panes
                .visible_pane_ids()
                .into_iter()
                .map(|id| {
                    panes
                        .terminal_view_from_pane_id(id, ctx)
                        .unwrap()
                        .read(ctx, |view, _| view.model.lock().session_startup_path())
                })
                .collect::<Vec<_>>()
        });
        assert_eq!(directories, vec![Some(inherited), Some(explicit)]);
    });
}
