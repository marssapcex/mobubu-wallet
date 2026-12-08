//! Append-only binary Merkle tree over BLAKE2b-512, depth 32 (2^32 leaves).
//!
//! Hash-based, so it survives Shor untouched; the only quantum effect is Grover on
//! preimages, and a 512-bit node leaves 256 bits of that.
//!
//! Domain separation is mandatory here: `0x00` for leaves, `0x01` for internal nodes,
//! `0x02` for the empty subtree at a given level. Without it a leaf hash could be
//! replayed as an internal node (the classic second-preimage trick).
//!
//! The tree stores the frontier (one pending node per level) and nothing else; roots are
//! recomputed only when asked. That is the shape the Solidity tree already uses, so the
//! same insert/fold semantics carry over.

use crate::blake2b512::{hash_tagged, OUT_LEN};

pub const DEPTH: usize = 32;
/// 2^32 leaves, as u64 so the bound is expressible on both 32- and 64-bit targets.
pub const CAPACITY: u64 = 1u64 << DEPTH;

pub type Digest = [u8; OUT_LEN];

const TAG_LEAF: u8 = 0x00;
const TAG_NODE: u8 = 0x01;
const TAG_EMPTY: u8 = 0x02;

#[derive(Clone)]
pub struct MerkleTree {
    frontier: [Digest; DEPTH],
    /// Empty subtree roots, computed once: empty[0] is the empty leaf.
    empty: [Digest; DEPTH + 1],
    leaves: Vec<Digest>,
}

impl Default for MerkleTree {
    fn default() -> Self {
        Self::new()
    }
}

impl MerkleTree {
    pub fn new() -> Self {
        let mut empty = [[0u8; OUT_LEN]; DEPTH + 1];
        empty[0] = hash_tagged(TAG_EMPTY, &[0u8; 1]);
        for level in 0..DEPTH {
            let mut buf = [0u8; OUT_LEN * 2];
            buf[..OUT_LEN].copy_from_slice(&empty[level]);
            buf[OUT_LEN..].copy_from_slice(&empty[level]);
            empty[level + 1] = hash_tagged(TAG_NODE, &buf);
        }
        Self { frontier: empty[..DEPTH].try_into().unwrap(), empty, leaves: Vec::new() }
    }

    pub fn len(&self) -> usize {
        self.leaves.len()
    }

    pub fn is_empty(&self) -> bool {
        self.leaves.is_empty()
    }

    pub fn leaf(&self, index: usize) -> Option<Digest> {
        self.leaves.get(index).copied()
    }

    /// Append one leaf and carry it up the rightmost path.
    pub fn push(&mut self, data: &[u8]) -> usize {
        let index = self.leaves.len();
        // u64, not usize: on wasm32 `usize` is 32 bits and the shift would overflow.
        assert!((index as u64) < CAPACITY, "tree full");
        let leaf = hash_tagged(TAG_LEAF, data);
        self.leaves.push(leaf);

        let mut node = leaf;
        let mut path = index;
        let mut level = 0;
        while path & 1 == 1 {
            let mut buf = [0u8; OUT_LEN * 2];
            buf[..OUT_LEN].copy_from_slice(&self.frontier[level]);
            buf[OUT_LEN..].copy_from_slice(&node);
            node = hash_tagged(TAG_NODE, &buf);
            path >>= 1;
            level += 1;
        }
        self.frontier[level] = node;
        index
    }

    /// Current root. Folds the frontier with the empty subtrees on the right.
    pub fn root(&self) -> Digest {
        let count = self.leaves.len();
        // Start from the empty leaf, not from zero bytes: here the empty leaf is a hash
        // output (tagged), unlike the Solidity tree where z[0] = 0 by construction.
        let mut node = self.empty[0];
        let mut p = count;
        for level in 0..DEPTH {
            let mut buf = [0u8; OUT_LEN * 2];
            if p & 1 == 1 {
                buf[..OUT_LEN].copy_from_slice(&self.frontier[level]);
                buf[OUT_LEN..].copy_from_slice(&node);
            } else {
                buf[..OUT_LEN].copy_from_slice(&node);
                buf[OUT_LEN..].copy_from_slice(&self.empty[level]);
            }
            node = hash_tagged(TAG_NODE, &buf);
            p >>= 1;
        }
        node
    }

    /// Sibling path for `index`, bottom-up; `None` if the leaf does not exist.
    ///
    /// Built level by level (rather than from the frontier) so that the sibling of an
    /// incomplete rightmost pair is exactly `empty[level]`, the same value `root()` folds
    /// in. Both sides therefore agree by construction, and the test below proves it.
    pub fn path(&self, index: usize) -> Option<Vec<(Digest, bool)>> {
        if index >= self.leaves.len() {
            return None;
        }
        let mut levels: Vec<Vec<Digest>> = Vec::with_capacity(DEPTH + 1);
        levels.push(self.leaves.clone());
        for level in 0..DEPTH {
            let cur = levels[level].clone();
            let mut next = Vec::with_capacity(cur.len().div_ceil(2));
            let mut i = 0;
            while i < cur.len() {
                let left = cur[i];
                let right = if i + 1 < cur.len() { cur[i + 1] } else { self.empty[level] };
                let mut buf = [0u8; OUT_LEN * 2];
                buf[..OUT_LEN].copy_from_slice(&left);
                buf[OUT_LEN..].copy_from_slice(&right);
                next.push(hash_tagged(TAG_NODE, &buf));
                i += 2;
            }
            levels.push(next);
        }

        let mut out = Vec::with_capacity(DEPTH);
        let mut idx = index;
        for level in 0..DEPTH {
            let lvl = &levels[level];
            let sibling = if (idx ^ 1) < lvl.len() { lvl[idx ^ 1] } else { self.empty[level] };
            out.push((sibling, idx & 1 == 1));
            idx /= 2;
        }
        Some(out)
    }
}

/// Verify a path against a root. `path` is bottom-up as returned by `MerkleTree::path`.
pub fn verify(root: &Digest, index: usize, leaf_data: &[u8], path: &[(Digest, bool)]) -> bool {
    if path.len() != DEPTH {
        return false;
    }
    let mut node = hash_tagged(TAG_LEAF, leaf_data);
    for (level, (sibling, is_right)) in path.iter().enumerate() {
        if (*is_right as usize) != ((index >> level) & 1) {
            return false;
        }
        let mut buf = [0u8; OUT_LEN * 2];
        if *is_right {
            buf[..OUT_LEN].copy_from_slice(sibling);
            buf[OUT_LEN..].copy_from_slice(&node);
        } else {
            buf[..OUT_LEN].copy_from_slice(&node);
            buf[OUT_LEN..].copy_from_slice(sibling);
        }
        node = hash_tagged(TAG_NODE, &buf);
    }
    node == *root
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_tree_root_is_stable() {
        let a = MerkleTree::new().root();
        let b = MerkleTree::new().root();
        assert_eq!(a, b);
        assert_ne!(a, [0u8; OUT_LEN]);
    }

    #[test]
    fn roots_change_per_leaf_and_are_order_sensitive() {
        let mut t1 = MerkleTree::new();
        t1.push(b"note-a");
        let mut t2 = MerkleTree::new();
        t2.push(b"note-b");
        assert_ne!(t1.root(), t2.root());

        let mut t3 = MerkleTree::new();
        t3.push(b"note-b");
        t3.push(b"note-a");
        let mut t4 = MerkleTree::new();
        t4.push(b"note-a");
        t4.push(b"note-b");
        assert_ne!(t3.root(), t4.root());
    }

    #[test]
    fn paths_verify_for_every_leaf() {
        let mut tree = MerkleTree::new();
        let items: Vec<Vec<u8>> = (0..37u8).map(|i| vec![i, i.wrapping_mul(3), 7]).collect();
        for it in &items {
            tree.push(it);
        }
        let root = tree.root();
        for (i, it) in items.iter().enumerate() {
            let path = tree.path(i).expect("path");
            assert!(verify(&root, i, it, &path), "leaf {i} did not verify");
        }
    }

    #[test]
    fn wrong_leaf_and_wrong_index_are_rejected() {
        let mut tree = MerkleTree::new();
        for i in 0..9u8 {
            tree.push(&[i]);
        }
        let root = tree.root();
        let path = tree.path(3).unwrap();
        assert!(!verify(&root, 3, &[4u8], &path), "wrong data must fail");
        assert!(!verify(&root, 4, &[3u8], &path), "wrong index must fail");
        let mut tampered = path.clone();
        tampered[0].0[0] ^= 1;
        assert!(!verify(&root, 3, &[3u8], &tampered), "tampered sibling must fail");
        assert!(!verify(&root, 3, &[3u8], &path[..DEPTH - 1]), "short path must fail");
    }

    #[test]
    fn depth_is_thirty_two() {
        let mut tree = MerkleTree::new();
        tree.push(b"x");
        assert_eq!(tree.path(0).unwrap().len(), DEPTH);
    }
}
