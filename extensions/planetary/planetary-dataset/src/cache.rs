//! Sharded, byte-budgeted LRU cache of decoded tiles (plan 14-05, replacing the 14-01 sixteen-tile
//! FIFO behind one mutex).
//!
//! Tiles are keyed by raw patch id and spread over a fixed number of shards by a multiplicative
//! hash, each shard with its own mutex, so worker threads that read different tiles do not queue
//! on one lock. Each shard evicts its least recently used entries when its share of the byte
//! budget is exceeded (an entry larger than the whole share is still kept alone, so a tile that
//! was just decoded is always returned). Hits and misses are counted for diagnostics.
//!
//! Nothing here affects the values a reader returns: a tile that was evicted is decoded again to
//! the same bytes, so output does not depend on cache state or size.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Number of shards (power of two).
const SHARDS: usize = 16;

/// Default budget of one layer's cache: room for roughly two thousand height tiles.
pub const DEFAULT_CACHE_BYTES: usize = 256 * 1024 * 1024;

struct Entry<T> {
    value: Arc<T>,
    bytes: usize,
    stamp: u64,
}

struct Shard<T> {
    /// Entries in insertion order; a shard holds at most a few hundred tiles, so a linear scan
    /// beats a map (and iteration order never leaks into results).
    map: Vec<(u64, Entry<T>)>,
    bytes: usize,
    clock: u64,
}

/// Cache statistics (monotonic counters).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CacheStats {
    pub hits: u64,
    pub misses: u64,
}

/// A sharded LRU of `Arc<T>` bounded by a byte budget.
pub struct TileCache<T> {
    shards: Vec<Mutex<Shard<T>>>,
    share: usize,
    hits: AtomicU64,
    misses: AtomicU64,
}

impl<T> TileCache<T> {
    /// A cache holding at most about `budget_bytes` of tile data (rounded to the shard count).
    #[must_use]
    pub fn new(budget_bytes: usize) -> Self {
        Self {
            shards: (0..SHARDS)
                .map(|_| {
                    Mutex::new(Shard {
                        map: Vec::new(),
                        bytes: 0,
                        clock: 0,
                    })
                })
                .collect(),
            share: (budget_bytes / SHARDS).max(1),
            hits: AtomicU64::new(0),
            misses: AtomicU64::new(0),
        }
    }

    fn shard(&self, key: u64) -> &Mutex<Shard<T>> {
        let h = key.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 60;
        &self.shards[(h as usize) & (SHARDS - 1)]
    }

    /// The cached tile for `key`, refreshing its recency.
    pub fn get(&self, key: u64) -> Option<Arc<T>> {
        let mut s = self.shard(key).lock().unwrap_or_else(|p| p.into_inner());
        s.clock += 1;
        let clock = s.clock;
        if let Some((_, e)) = s.map.iter_mut().find(|(k, _)| *k == key) {
            e.stamp = clock;
            self.hits.fetch_add(1, Ordering::Relaxed);
            return Some(Arc::clone(&e.value));
        }
        self.misses.fetch_add(1, Ordering::Relaxed);
        None
    }

    /// Inserts a decoded tile of `bytes` bytes and evicts least recently used entries until the
    /// shard is within its share (the new entry is never evicted by its own insertion).
    pub fn insert(&self, key: u64, value: Arc<T>, bytes: usize) {
        let mut s = self.shard(key).lock().unwrap_or_else(|p| p.into_inner());
        s.clock += 1;
        let stamp = s.clock;
        if let Some(at) = s.map.iter().position(|(k, _)| *k == key) {
            let old = s.map.swap_remove(at).1;
            s.bytes -= old.bytes;
        }
        s.map.push((
            key,
            Entry {
                value,
                bytes,
                stamp,
            },
        ));
        s.bytes += bytes;
        while s.bytes > self.share && s.map.len() > 1 {
            let victim = s
                .map
                .iter()
                .enumerate()
                .filter(|(_, (k, _))| *k != key)
                .min_by_key(|(_, (_, e))| e.stamp)
                .map(|(at, _)| at);
            let Some(at) = victim else { break };
            let e = s.map.swap_remove(at).1;
            s.bytes -= e.bytes;
        }
    }

    /// Hit and miss counters.
    pub fn stats(&self) -> CacheStats {
        CacheStats {
            hits: self.hits.load(Ordering::Relaxed),
            misses: self.misses.load(Ordering::Relaxed),
        }
    }

    /// Bytes currently held (sum over shards).
    pub fn bytes(&self) -> usize {
        self.shards
            .iter()
            .map(|s| s.lock().unwrap_or_else(|p| p.into_inner()).bytes)
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evicts_least_recently_used_within_the_budget() {
        // A budget of one entry per shard share: 16 shards * 100 bytes.
        let c: TileCache<u32> = TileCache::new(SHARDS * 100);
        // Keys that land in the same shard: find three by probing.
        let target = c.shard(1) as *const _;
        let same: Vec<u64> = (1u64..10_000)
            .filter(|k| std::ptr::eq(c.shard(*k), target))
            .take(3)
            .collect();
        c.insert(same[0], Arc::new(0), 60);
        c.insert(same[1], Arc::new(1), 60);
        // Over the 100 byte share: the older one is gone, the new one stays.
        assert!(c.get(same[0]).is_none());
        assert_eq!(c.get(same[1]).as_deref(), Some(&1));
        // Touch same[1], insert another: the untouched older one goes first.
        c.insert(same[2], Arc::new(2), 30);
        assert!(c.get(same[1]).is_some());
        assert!(c.get(same[2]).is_some());
        let st = c.stats();
        assert!(st.hits >= 3 && st.misses >= 1);
        assert!(c.bytes() <= 100);
    }

    #[test]
    fn an_oversized_entry_is_kept_alone() {
        let c: TileCache<u32> = TileCache::new(SHARDS);
        c.insert(7, Arc::new(7), 10_000);
        assert_eq!(c.get(7).as_deref(), Some(&7));
    }
}
