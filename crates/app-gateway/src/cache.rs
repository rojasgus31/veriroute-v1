use lru::LruCache;
use std::num::NonZeroUsize;
use std::sync::Mutex;

pub struct ResponseCache {
    cache: Mutex<LruCache<String, String>>,
}

impl ResponseCache {
    pub fn new(capacity: usize) -> Self {
        Self {
            cache: Mutex::new(LruCache::new(NonZeroUsize::new(capacity).unwrap())),
        }
    }

    pub fn get(&self, key: &str) -> Option<String> {
        let mut cache = self.cache.lock().unwrap();
        cache.get(key).cloned()
    }

    pub fn put(&self, key: String, value: String) {
        let mut cache = self.cache.lock().unwrap();
        cache.put(key, value);
    }
}
