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
