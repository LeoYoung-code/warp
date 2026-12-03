use super::MissCache;

#[test]
fn test_misses_stay_bounded_and_evict_oldest_without_promoting_reads() {
    let cache = MissCache::new(3);
    for name in ["a", "b", "c"] {
        cache.insert(name.to_owned());
    }
    assert!(cache.contains("a"));
    cache.insert("b".to_owned());
    assert_eq!(cache.len(), 3);
    cache.insert("d".to_owned());
    assert!(!cache.contains("a"));
    assert!(cache.contains("b"));
    for index in 0..1_000 {
        cache.insert(format!("miss-{index}"));
        assert_eq!(cache.len(), 3);
    }
}

#[test]
fn test_default_misses_never_exceed_256() {
    let cache = MissCache::default();
    for index in 0..1_000 {
        cache.insert(format!("miss-{index}"));
    }
    assert_eq!(cache.len(), 256);
    assert!(!cache.contains("miss-0"));
    assert!(cache.contains("miss-999"));
}

#[test]
fn test_zero_capacity_does_not_store_misses() {
    let cache = MissCache::new(0);
    cache.insert("a".to_owned());
    assert_eq!(cache.len(), 0);
}
