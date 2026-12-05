use super::*;

#[test]
fn chinese_resource_bundle_loads_without_fluent_errors() {
    let loader = fluent_language_loader!();
    loader
        .load_fallback_language(&Localizations)
        .expect("英文回退资源应符合 Fluent 语法");
    loader
        .load_languages(&Localizations, &["zh-CN".parse().unwrap()])
        .expect("完整中文资源应符合 Fluent 语法");
}

#[test]
fn split_diff_resources_follow_locale_and_support_chinese_search() {
    for (language, suffix) in [
        ("en", "split diff layout"),
        ("zh-CN", "并排差异布局"),
        ("ja", "左右分割の差分レイアウト"),
        ("ru", "параллельное отображение различий"),
    ] {
        let loader = fluent_language_loader!();
        loader
            .load_fallback_language(&Localizations)
            .expect("回退资源应有效");
        loader
            .load_languages(&Localizations, &[language.parse().unwrap()])
            .expect("布局文案应能按语言加载");
        assert_eq!(loader.get("toggle-suffix-split-diff-layout"), suffix);
        for key in [
            "settings-code-split-diff-layout",
            "settings-code-split-diff-layout-desc",
            "code-review-switch-to-split-diff",
            "code-review-switch-to-unified-diff",
            "code-review-diff-original",
            "code-review-diff-modified",
            "code-review-diff-original-help",
            "code-review-diff-modified-help",
        ] {
            assert_ne!(loader.get(key), key, "{language}: {key}");
        }
        if language == "zh-CN" {
            assert!(loader
                .get("toggle-suffix-split-diff-layout")
                .contains("并排"));
            assert!(loader
                .get("settings-code-split-diff-layout")
                .contains("并排"));
        }
    }
}
