use super::{
    fallback_font_dropdown_should_include_font, CompactHorizontalTabsWidget, FontType,
    PreserveActiveTabColorWidget, TabIndicatorWidget,
};
use crate::settings::{MonospaceFallbackFontName, DEFAULT_MONOSPACE_FONT_NAME};
use crate::settings_view::settings_page::{FilteredPageType, PageType, SettingsWidget};
use settings::Setting as _;
use warpui::App;

#[test]
fn compact_horizontal_tabs_search_restores_rows_after_clearing() {
    App::test((), |app| async move {
        app.read(|ctx| {
            let mut page = PageType::new_uncategorized(
                vec![
                    Box::new(CompactHorizontalTabsWidget::default()),
                    Box::new(TabIndicatorWidget::default()),
                    Box::new(PreserveActiveTabColorWidget::default()),
                ],
                None,
            );
            for query in ["compact horizontal", "紧凑"] {
                page.update_filter(query, ctx);
                let FilteredPageType::Uncategorized { widgets, .. } = page.get_filtered() else {
                    panic!("应返回设置项列表");
                };
                assert_eq!(widgets.len(), 1);
                assert_eq!(
                    widgets[0].widget_id(),
                    CompactHorizontalTabsWidget::static_widget_id()
                );
            }
            page.update_filter("", ctx);
            let FilteredPageType::Uncategorized { widgets, .. } = page.get_filtered() else {
                panic!("应恢复设置项列表");
            };
            assert_eq!(widgets.len(), 3);
        });
    });
}

#[test]
fn fallback_font_dropdown_includes_default_monospace_font() {
    assert_eq!(MonospaceFallbackFontName::default_value(), "");
    assert!(fallback_font_dropdown_should_include_font(
        DEFAULT_MONOSPACE_FONT_NAME,
        FontType::Monospace,
        FontType::Monospace,
        "",
    ));
}
