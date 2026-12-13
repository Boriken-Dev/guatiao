// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The keys one map has held so far, so a repeat is refused where it is read.

#![forbid(unsafe_code)]

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use core::hash::BuildHasher;

use guatiao::Wipe;
use std::hash::RandomState;

/// What a map holding one key twice is refused with. The key is not quoted:
/// it can name a secret.
pub(crate) const REPEATED_KEY: &str = "a key repeated in its map";

/// How many keys, and how many bytes of them, a map holds before its keys
/// move to the heap.
const SMALL_KEYS: usize = 16;
const SMALL_BYTES: usize = 128;

/// The keys of one map. A small map keeps them in place, so reading one
/// allocates nothing; a large one copies them into a single buffer under
/// an index.
pub(crate) struct Seen {
    /// Overwrite the keys when this goes: they can name a secret.
    wipe: bool,
    bytes: [u8; SMALL_BYTES],
    /// Where each key ends in `bytes`.
    ends: [u8; SMALL_KEYS],
    count: u8,
    big: Option<Box<Big>>,
}

impl Seen {
    pub(crate) fn new(wipe: bool) -> Seen {
        Seen {
            wipe,
            bytes: [0; SMALL_BYTES],
            ends: [0; SMALL_KEYS],
            count: 0,
            big: None,
        }
    }

    /// Records `key`; `false` when this map already held it.
    pub(crate) fn insert(&mut self, key: &str) -> bool {
        if let Some(big) = &mut self.big {
            return big.insert(key);
        }
        let count = usize::from(self.count);
        let mut start = 0;
        for &end in &self.ends[..count] {
            let end = usize::from(end);
            if &self.bytes[start..end] == key.as_bytes() {
                return false;
            }
            start = end;
        }
        if count < SMALL_KEYS && start + key.len() <= SMALL_BYTES {
            let end = start + key.len();
            self.bytes[start..end].copy_from_slice(key.as_bytes());
            // `end` is at most SMALL_BYTES, which a u8 holds.
            self.ends[count] = end as u8;
            self.count += 1;
            return true;
        }
        let mut big = Box::new(Big::default());
        big.wipe = self.wipe;
        let mut start = 0;
        for &end in &self.ends[..count] {
            let end = usize::from(end);
            big.push(&String::from_utf8_lossy(&self.bytes[start..end]), 0);
            start = end;
        }
        let fresh = big.insert(key);
        big.index();
        self.big = Some(big);
        fresh
    }
}

impl Drop for Seen {
    fn drop(&mut self) {
        if !self.wipe {
            return;
        }
        for byte in &mut self.bytes {
            Wipe::wipe(byte);
        }
        self.ends.fill(0);
        // `Big` wipes its own keys.
    }
}

impl Drop for Big {
    fn drop(&mut self) {
        if self.wipe {
            Wipe::wipe(&mut self.text);
        }
    }
}

/// The keys of a map past a handful, all in one buffer so a map costs a
/// few allocations however many keys it has, not one per key.
#[derive(Default)]
struct Big {
    wipe: bool,
    text: String,
    /// Where each key ends in `text`.
    ends: Vec<usize>,
    /// Each key's hash, once the index exists.
    hashes: Vec<u64>,
    /// An open-addressed index over `ends`, a power of two long; a slot holds
    /// a key's position plus one.
    slots: Vec<u32>,
    /// Seeds the index's hash, so a document cannot be built to collide.
    seed: u64,
}

impl Big {
    fn key(&self, at: usize) -> &str {
        let start = if at == 0 { 0 } else { self.ends[at - 1] };
        &self.text[start..self.ends[at]]
    }

    fn hash(&self, key: &str) -> u64 {
        let bytes = key.as_bytes();
        let mut h = self.seed ^ bytes.len() as u64;
        for chunk in bytes.chunks(8) {
            let mut word = [0u8; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            h = (h ^ u64::from_le_bytes(word)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
            h ^= h >> 32;
        }
        h
    }

    fn push(&mut self, key: &str, hash: u64) {
        if self.wipe && self.text.capacity() - self.text.len() < key.len() {
            // Grown by hand, so the block left behind is overwritten
            // rather than freed with the keys in it.
            let room = (self.text.len() + key.len()).max(self.text.capacity() * 2);
            let mut grown = String::with_capacity(room);
            grown.push_str(&self.text);
            let mut old = core::mem::replace(&mut self.text, grown);
            Wipe::wipe(&mut old);
        }
        self.text.push_str(key);
        self.ends.push(self.text.len());
        self.hashes.push(hash);
    }

    /// Records `key`; `false` when this map already held it.
    fn insert(&mut self, key: &str) -> bool {
        if self.slots.is_empty() {
            if (0..self.ends.len()).any(|at| self.key(at) == key) {
                return false;
            }
            self.push(key, 0);
            return true;
        }
        let hash = self.hash(key);
        let mask = self.slots.len() - 1;
        let mut at = hash as usize & mask;
        while self.slots[at] != 0 {
            let n = self.slots[at] as usize - 1;
            if self.hashes[n] == hash && self.key(n) == key {
                return false;
            }
            at = (at + 1) & mask;
        }
        self.push(key, hash);
        self.slots[at] = self.ends.len() as u32;
        // Past half full, the index is rebuilt twice as long.
        if self.ends.len() * 2 > self.slots.len() {
            self.slots = alloc::vec![0; self.slots.len() * 2];
            self.fill();
        }
        true
    }

    /// Starts the index, once the keys outnumber what a scan serves.
    fn index(&mut self) {
        self.seed = RandomState::new().hash_one(0u8);
        self.hashes = (0..self.ends.len())
            .map(|n| self.hash(self.key(n)))
            .collect();
        self.slots = alloc::vec![0; (self.ends.len() * 4).next_power_of_two()];
        self.fill();
    }

    /// Places every key in `slots`.
    fn fill(&mut self) {
        let mask = self.slots.len() - 1;
        for (n, &hash) in self.hashes.iter().enumerate() {
            let mut at = hash as usize & mask;
            while self.slots[at] != 0 {
                at = (at + 1) & mask;
            }
            self.slots[at] = n as u32 + 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Seen;

    #[test]
    fn a_repeat_is_found_in_a_small_map_and_in_a_large_one() {
        let mut seen = Seen::new(false);
        for i in 0..1000 {
            assert!(seen.insert(&alloc::format!("k{i}")), "k{i}");
        }
        for i in 0..1000 {
            assert!(!seen.insert(&alloc::format!("k{i}")), "k{i}");
        }
        assert!(seen.insert("other"));
        assert!(seen.insert(""));
        assert!(!seen.insert(""));
    }

    #[test]
    fn a_map_of_long_keys_leaves_the_small_form_by_bytes() {
        let mut seen = Seen::new(false);
        let long = "x".repeat(100);
        assert!(seen.insert(&long));
        assert!(seen.insert(&alloc::format!("{long}y")));
        assert!(!seen.insert(&long));
        assert!(!seen.insert(&alloc::format!("{long}y")));
    }

    #[test]
    fn keys_that_share_a_prefix_are_different_keys() {
        let mut seen = Seen::new(false);
        for key in ["a", "ab", "abc", "b", "ba"] {
            assert!(seen.insert(key), "{key}");
        }
        assert!(!seen.insert("ab"));
    }
}
