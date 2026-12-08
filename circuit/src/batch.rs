//! Batched Merkle openings over a codeword of Fp8.
//!
//! FRI asks for many positions per round — 86 queries × 2 halves = up to 172 — and the naive
//! layout ships one full path per position: at a 2^16 domain that is 1.58 MB. Paths repeat
//! heavily near the root (172 leaves cannot have more than 256 distinct ancestors above level
//! 8), so deduplicating them is worth ~40% of the proof. This module is the deduplicated form.
//!
//!   * `positions` and `values` are parallel, sorted and distinct;
//!   * `siblings` carries only the nodes the verifier cannot compute itself, keyed by
//!     `(level, index)` and sorted, so the encoding is canonical: an extra, duplicate or
//!     missing node is rejected rather than quietly ignored;
//!   * verification rebuilds level by level, preferring nodes it can compute itself and falling
//!     back to a provided sibling only when the sibling is not opened in this batch.
//!
//! Leaf and node tags are the FRI ones (`0x20`, `0x21`), so a tree here and a tree built by
//! `fri::Commitment` produce the same root for the same values — pinned by
//! `root_matches_the_fri_commitment`. Two implementations disagreeing on a tag is the kind of
//! bug that makes one side's proof unverifiable by the other, and it would never show up in a
//! test that checks each side only against itself.

use std::collections::{BTreeMap, BTreeSet};

use crate::blake2b512::{hash_tagged, OUT_LEN};
use crate::fp8::Fp8;
use crate::fri::{TAG_FRI_LEAF, TAG_FRI_NODE};

/// A node the verifier could not compute on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Sibling {
    pub level: u32,
    pub index: u32,
    pub hash: [u8; OUT_LEN],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BatchError {
    EmptyTree,
    NotPowerOfTwo,
    PositionOutOfRange,
    PositionsNotSorted,
    ValueCountMismatch,
    EmptyOpening,
    DuplicateSibling,
    MissingSibling,
    ExtraSibling,
    RootMismatch,
}

fn leaf_hash(v: &Fp8) -> [u8; OUT_LEN] {
    hash_tagged(TAG_FRI_LEAF, &v.to_bytes())
}

fn parent_hash(a: &[u8; OUT_LEN], b: &[u8; OUT_LEN]) -> [u8; OUT_LEN] {
    let mut buf = [0u8; OUT_LEN * 2];
    buf[..OUT_LEN].copy_from_slice(a);
    buf[OUT_LEN..].copy_from_slice(b);
    hash_tagged(TAG_FRI_NODE, &buf)
}

/// Merkle tree over Fp8 values, retained in full by the prover.
#[derive(Clone, Debug)]
pub struct Tree {
    values: Vec<Fp8>,
    layers: Vec<Vec<[u8; OUT_LEN]>>,
}

impl Tree {
    pub fn build(values: &[Fp8]) -> Result<Self, BatchError> {
        if values.is_empty() {
            return Err(BatchError::EmptyTree);
        }
        if !values.len().is_power_of_two() {
            return Err(BatchError::NotPowerOfTwo);
        }
        let mut layers = vec![values.iter().map(leaf_hash).collect::<Vec<_>>()];
        while layers.last().unwrap().len() > 1 {
            let cur = layers.last().unwrap().clone();
            let mut next = Vec::with_capacity(cur.len() / 2);
            for pair in cur.chunks_exact(2) {
                next.push(parent_hash(&pair[0], &pair[1]));
            }
            layers.push(next);
        }
        Ok(Self { values: values.to_vec(), layers })
    }

    pub fn root(&self) -> [u8; OUT_LEN] {
        self.layers.last().unwrap()[0]
    }

    pub fn len(&self) -> usize {
        self.values.len()
    }

    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    pub fn depth(&self) -> usize {
        self.layers.len() - 1
    }

    /// Deduplicated opening of `positions`. Duplicates are collapsed, order does not matter.
    pub fn open(&self, positions: &[usize]) -> Result<BatchOpening, BatchError> {
        if positions.is_empty() {
            return Err(BatchError::EmptyOpening);
        }
        let mut positions = positions.to_vec();
        positions.sort_unstable();
        positions.dedup();
        if *positions.last().unwrap() >= self.len() {
            return Err(BatchError::PositionOutOfRange);
        }

        let mut siblings: Vec<Sibling> = Vec::new();
        let mut known: BTreeSet<usize> = positions.iter().copied().collect();
        for level in 0..self.depth() {
            let mut needed: BTreeSet<usize> = BTreeSet::new();
            for &idx in &known {
                let sib = idx ^ 1;
                if !known.contains(&sib) {
                    needed.insert(sib);
                }
            }
            for &idx in &needed {
                siblings.push(Sibling {
                    level: level as u32,
                    index: idx as u32,
                    hash: self.layers[level][idx],
                });
            }
            let mut next: BTreeSet<usize> = BTreeSet::new();
            for &idx in known.iter().chain(needed.iter()) {
                next.insert(idx / 2);
            }
            known = next;
        }
        siblings.sort();

        Ok(BatchOpening {
            values: positions.iter().map(|&p| self.values[p]).collect(),
            positions,
            siblings,
        })
    }
}

/// What goes over the wire: positions, their values, and the deduplicated sibling nodes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatchOpening {
    pub positions: Vec<usize>,
    pub values: Vec<Fp8>,
    pub siblings: Vec<Sibling>,
}

impl BatchOpening {
    /// Wire size: 8 B per position, 64 B per value, 64 B per sibling hash. The `level` and
    /// `index` of each sibling are *not* transmitted — the verifier recomputes the exact set it
    /// needs from `positions`, which is also why an extra node cannot be smuggled in.
    pub fn size_bytes(&self) -> usize {
        8 + 8 * self.positions.len() + 64 * self.values.len() + 64 * self.siblings.len()
    }

    pub fn verify(&self, root: &[u8; OUT_LEN], len: usize) -> Result<(), BatchError> {
        if len == 0 || !len.is_power_of_two() {
            return Err(BatchError::NotPowerOfTwo);
        }
        if self.positions.is_empty() {
            return Err(BatchError::EmptyOpening);
        }
        if self.values.len() != self.positions.len() {
            return Err(BatchError::ValueCountMismatch);
        }
        if self.positions.windows(2).any(|w| w[0] >= w[1]) {
            return Err(BatchError::PositionsNotSorted);
        }
        if *self.positions.last().unwrap() >= len {
            return Err(BatchError::PositionOutOfRange);
        }
        for w in self.siblings.windows(2) {
            if (w[0].level, w[0].index) >= (w[1].level, w[1].index) {
                return Err(BatchError::DuplicateSibling);
            }
        }

        let depth = len.trailing_zeros() as usize;
        let provided: BTreeMap<(u32, u32), [u8; OUT_LEN]> = self
            .siblings
            .iter()
            .map(|s| ((s.level, s.index), s.hash))
            .collect();
        let mut used: BTreeSet<(u32, u32)> = BTreeSet::new();

        let mut known: BTreeMap<usize, [u8; OUT_LEN]> = self
            .positions
            .iter()
            .zip(self.values.iter())
            .map(|(p, v)| (*p, leaf_hash(v)))
            .collect();

        for level in 0..depth {
            let mut needed: BTreeSet<usize> = BTreeSet::new();
            for &idx in known.keys() {
                if !known.contains_key(&(idx ^ 1)) {
                    needed.insert(idx ^ 1);
                }
            }
            let mut all = known.clone();
            for &idx in &needed {
                let key = (level as u32, idx as u32);
                let h = provided.get(&key).ok_or(BatchError::MissingSibling)?;
                used.insert(key);
                all.insert(idx, *h);
            }
            let mut parents: BTreeMap<usize, [Option<[u8; OUT_LEN]>; 2]> = BTreeMap::new();
            for (&idx, h) in &all {
                let slot = parents.entry(idx / 2).or_insert([None, None]);
                slot[idx & 1] = Some(*h);
            }
            known = parents
                .into_iter()
                .map(|(p, pair)| {
                    // The tree is full, so both children are always present by construction:
                    // `needed` supplies every sibling that was not opened.
                    let (l, r) = match pair {
                        [Some(l), Some(r)] => (l, r),
                        _ => unreachable!("open() supplies every missing sibling"),
                    };
                    (p, parent_hash(&l, &r))
                })
                .collect();
        }

        if used.len() != provided.len() {
            return Err(BatchError::ExtraSibling);
        }
        if known.len() != 1 {
            return Err(BatchError::MissingSibling);
        }
        match known.get(&0) {
            Some(h) if h == root => Ok(()),
            _ => Err(BatchError::RootMismatch),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::field::P;
    use crate::fri::Commitment;

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.0 = x;
            x
        }
        fn fp8(&mut self) -> Fp8 {
            Fp8::from_fp4(crate::fp8::Fp4 {
                c0: crate::field::Fp2::new(self.next() % P, self.next() % P),
                c1: crate::field::Fp2::new(self.next() % P, self.next() % P),
            })
        }
    }

    fn tree(n: usize, seed: u64) -> (Tree, Vec<Fp8>) {
        let mut rng = Rng(seed);
        let values: Vec<Fp8> = (0..n).map(|_| rng.fp8()).collect();
        (Tree::build(&values).unwrap(), values)
    }

    #[test]
    fn root_matches_the_fri_commitment() {
        let (t, values) = tree(64, 0x0102_0304_0506_0708);
        let c = Commitment::build(&values).unwrap();
        assert_eq!(t.root(), c.root, "the two Merkle implementations must agree");
        assert_eq!(t.depth(), 6);
    }

    #[test]
    fn every_single_position_opens() {
        let (t, _) = tree(32, 0x1111_2222_3333_4444);
        for i in 0..32 {
            let o = t.open(&[i]).unwrap();
            assert_eq!(o.verify(&t.root(), 32), Ok(()), "position {i}");
        }
    }

    #[test]
    fn batched_openings_verify() {
        let (t, _) = tree(256, 0x5555_6666_7777_8888);
        for set in [
            vec![0usize, 1, 2, 3],
            vec![0, 255],
            vec![7, 8, 15, 16, 100],
            (0..256).collect::<Vec<_>>(),
        ] {
            let o = t.open(&set).unwrap();
            assert_eq!(o.verify(&t.root(), 256), Ok(()), "set of {} positions", set.len());
        }
    }

    #[test]
    fn duplicates_collapse_and_order_does_not_matter() {
        let (t, _) = tree(64, 0x9999_aaaa_bbbb_cccc);
        let a = t.open(&[5, 5, 40, 5]).unwrap();
        let b = t.open(&[40, 5]).unwrap();
        assert_eq!(a, b);
        assert_eq!(a.positions, vec![5, 40]);
    }

    #[test]
    fn dedupe_beats_one_path_per_position() {
        let (t, _) = tree(65536, 0xdead_beef_1234_5678);
        let positions: Vec<usize> = (0..172).map(|i| i * 379 % 65536).collect();
        let o = t.open(&positions).unwrap();
        let naive = 172 * t.depth();
        assert_eq!(o.verify(&t.root(), 65536), Ok(()));
        println!(
            "172 positions at depth 16: {} siblings instead of {}, {} B",
            o.siblings.len(),
            naive,
            o.size_bytes()
        );
        assert!(
            o.siblings.len() < naive * 4 / 5,
            "dedupe saved nothing: {} vs {naive}",
            o.siblings.len()
        );
    }

    #[test]
    fn tampering_is_rejected() {
        let (t, _) = tree(64, 0xabcd_ef01_2345_6789);
        let root = t.root();
        let good = t.open(&[3, 20, 61]).unwrap();
        assert_eq!(good.verify(&root, 64), Ok(()));

        // A changed value.
        let mut bad = good.clone();
        bad.values[1] = bad.values[1].add(Fp8::ONE);
        assert_eq!(bad.verify(&root, 64), Err(BatchError::RootMismatch));

        // A changed sibling hash.
        let mut bad = good.clone();
        bad.siblings[0].hash[0] ^= 1;
        assert_eq!(bad.verify(&root, 64), Err(BatchError::RootMismatch));

        // A dropped sibling.
        let mut bad = good.clone();
        bad.siblings.remove(0);
        assert_eq!(bad.verify(&root, 64), Err(BatchError::MissingSibling));

        // An extra sibling that the open set does not need.
        let mut bad = good.clone();
        bad.siblings.push(Sibling { level: 0, index: 0, hash: [0u8; OUT_LEN] });
        assert_eq!(bad.verify(&root, 64), Err(BatchError::DuplicateSibling));

        // Unsorted positions.
        let mut bad = good.clone();
        bad.positions.swap(0, 1);
        assert_eq!(bad.verify(&root, 64), Err(BatchError::PositionsNotSorted));

        // Position outside the tree.
        let mut bad = good.clone();
        bad.positions[2] = 64;
        assert_eq!(bad.verify(&root, 64), Err(BatchError::PositionOutOfRange));

        // A different root.
        let other = tree(64, 0x0f0f_0f0f_0f0f_0f0f).0;
        assert_eq!(good.verify(&other.root(), 64), Err(BatchError::RootMismatch));

        // Wrong length: 32 is a legal size but position 61 falls outside it, and 48 is not a
        // power of two at all. Neither may be silently accepted.
        assert_eq!(good.verify(&root, 32), Err(BatchError::PositionOutOfRange));
        assert_eq!(good.verify(&root, 48), Err(BatchError::NotPowerOfTwo));
        assert_eq!(good.verify(&root, 0), Err(BatchError::NotPowerOfTwo));
    }

    #[test]
    fn extra_sibling_after_the_cut_is_rejected() {
        // A sibling that is genuinely part of the tree but not needed by this opening must be
        // rejected too, otherwise the encoding is malleable and the size claim is meaningless.
        let (t, _) = tree(64, 0x1357_9bdf_2468_ace0);
        let mut o = t.open(&[0, 1]).unwrap();
        let unused = Sibling { level: 0, index: 63, hash: [7u8; OUT_LEN] };
        o.siblings.push(unused);
        o.siblings.sort();
        assert_eq!(o.verify(&t.root(), 64), Err(BatchError::ExtraSibling));
    }

    #[test]
    fn single_leaf_tree_has_depth_zero() {
        let mut rng = Rng(0x2468_ace0_1357_9bdf);
        let values = vec![rng.fp8()];
        let t = Tree::build(&values).unwrap();
        assert_eq!(t.depth(), 0);
        let o = t.open(&[0]).unwrap();
        assert!(o.siblings.is_empty());
        assert_eq!(o.verify(&t.root(), 1), Ok(()));
        assert_eq!(Tree::build(&[]).err(), Some(BatchError::EmptyTree));
        assert_eq!(Tree::build(&values[..0]).err(), Some(BatchError::EmptyTree));
    }
}
