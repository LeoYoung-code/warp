use super::*;

#[test]
fn upgrades_only_unchanged_recommended_rules_and_is_idempotent() {
    let legacy = r"\bsk-[a-zA-Z0-9]{48}\b";
    let mut rules = vec![
        CustomSecretRegex {
            name: Some("OpenAI API Key".into()),
            pattern: Regex::new(legacy).unwrap(),
        },
        CustomSecretRegex {
            name: Some("我的自定义规则".into()),
            pattern: Regex::new(legacy).unwrap(),
        },
        CustomSecretRegex {
            name: Some("OpenAI API Key".into()),
            pattern: Regex::new("custom-pattern").unwrap(),
        },
    ];
    assert!(upgrade_recommended_secret_regexes(&mut rules));
    assert_eq!(
        rules[0].pattern.as_str(),
        crate::terminal::model::secrets::regexes::OPENAI_API_KEY
    );
    assert_eq!(rules[1].pattern.as_str(), legacy);
    assert_eq!(rules[2].pattern.as_str(), "custom-pattern");
    assert!(!upgrade_recommended_secret_regexes(&mut rules));
    assert!(!upgrade_recommended_secret_regexes(&mut []));
}
