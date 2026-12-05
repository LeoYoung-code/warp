use super::*;
use crate::test_util::settings::initialize_settings_for_tests;
use settings::{PrivatePreferences, PublicPreferences, Setting, SettingsManager};
use std::path::PathBuf;
use warpui::{App, SingletonEntity};
use warpui_extras::user_preferences::in_memory::InMemoryPreferences;
use warpui_extras::user_preferences::toml_backed::TomlBackedUserPreferences;

#[test]
fn compact_horizontal_tabs_persists_changes_across_restarts() {
    fn change_in_fresh_app(file_path: PathBuf, expected: bool, next: bool) {
        App::test((), |mut app| async move {
            app.add_singleton_model(move |_| {
                let (prefs, error) = TomlBackedUserPreferences::new(file_path);
                assert!(error.is_none());
                PublicPreferences::new(Box::new(prefs))
            });
            app.add_singleton_model(|_| {
                PrivatePreferences::new(Box::<InMemoryPreferences>::default())
            });
            app.add_singleton_model(|_| SettingsManager::default());
            TabSettings::register(&mut app);
            app.read(|ctx| assert_eq!(*TabSettings::as_ref(ctx).compact_horizontal_tabs, expected));
            TabSettings::handle(&app).update(&mut app, |settings, ctx| {
                settings
                    .compact_horizontal_tabs
                    .set_value(next, ctx)
                    .unwrap();
            });
        });
    }

    let was_enabled = settings::is_settings_file_enabled();
    settings::set_settings_file_enabled(true);
    let dir = tempfile::tempdir().unwrap();
    let file_path = dir.path().join("settings.toml");
    change_in_fresh_app(file_path.clone(), false, true);
    let document = std::fs::read_to_string(&file_path)
        .unwrap()
        .parse::<toml::Value>()
        .unwrap();
    assert_eq!(
        document["appearance"]["tabs"]["compact_horizontal_tabs"].as_bool(),
        Some(true)
    );
    change_in_fresh_app(file_path.clone(), true, false);
    change_in_fresh_app(file_path, false, false);
    settings::set_settings_file_enabled(was_enabled);
}

#[test]
fn use_latest_user_prompt_as_conversation_title_in_tab_names_defaults_to_false() {
    App::test((), |mut app| async move {
        initialize_settings_for_tests(&mut app);

        TabSettings::handle(&app).read(&app, |settings, _ctx| {
            assert!(!*settings.use_latest_user_prompt_as_conversation_title_in_tab_names);
        });
    });
}

#[test]
fn use_latest_user_prompt_as_conversation_title_in_tab_names_uses_vertical_tabs_path() {
    assert_eq!(
        UseLatestUserPromptAsConversationTitleInTabNames::toml_path(),
        Some("appearance.vertical_tabs.use_latest_prompt_as_title")
    );
    assert_eq!(
        UseLatestUserPromptAsConversationTitleInTabNames::hierarchy(),
        Some("appearance.vertical_tabs")
    );
    assert_eq!(
        UseLatestUserPromptAsConversationTitleInTabNames::toml_key(),
        "use_latest_prompt_as_title"
    );
}

#[test]
fn show_vertical_tab_panel_in_restored_windows_defaults_to_false() {
    App::test((), |mut app| async move {
        initialize_settings_for_tests(&mut app);

        TabSettings::handle(&app).read(&app, |settings, _ctx| {
            assert!(!*settings.show_vertical_tab_panel_in_restored_windows);
        });
    });
}

#[test]
fn show_vertical_tab_panel_in_restored_windows_uses_vertical_tabs_path() {
    assert_eq!(
        ShowVerticalTabPanelInRestoredWindows::toml_path(),
        Some("appearance.vertical_tabs.show_panel_in_restored_windows")
    );
    assert_eq!(
        ShowVerticalTabPanelInRestoredWindows::hierarchy(),
        Some("appearance.vertical_tabs")
    );
    assert_eq!(
        ShowVerticalTabPanelInRestoredWindows::toml_key(),
        "show_panel_in_restored_windows"
    );
}
