//! Slot residency bookkeeping for GPU-resident tiles (ADR-0044): which key lives in which slot,
//! least-recently-used eviction, a byte budget and a per-frame upload cap. Pure CPU code with no
//! GPU types and no notion of what a slot holds; the wgpu backend maps a [`SlotId`] to a range of
//! one of several buffers (or a layer of one of several texture arrays).
//!
//! Invariants (property-tested): resident slots times `slot_bytes` never exceed the budget, two
//! keys never share a slot, a pinned key (a slot the renderer still references) is never
//! evicted, and a slot handed out in the current frame is never reused in the same frame.

use std::collections::HashMap;
use std::hash::Hash;

/// Sizing of a [`SlotTable`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotConfig {
    /// Bytes of one slot.
    pub slot_bytes: u64,
    /// Most bytes that may be resident. The slot count is `byte_budget / slot_bytes`.
    pub byte_budget: u64,
    /// Slots of one array: the device limit of array layers or of a storage binding divided by
    /// the slot size. A budget past this spans several arrays.
    pub max_slots_per_array: u32,
    /// New slots that may be filled per frame (a request for a resident key is free).
    pub uploads_per_frame: u32,
}

/// Where a slot lives: array number and index inside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SlotId {
    /// Array (buffer or texture) holding the slot.
    pub array: u32,
    /// Slot inside the array.
    pub index: u32,
}

/// Why a slot was not handed out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotDenied {
    /// The budget has no free slot and every resident one is pinned or in use this frame.
    NoFreeSlot,
    /// The per-frame upload cap is used up.
    UploadCap,
}

/// A granted slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Granted<K> {
    /// The slot.
    pub slot: SlotId,
    /// True when the slot must be filled (a new key); false when the key was already resident.
    pub fresh: bool,
    /// The key that lost this slot, when one was evicted.
    pub evicted: Option<K>,
}

struct Entry {
    slot: u32,
    last_used: u64,
    pins: u32,
}

/// Key to slot map with LRU eviction.
pub struct SlotTable<K> {
    cfg: SlotConfig,
    capacity: u32,
    map: HashMap<K, Entry>,
    free: Vec<u32>,
    next_unused: u32,
    frame: u64,
    clock: u64,
    uploads: u32,
    evictions: u64,
}

impl<K: Hash + Eq + Clone> SlotTable<K> {
    /// A table sized by `cfg`.
    ///
    /// # Errors
    /// Fails when a slot or an array has size zero.
    pub fn new(cfg: SlotConfig) -> Result<Self, &'static str> {
        if cfg.slot_bytes == 0 || cfg.max_slots_per_array == 0 {
            return Err("slot size and slots per array must be non-zero");
        }
        let capacity = u32::try_from(cfg.byte_budget / cfg.slot_bytes).unwrap_or(u32::MAX);
        Ok(Self {
            cfg,
            capacity,
            map: HashMap::new(),
            free: Vec::new(),
            next_unused: 0,
            frame: 1,
            clock: 0,
            uploads: 0,
            evictions: 0,
        })
    }

    /// Starts a frame: resets the upload counter and allows reuse of last frame's slots.
    pub fn begin_frame(&mut self) {
        self.frame += 1;
        self.uploads = 0;
    }

    /// Total slots the budget allows.
    #[must_use]
    pub fn capacity(&self) -> u32 {
        self.capacity
    }

    /// Slots the array `array` needs at most (the last array may be partial); 0 past the end.
    #[must_use]
    pub fn slots_in_array(&self, array: u32) -> u32 {
        let per = self.cfg.max_slots_per_array;
        self.capacity
            .saturating_sub(array.saturating_mul(per))
            .min(per)
    }

    /// Arrays the budget spans.
    #[must_use]
    pub fn array_count(&self) -> u32 {
        self.capacity.div_ceil(self.cfg.max_slots_per_array)
    }

    /// Resident keys.
    #[must_use]
    pub fn len(&self) -> usize {
        self.map.len()
    }

    /// No key is resident.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// Bytes held by resident slots; never above the budget.
    #[must_use]
    pub fn resident_bytes(&self) -> u64 {
        self.map.len() as u64 * self.cfg.slot_bytes
    }

    /// Slots evicted so far.
    #[must_use]
    pub fn evictions(&self) -> u64 {
        self.evictions
    }

    fn id(&self, slot: u32) -> SlotId {
        SlotId {
            array: slot / self.cfg.max_slots_per_array,
            index: slot % self.cfg.max_slots_per_array,
        }
    }

    /// The slot of a resident key, marking it used (no upload counted).
    pub fn get(&mut self, key: &K) -> Option<SlotId> {
        self.clock += 1;
        let (frame, clock) = (self.frame, self.clock);
        let e = self.map.get_mut(key)?;
        e.last_used = frame << 32 | clock & 0xffff_ffff;
        let slot = e.slot;
        Some(self.id(slot))
    }

    /// Slot of `key`: the resident one, or a new one (free, else the least recently used
    /// unpinned slot not handed out this frame).
    ///
    /// # Errors
    /// [`SlotDenied::UploadCap`] when a new slot is needed past the frame cap,
    /// [`SlotDenied::NoFreeSlot`] when nothing can be evicted.
    pub fn acquire(&mut self, key: &K) -> Result<Granted<K>, SlotDenied> {
        if let Some(slot) = self.get(key) {
            return Ok(Granted {
                slot,
                fresh: false,
                evicted: None,
            });
        }
        if self.uploads >= self.cfg.uploads_per_frame {
            return Err(SlotDenied::UploadCap);
        }
        let mut evicted = None;
        let slot = if let Some(s) = self.free.pop() {
            s
        } else if self.next_unused < self.capacity {
            self.next_unused += 1;
            self.next_unused - 1
        } else {
            // shortcut: linear scan for the LRU entry, fine for hundreds of slots; use an
            // intrusive list if residency ever holds tens of thousands.
            let frame = self.frame;
            let victim = self
                .map
                .iter()
                .filter(|(_, e)| e.pins == 0 && e.last_used >> 32 != frame)
                .min_by_key(|(_, e)| e.last_used)
                .map(|(k, _)| k.clone())
                .ok_or(SlotDenied::NoFreeSlot)?;
            let e = self.map.remove(&victim).ok_or(SlotDenied::NoFreeSlot)?;
            self.evictions += 1;
            evicted = Some(victim);
            e.slot
        };
        self.uploads += 1;
        self.clock += 1;
        self.map.insert(
            key.clone(),
            Entry {
                slot,
                last_used: self.frame << 32 | self.clock & 0xffff_ffff,
                pins: 0,
            },
        );
        Ok(Granted {
            slot: self.id(slot),
            fresh: true,
            evicted,
        })
    }

    /// Marks `key` referenced: its slot is not evicted until [`SlotTable::unpin`]. Counted.
    pub fn pin(&mut self, key: &K) -> bool {
        self.map.get_mut(key).map(|e| e.pins += 1).is_some()
    }

    /// Drops one reference taken by [`SlotTable::pin`].
    pub fn unpin(&mut self, key: &K) {
        if let Some(e) = self.map.get_mut(key) {
            e.pins = e.pins.saturating_sub(1);
        }
    }

    /// Frees the slot of `key` at once (the content is no longer wanted). Ignored when pinned.
    pub fn release(&mut self, key: &K) -> bool {
        if self.map.get(key).is_some_and(|e| e.pins == 0)
            && let Some(e) = self.map.remove(key)
        {
            self.free.push(e.slot);
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(budget_slots: u64, per_array: u32, uploads: u32) -> SlotConfig {
        SlotConfig {
            slot_bytes: 100,
            byte_budget: budget_slots * 100 + 99,
            max_slots_per_array: per_array,
            uploads_per_frame: uploads,
        }
    }

    #[test]
    fn evicts_the_least_recently_used_and_keeps_the_budget() {
        let mut t = SlotTable::<u32>::new(cfg(3, 256, 99)).unwrap();
        assert_eq!(t.capacity(), 3);
        for k in 0..3 {
            t.begin_frame();
            assert!(t.acquire(&k).unwrap().fresh);
        }
        t.begin_frame();
        assert!(t.get(&0).is_some()); // 1 is now the oldest
        let g = t.acquire(&9).unwrap();
        assert_eq!(g.evicted, Some(1));
        assert_eq!(t.resident_bytes(), 300);
        assert!(t.get(&1).is_none());
    }

    #[test]
    fn pinned_and_this_frame_slots_are_never_taken() {
        let mut t = SlotTable::<u32>::new(cfg(2, 256, 99)).unwrap();
        t.begin_frame();
        t.acquire(&0).unwrap();
        t.acquire(&1).unwrap();
        // Both were handed out this frame: nothing may be evicted.
        assert_eq!(t.acquire(&2), Err(SlotDenied::NoFreeSlot));
        t.begin_frame();
        assert!(t.pin(&0));
        assert!(t.pin(&1));
        assert_eq!(t.acquire(&2), Err(SlotDenied::NoFreeSlot));
        t.unpin(&1);
        assert_eq!(t.acquire(&2).unwrap().evicted, Some(1));
    }

    #[test]
    fn the_upload_cap_counts_new_slots_only() {
        let mut t = SlotTable::<u32>::new(cfg(8, 256, 2)).unwrap();
        t.begin_frame();
        t.acquire(&0).unwrap();
        t.acquire(&1).unwrap();
        assert_eq!(t.acquire(&2), Err(SlotDenied::UploadCap));
        assert!(!t.acquire(&0).unwrap().fresh);
        t.begin_frame();
        assert!(t.acquire(&2).is_ok());
    }

    #[test]
    fn a_budget_past_the_array_limit_spans_several_arrays() {
        let mut t = SlotTable::<u32>::new(cfg(600, 256, 1000)).unwrap();
        assert_eq!((t.array_count(), t.slots_in_array(0)), (3, 256));
        assert_eq!((t.slots_in_array(2), t.slots_in_array(3)), (88, 0));
        t.begin_frame();
        let mut seen = std::collections::HashSet::new();
        for k in 0..600 {
            let s = t.acquire(&k).unwrap().slot;
            assert!(s.index < t.slots_in_array(s.array));
            assert!(seen.insert(s));
        }
        assert_eq!(seen.iter().map(|s| s.array).max(), Some(2));
        t.begin_frame();
        assert!(t.acquire(&600).unwrap().evicted.is_some());
    }

    #[test]
    fn invalid_configs_are_refused() {
        assert!(
            SlotTable::<u32>::new(SlotConfig {
                slot_bytes: 0,
                ..cfg(1, 1, 1)
            })
            .is_err()
        );
        assert!(SlotTable::<u32>::new(cfg(1, 0, 1)).is_err());
    }

    /// Property test: random request, pin, unpin, release and frame sequences keep every
    /// invariant against a straightforward model.
    #[test]
    fn random_sequences_keep_the_invariants() {
        let mut s = 0x29_0002u64;
        let mut next = move || {
            s = s
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (s >> 33) as u32
        };
        for case in 0..40 {
            let slots = 1 + next() % 12;
            let mut t =
                SlotTable::<u32>::new(cfg(u64::from(slots), 1 + next() % 5, 1 + next() % 6))
                    .unwrap();
            let mut pinned: HashMap<u32, u32> = HashMap::new();
            let mut at: HashMap<u32, SlotId> = HashMap::new();
            for _ in 0..400 {
                match next() % 6 {
                    0 => t.begin_frame(),
                    1 => {
                        let k = next() % 20;
                        if t.pin(&k) {
                            *pinned.entry(k).or_default() += 1;
                        }
                    }
                    2 => {
                        let k = next() % 20;
                        if pinned.get(&k).is_some_and(|&n| n > 0) {
                            t.unpin(&k);
                            *pinned.get_mut(&k).unwrap() -= 1;
                        }
                    }
                    3 => {
                        let k = next() % 20;
                        if t.release(&k) {
                            assert_eq!(pinned.get(&k).copied().unwrap_or(0), 0, "case {case}");
                            at.remove(&k);
                        }
                    }
                    _ => {
                        let k = next() % 20;
                        if let Ok(g) = t.acquire(&k) {
                            if let Some(e) = g.evicted {
                                assert_eq!(pinned.get(&e).copied().unwrap_or(0), 0, "case {case}");
                                at.remove(&e);
                            }
                            if g.fresh {
                                assert!(!at.contains_key(&k));
                            }
                            at.insert(k, g.slot);
                        }
                    }
                }
                assert!(t.resident_bytes() <= u64::from(slots) * 100 + 99);
                let mut used = std::collections::HashSet::new();
                for (k, slot) in &at {
                    assert!(used.insert(*slot), "case {case}: slot shared");
                    assert!(slot.index < t.slots_in_array(slot.array));
                    assert_eq!(t.get(k), Some(*slot), "case {case}: slot moved");
                }
                assert_eq!(at.len(), t.len());
            }
        }
    }
}
