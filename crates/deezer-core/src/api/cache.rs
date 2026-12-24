//! In-memory LRU response cache with JSON persistence to disk.
//!
//! Caches frequently queried API responses (album/artist/playlist/genre
//! details, search results) for [`Config::cache_ttl_secs`] seconds. Entries are
//! kept in memory ordered by last use and evicted least-recently-used once the
//! capacity is reached, and persisted as JSON in the cache directory so a
//! restart can serve recently visited pages instantly.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tracing::debug;

use crate::Config;

/// Current on-disk cache format. Bump to discard incompatible files.
const CACHE_VERSION: u32 = 1;

/// Maximum number of responses kept in the cache (LRU eviction beyond this).
const MAX_ENTRIES: usize = 200;

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn cache_path() -> Option<PathBuf> {
    Config::cache_dir()
        .or_else(Config::dir)
        .map(|d| d.join("api_cache.json"))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Entry {
    /// JSON-encoded response value.
    value: String,
    /// Unix time (seconds) when the entry was stored, for TTL checks.
    inserted_at: u64,
    /// Access stamp used to order entries from least to most recently used.
    last_used: u64,
}

#[derive(Debug, Serialize, Deserialize)]
struct CacheFile {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    entries: HashMap<String, Entry>,
    #[serde(default)]
    clock: u64,
}

/// LRU cache of API responses, backed by a JSON file on disk.
#[derive(Debug)]
pub struct ResponseCache {
    entries: HashMap<String, Entry>,
    /// Monotonic access counter; higher means more recently used.
    clock: u64,
    /// Entry lifetime in seconds; `0` disables caching.
    ttl_secs: u64,
}

impl ResponseCache {
    /// Load the persisted cache (dropping expired entries and incompatible
    /// files) with the given TTL in seconds.
    pub fn load(ttl_secs: u64) -> Self {
        let mut cache = Self {
            entries: HashMap::new(),
            clock: 0,
            ttl_secs,
        };
        let Some(path) = cache_path() else {
            return cache;
        };
        let Ok(raw) = std::fs::read_to_string(&path) else {
            return cache;
        };
        let Ok(file) = serde_json::from_str::<CacheFile>(&raw) else {
            return cache;
        };
        if file.version != CACHE_VERSION {
            return cache;
        }
        cache.clock = file.clock;
        let now = now_secs();
        cache.entries = file
            .entries
            .into_iter()
            .filter(|(_, entry)| !cache.is_expired(entry, now))
            .collect();
        // Re-anchor the LRU clock in case stored entries are ahead of it.
        cache.clock = cache
            .entries
            .values()
            .map(|e| e.last_used)
            .max()
            .unwrap_or(0)
            .max(cache.clock);
        cache
    }

    fn is_expired(&self, entry: &Entry, now: u64) -> bool {
        self.ttl_secs == 0 || now.saturating_sub(entry.inserted_at) >= self.ttl_secs
    }

    /// Look up `key`, returning `None` if missing or expired. Refreshes the
    /// entry's LRU position on a hit.
    pub fn get<T: DeserializeOwned>(&mut self, key: &str) -> Option<T> {
        let now = now_secs();
        let expired = self
            .entries
            .get(key)
            .is_some_and(|entry| self.is_expired(entry, now));
        if expired {
            self.entries.remove(key);
            return None;
        }
        let value = self.entries.get(key).map(|entry| entry.value.clone())?;
        match serde_json::from_str::<T>(&value) {
            Ok(value) => {
                self.clock += 1;
                if let Some(entry) = self.entries.get_mut(key) {
                    entry.last_used = self.clock;
                }
                Some(value)
            }
            Err(err) => {
                // Corrupt value: drop it so the next call refetches.
                debug!(key, error = %err, "Response cache value failed to parse");
                self.entries.remove(key);
                None
            }
        }
    }

    /// Store `value` under `key`, evicting the least recently used entry if
    /// the cache is full. Persists the cache to disk.
    pub fn put<T: Serialize>(&mut self, key: &str, value: &T) {
        if self.ttl_secs == 0 {
            return;
        }
        let Ok(value) = serde_json::to_string(value) else {
            return;
        };
        self.clock += 1;
        let entry = Entry {
            value,
            inserted_at: now_secs(),
            last_used: self.clock,
        };
        self.entries.insert(key.to_string(), entry);
        while self.entries.len() > MAX_ENTRIES {
            let Some(lru_key) = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(key, _)| key.clone())
            else {
                break;
            };
            self.entries.remove(&lru_key);
        }
        self.save();
    }

    /// Drop every cached response (memory and disk).
    pub fn invalidate(&mut self) {
        self.entries.clear();
        self.clock = 0;
        match cache_path() {
            Some(path) => {
                if let Err(err) = std::fs::remove_file(&path) {
                    if err.kind() != std::io::ErrorKind::NotFound {
                        debug!(error = %err, "Failed to remove API cache file");
                    }
                }
            }
            None => debug!("No cache directory; nothing to remove"),
        }
    }

    fn save(&self) {
        let Some(path) = cache_path() else {
            return;
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let file = CacheFile {
            version: CACHE_VERSION,
            entries: self.entries.clone(),
            clock: self.clock,
        };
        if let Ok(content) = serde_json::to_string(&file) {
            let _ = std::fs::write(path, content);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn memory_cache(ttl_secs: u64) -> ResponseCache {
        ResponseCache {
            entries: HashMap::new(),
            clock: 0,
            ttl_secs,
        }
    }

    #[test]
    fn put_then_get_round_trips() {
        let mut cache = memory_cache(60);
        cache.entries.insert(
            "k".into(),
            Entry {
                value: serde_json::to_string(&vec![1u32, 2, 3]).unwrap(),
                inserted_at: now_secs(),
                last_used: 1,
            },
        );
        let value: Option<Vec<u32>> = cache.get("k");
        assert_eq!(value, Some(vec![1, 2, 3]));
    }

    #[test]
    fn expired_entries_are_dropped() {
        let mut cache = memory_cache(10);
        cache.entries.insert(
            "k".into(),
            Entry {
                value: "1".into(),
                inserted_at: now_secs().saturating_sub(11),
                last_used: 1,
            },
        );
        let value: Option<u32> = cache.get("k");
        assert!(value.is_none());
        assert!(cache.entries.is_empty());
    }

    #[test]
    fn zero_ttl_disables_cache() {
        let cache = memory_cache(0);
        let entry = Entry {
            value: "1".into(),
            inserted_at: now_secs(),
            last_used: 1,
        };
        assert!(cache.is_expired(&entry, now_secs()));
    }

    #[test]
    fn eviction_keeps_most_recently_used() {
        let mut cache = memory_cache(60);
        cache.clock = 2;
        cache.entries.insert(
            "old".into(),
            Entry {
                value: "1".into(),
                inserted_at: now_secs(),
                last_used: 1,
            },
        );
        cache.entries.insert(
            "new".into(),
            Entry {
                value: "2".into(),
                inserted_at: now_secs(),
                last_used: 2,
            },
        );
        // Simulate a read of "old" so it becomes the most recently used.
        let _: Option<u32> = cache.get("old");
        // Evict LRU logic (mirrors `put`) should now pick "new".
        let lru = cache
            .entries
            .iter()
            .min_by_key(|(_, e)| e.last_used)
            .map(|(k, _)| k.clone());
        assert_eq!(lru.as_deref(), Some("new"));
    }
}
