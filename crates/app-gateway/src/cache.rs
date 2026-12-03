use std::collections::HashMap;
use std::hash::Hash;
use std::sync::RwLock;
use std::time::{Duration, Instant};

pub const DEFAULT_CACHE_TTL_SECS: u64 = 20;

pub struct TtlCache<K, V> {
    ttl: Duration,
    max_entries: usize,
    entries: RwLock<HashMap<K, (V, Instant)>>,
}

impl<K, V> TtlCache<K, V>
where
    K: Eq + Hash + Clone,
    V: Clone,
{
    pub fn new(ttl: Duration, max_entries: usize) -> Self {
        Self {
            ttl,
            max_entries: max_entries.max(1),
            entries: RwLock::new(HashMap::new()),
        }
    }

    pub fn get(&self, key: &K) -> Option<V> {
        {
            let guard = self.entries.read().expect("ttl cache read lock poisoned");
            if let Some((value, inserted_at)) = guard.get(key) {
                if inserted_at.elapsed() < self.ttl {
                    return Some(value.clone());
                }
            } else {
                return None;
            }
        }

        let mut guard = self.entries.write().expect("ttl cache write lock poisoned");
        if let Some((_, inserted_at)) = guard.get(key) {
            if inserted_at.elapsed() >= self.ttl {
                guard.remove(key);
            }
        }
        None
    }

    pub fn insert(&self, key: K, value: V) {
        let mut guard = self.entries.write().expect("ttl cache write lock poisoned");
        let ttl = self.ttl;

        if guard.len() >= self.max_entries && !guard.contains_key(&key) {
            guard.retain(|_, (_, inserted_at)| inserted_at.elapsed() < ttl);
        }

        if guard.len() >= self.max_entries && !guard.contains_key(&key) {
            if let Some(oldest_key) = guard
                .iter()
                .min_by_key(|(_, (_, inserted_at))| *inserted_at)
                .map(|(k, _)| k.clone())
            {
                guard.remove(&oldest_key);
            }
        }

        guard.insert(key, (value, Instant::now()));
    }

    pub fn invalidate(&self, key: &K) {
        let mut guard = self.entries.write().expect("ttl cache write lock poisoned");
        guard.remove(key);
    }
}
