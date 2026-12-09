//! The `extern "C"` surface for running this verifier inside a `wasm32` module.
//!
//! Everything the parity harness needs and nothing else: allocate, free, and three entry points
//! that take pointers into the module's own linear memory. The alternative — a `#[no_mangle]`
//! function per field — is how a verifier ends up with a hand-written ABI that nobody tests.
//!
//! Why this exists at all: `usize` is 32 bits on `wasm32`, and the layer-H check compares a
//! `u64` leaf index against `1 << DEPTH`. That comparison is the kind of code that passes on
//! x86_64 and silently truncates somewhere else. `docs/ZIP2005-TESTS.md` recorded wasm as
//! *compiled but never executed*; `circuit/tools/wasm_parity.mjs` closes that gap by running the
//! same inputs through both builds and diffing every output byte.
//!
//! The ABI is deliberately byte-oriented and fixed-size:
//!
//! ```text
//! zip2005_check(pi_ptr, witness_ptr, out_ptr) -> i32
//!   pi_ptr      128 bytes, canonical public inputs (see `encoding`)
//!   witness_ptr 2354 bytes, canonical witness
//!   out_ptr     256 bytes written on success:
//!                 0..64    statement digest
//!                 64..128  witness commitment
//!                 128..192 leaf data
//!                 192..256 rcm (raw 64 bytes)
//!   returns 0 on a verified statement, 1 on a rejected one, -1 on a malformed encoding
//! ```
//!
//! A different return code for "your bytes are wrong" and "your claim is false" is the same
//! distinction the CLI makes with exit codes, and for the same reason: a harness that cannot
//! tell them apart reports a broken test as a security result.

use std::alloc::{alloc, dealloc, Layout};

use crate::encoding::{
    decode_public_inputs, decode_witness, statement_digest, witness_commitment,
    PUBLIC_INPUTS_LEN, WITNESS_LEN,
};
use crate::recover::check;

/// Bytes [`zip2005_check`] writes into `out_ptr`.
pub const CHECK_OUT_LEN: usize = 256;

/// ABI version. Bumped when the layout above changes; the harness refuses a mismatch.
#[no_mangle]
pub extern "C" fn zip2005_abi_version() -> u32 {
    1
}

/// Hand the module a buffer. `Layout::from_size_align` with align 1 cannot fail for `len > 0`,
/// and `len == 0` is rejected so callers cannot get a dangling pointer they might later free.
#[no_mangle]
pub extern "C" fn zip2005_alloc(len: usize) -> *mut u8 {
    if len == 0 {
        return std::ptr::null_mut();
    }
    let layout = Layout::from_size_align(len, 1).expect("align 1 is always valid");
    // SAFETY: the layout is non-zero-sized and valid, which is exactly what `alloc` requires.
    unsafe { alloc(layout) }
}

/// Release a buffer from [`zip2005_alloc`]. Must be called with the same length.
///
/// # Safety
/// `ptr` must come from [`zip2005_alloc`] with the same `len`, and must not be used afterwards.
#[no_mangle]
pub unsafe extern "C" fn zip2005_free(ptr: *mut u8, len: usize) {
    if ptr.is_null() || len == 0 {
        return;
    }
    let layout = Layout::from_size_align(len, 1).expect("align 1 is always valid");
    dealloc(ptr, layout);
}

/// Run the layer-H check. See the module docs for the buffer layout.
///
/// # Safety
/// `pi_ptr` must point to [`PUBLIC_INPUTS_LEN`] readable bytes, `witness_ptr` to
/// [`WITNESS_LEN`] readable bytes, and `out_ptr` to [`CHECK_OUT_LEN`] writable bytes, all
/// inside this module's linear memory.
#[no_mangle]
pub unsafe extern "C" fn zip2005_check(
    pi_ptr: *const u8,
    witness_ptr: *const u8,
    out_ptr: *mut u8,
) -> i32 {
    if pi_ptr.is_null() || witness_ptr.is_null() || out_ptr.is_null() {
        return -1;
    }
    let pi_bytes = std::slice::from_raw_parts(pi_ptr, PUBLIC_INPUTS_LEN);
    let witness_bytes = std::slice::from_raw_parts(witness_ptr, WITNESS_LEN);
    let out = std::slice::from_raw_parts_mut(out_ptr, CHECK_OUT_LEN);

    let Ok(pi) = decode_public_inputs(pi_bytes) else {
        return -1;
    };
    let Ok(witness) = decode_witness(witness_bytes) else {
        return -1;
    };

    out[..64].copy_from_slice(&statement_digest(&pi));
    out[64..128].copy_from_slice(&witness_commitment(&witness));

    match check(&pi, &witness) {
        Ok(verified) => {
            out[128..192].copy_from_slice(&verified.leaf_data);
            out[192..256].copy_from_slice(&verified.rcm);
            0
        }
        Err(_) => 1,
    }
}

/// Verify the generator's JSON vectors inside wasm. `out_ptr` receives the 64-byte tree root.
///
/// Returns the number of comparisons that ran, or `-(number of disagreements)`.
///
/// # Safety
/// `json_ptr` must point to `json_len` readable bytes and `out_ptr` to 64 writable bytes.
#[no_mangle]
pub unsafe extern "C" fn zip2005_vectors(json_ptr: *const u8, json_len: usize, out_ptr: *mut u8) -> i32 {
    if json_ptr.is_null() || out_ptr.is_null() {
        return -1;
    }
    let bytes = std::slice::from_raw_parts(json_ptr, json_len);
    let Ok(text) = core::str::from_utf8(bytes) else {
        return -1;
    };
    let out = std::slice::from_raw_parts_mut(out_ptr, 64);
    match crate::vectors::check_vectors(text) {
        Ok(report) => {
            out.copy_from_slice(&report.root);
            i32::try_from(report.checks).unwrap_or(i32::MAX)
        }
        Err(failures) => -i32::try_from(failures.len()).unwrap_or(i32::MAX),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encoding::{encode_public_inputs, encode_witness};
    use crate::fixture::synthetic_note;

    /// The ABI is a contract with a caller in another language, so it is tested through the
    /// same pointer protocol the harness uses rather than through the Rust functions underneath.
    #[test]
    fn abi_version_is_stable() {
        assert_eq!(zip2005_abi_version(), 1);
    }

    #[test]
    fn zero_length_allocation_is_refused() {
        assert!(zip2005_alloc(0).is_null(), "a zero-length buffer must not be handed out");
        // SAFETY: freeing a null pointer with len 0 is a documented no-op.
        unsafe { zip2005_free(std::ptr::null_mut(), 0) };
    }

    #[test]
    fn check_writes_the_documented_layout() {
        let (pi, witness) = synthetic_note();
        let pi_bytes = encode_public_inputs(&pi);
        let w_bytes = encode_witness(&witness);
        let mut out = [0u8; CHECK_OUT_LEN];
        // SAFETY: both inputs are live slices with the lengths the ABI requires and `out` has
        // exactly CHECK_OUT_LEN bytes.
        let code = unsafe { zip2005_check(pi_bytes.as_ptr(), w_bytes.as_ptr(), out.as_mut_ptr()) };
        assert_eq!(code, 0);
        assert_eq!(&out[..64], &statement_digest(&pi)[..]);
        assert_eq!(&out[64..128], &witness_commitment(&witness)[..]);
        let verified = check(&pi, &witness).expect("fixture verifies");
        assert_eq!(&out[128..192], &verified.leaf_data[..]);
        assert_eq!(&out[192..256], &verified.rcm[..]);
    }

    #[test]
    fn malformed_bytes_and_false_claims_get_different_codes() {
        let (pi, witness) = synthetic_note();
        let pi_bytes = encode_public_inputs(&pi);
        let good = encode_witness(&witness);

        let mut bad_version = good.clone();

        bad_version[0] = 2;
        let mut out = [0u8; CHECK_OUT_LEN];
        // SAFETY: as above; `bad_version` is still WITNESS_LEN bytes.
        let code = unsafe { zip2005_check(pi_bytes.as_ptr(), bad_version.as_ptr(), out.as_mut_ptr()) };
        assert_eq!(code, -1, "a bad encoding is not a rejected claim");

        let mut bad_rcm = good;
        bad_rcm[169] ^= 1;
        // SAFETY: as above.
        let code = unsafe { zip2005_check(pi_bytes.as_ptr(), bad_rcm.as_ptr(), out.as_mut_ptr()) };
        assert_eq!(code, 1);
    }

    #[test]
    fn vectors_entry_point_rejects_non_utf8() {
        let junk = [0xffu8, 0xfe, 0x00];
        let mut out = [0u8; 64];
        // SAFETY: `junk` is readable for 3 bytes and `out` for 64.
        let code = unsafe { zip2005_vectors(junk.as_ptr(), junk.len(), out.as_mut_ptr()) };
        assert_eq!(code, -1);
    }
}
