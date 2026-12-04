use std::sync::OnceLock;

type UiLocalizer = fn(&str, &str) -> String;

static UI_LOCALIZER: OnceLock<UiLocalizer> = OnceLock::new();

/// 由应用注册语言资源查询，底层组件无需依赖具体产品或语言资源。
pub fn set_ui_localizer(localizer: UiLocalizer) {
    let _ = UI_LOCALIZER.set(localizer);
}

/// 未装配应用语言资源时，独立组件示例沿用默认文案。
pub fn localized_ui(key: &str, fallback: &str) -> String {
    UI_LOCALIZER
        .get()
        .map(|localizer| localizer(key, fallback))
        .unwrap_or_else(|| fallback.to_owned())
}
