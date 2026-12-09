//! The one synthetic note that every harness in this crate shares.
//!
//! Tests used to build their own fixtures, which is how round 27 ended up with a `cm` computed
//! two different ways in two different files. There is now a single constructor, and the CLI
//! can write it to disk (`zip2005 fixture <dir>`) so that a *non-Rust* harness — the wasm
//! parity script — consumes byte-identical inputs instead of its own idea of what a note is.
//!
//! Every value here is synthetic. `cm` is a fixed byte pattern because layer H never opens the
//! note commitment; see `docs/ZIP2005-TESTS.md` for why that is the honest state of things.

use crate::encoding::hex_encode;
use crate::merkle::MerkleTree;
use crate::recover::{PublicInputs, Witness};
use crate::zip2005::{derive_rcm, recovery_leaf_data};

/// Public inputs and witness for a one-leaf tree containing one synthetic note.
#[must_use]
pub fn synthetic_note() -> (PublicInputs, Witness) {
    let v = 1001u64;
    let rseed = [1u8; 32];
    let g_d = [0x11u8; 32];
    let pk_d = [0x22u8; 32];
    let rho = [0x33u8; 32];
    let psi = [0x44u8; 32];
    let rcm = derive_rcm(&rseed, &g_d, &pk_d, v, &rho, &psi);
    let cm = [0x49u8; 32];

    let mut tree = MerkleTree::new();
    tree.push(&recovery_leaf_data(&rho, &cm));
    let path = tree.path(0).expect("the tree has one leaf");
    let pi = PublicInputs { anchor: tree.root(), rk: [0x55; 32], nf: [0x66; 32] };
    (pi, Witness { rseed, g_d, pk_d, v, rho, psi, rcm, cm, index: 0, path })
}

/// Compact JSON for [`synthetic_note`]'s public inputs.
#[must_use]
pub fn claim_json(pi: &PublicInputs) -> String {
    format!(
        "{{\"anchor\":\"{}\",\"rk\":\"{}\",\"nf\":\"{}\"}}\n",
        hex_encode(&pi.anchor),
        hex_encode(&pi.rk),
        hex_encode(&pi.nf)
    )
}

/// Compact JSON for [`synthetic_note`]'s witness, in the shape the CLI parses.
#[must_use]
pub fn witness_json(w: &Witness) -> String {
    let path = w
        .path
        .iter()
        .map(|(sibling, right)| {
            format!("{{\"sibling\":\"{}\",\"right\":{right}}}", hex_encode(sibling))
        })
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "{{\"rseed\":\"{}\",\"g_d\":\"{}\",\"pk_d\":\"{}\",\"v\":{},\"rho\":\"{}\",\
         \"psi\":\"{}\",\"rcm\":\"{}\",\"cm\":\"{}\",\"index\":{},\"path\":[{path}]}}\n",
        hex_encode(&w.rseed),
        hex_encode(&w.g_d),
        hex_encode(&w.pk_d),
        w.v,
        hex_encode(&w.rho),
        hex_encode(&w.psi),
        hex_encode(&w.rcm),
        hex_encode(&w.cm),
        w.index
    )
}
