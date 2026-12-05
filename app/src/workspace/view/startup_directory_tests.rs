use super::*;
use crate::terminal::session_settings::{
    WorkingDirectoryConfig, WorkingDirectoryMode, WorkingDirectoryPerSourceConfig,
};
use crate::test_util::settings::initialize_settings_for_tests;
use settings::Setting;
use warpui::App;

#[test]
fn tab_directory_context_uses_new_tab_settings_instead_of_split_settings() {
    App::test((), |mut app| async move {
        initialize_settings_for_tests(&mut app);
        SessionSettings::handle(&app).update(&mut app, |settings, ctx| {
            settings
                .working_directory_config
                .set_value(
                    WorkingDirectoryConfig {
                        advanced_mode: true,
                        split_pane: WorkingDirectoryPerSourceConfig {
                            mode: WorkingDirectoryMode::HomeDir,
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                    ctx,
                )
                .unwrap();
        });
        let inherited = PathBuf::from("/repo/中文项目");
        let directory_context = NewSessionDirectoryContext {
            working_directory: Some(inherited.clone()),
            shell: None,
        };
        let shell = AvailableShell::default();
        app.read(|ctx| {
            assert_eq!(
                directory_context.startup_directory(NewSessionSource::Tab, Some(&shell), ctx),
                Some(inherited)
            );
            assert_eq!(
                directory_context.startup_directory(NewSessionSource::SplitPane, Some(&shell), ctx),
                None
            );
        });
    });
}

#[cfg(feature = "local_tty")]
#[test]
fn tab_directory_context_does_not_inherit_a_different_shell_system() {
    App::test((), |mut app| async move {
        initialize_settings_for_tests(&mut app);
        let directory_context = NewSessionDirectoryContext {
            working_directory: Some(PathBuf::from("/home/user/remote")),
            shell: Some(ShellLaunchData::WSL {
                distro: "Ubuntu".to_owned(),
            }),
        };
        let shell = AvailableShell::default();
        app.read(|ctx| {
            assert_eq!(
                directory_context.startup_directory(NewSessionSource::Tab, Some(&shell), ctx),
                None
            );
        });
    });
}

#[test]
fn tab_directory_context_uses_custom_directory_without_a_previous_session() {
    App::test((), |mut app| async move {
        initialize_settings_for_tests(&mut app);
        SessionSettings::handle(&app).update(&mut app, |settings, ctx| {
            settings
                .working_directory_config
                .set_value(
                    WorkingDirectoryConfig {
                        advanced_mode: true,
                        new_tab: WorkingDirectoryPerSourceConfig {
                            mode: WorkingDirectoryMode::CustomDir,
                            custom_dir: "~/中文项目".to_owned(),
                        },
                        ..Default::default()
                    },
                    ctx,
                )
                .unwrap();
        });
        app.read(|ctx| {
            assert_eq!(
                NewSessionDirectoryContext::default().startup_directory(
                    NewSessionSource::Tab,
                    Some(&AvailableShell::default()),
                    ctx,
                ),
                Some(PathBuf::from(shellexpand::tilde("~/中文项目").into_owned()))
            );
        });
    });
}
