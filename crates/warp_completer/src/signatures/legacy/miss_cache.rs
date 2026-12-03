use std::collections::{HashSet, VecDeque};
use std::sync::{RwLock, RwLockReadGuard, RwLockWriteGuard};

const MAX_CACHED_MISSES: usize = 256;

/// 有界失败缓存；读取不修改顺序，仅新插入时取得写锁。
pub(super) struct MissCache {
    capacity: usize,
    entries: RwLock<MissCacheEntries>,
}

#[derive(Default)]
struct MissCacheEntries {
    order: VecDeque<String>,
    set: HashSet<String>,
}

impl Default for MissCache {
    fn default() -> Self {
        Self::new(MAX_CACHED_MISSES)
    }
}

impl MissCache {
    fn new(capacity: usize) -> Self {
        Self {
            capacity,
            entries: RwLock::default(),
        }
    }

    pub(super) fn contains(&self, command: &str) -> bool {
        self.read().set.contains(command)
    }

    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.read().set.len()
    }

    pub(super) fn insert(&self, command: String) {
        let mut entries = self.write();
        if self.capacity == 0 || entries.set.contains(&command) {
            return;
        }
        if entries.order.len() >= self.capacity {
            if let Some(oldest) = entries.order.pop_front() {
                entries.set.remove(&oldest);
            }
        }
        entries.order.push_back(command.clone());
        entries.set.insert(command);
    }

    fn read(&self) -> RwLockReadGuard<'_, MissCacheEntries> {
        self.entries
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn write(&self) -> RwLockWriteGuard<'_, MissCacheEntries> {
        self.entries
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[cfg(test)]
#[path = "miss_cache_tests.rs"]
mod tests;
