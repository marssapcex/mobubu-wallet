#!/usr/bin/env python3
"""Canonical test vectors for circuit/src/zip2005.rs.

Nothing here is hand-written: every hex value is computed with `hashlib.blake2b`.
Run `python3 circuit/tools/gen_zip2005_vectors.py` and diff against the constants
pinned in the Rust tests; they must agree byte for byte.

Two personalizations are involved, and confusing them is the classic bug:

  * ZIP 2005 note derivation uses Zcash's own `Zcash_ExpandSeed` (16 bytes).
  * This repo's tree uses `hcmtrail-pq-v02` || tag (15 + 1 bytes).
"""
import argparse
import hashlib
import json
import pathlib
import sys

PERSONAL_THIS_REPO = b"hcmtrail-pq-v02"
PERSONAL_ZCASH = b"Zcash_ExpandSeed"

# Pallas scalar field order (the modulus ToScalar_Orchard reduces into).
Q_PALLAS = 0x40000000000000000000000000000000224698fc0994a8dd8c46eb2100000001

DEPTH = 32
TAG_LEAF, TAG_NODE, TAG_EMPTY, TAG_RECOVERY = 0x00, 0x01, 0x02, 0x30


def h_tagged(tag: int, data: bytes) -> bytes:
    return hashlib.blake2b(data, digest_size=64, person=PERSONAL_THIS_REPO + bytes([tag])).digest()


def h_zcash_expand(data: bytes) -> bytes:
    return hashlib.blake2b(data, digest_size=64, person=PERSONAL_ZCASH).digest()


def pre_rcm(g_d: bytes, pk_d: bytes, v: int, rho: bytes, psi: bytes) -> bytes:
    assert len(g_d) == len(pk_d) == len(rho) == len(psi) == 32
    return b"\x0b" + g_d + pk_d + v.to_bytes(8, "little") + rho + psi


def derive_rcm(rseed: bytes, g_d: bytes, pk_d: bytes, v: int, rho: bytes, psi: bytes) -> bytes:
    return h_zcash_expand(rseed + pre_rcm(g_d, pk_d, v, rho, psi))


def to_scalar(digest: bytes) -> int:
    return int.from_bytes(digest, "little") % Q_PALLAS


def recovery_leaf_data(rho: bytes, cm: bytes) -> bytes:
    """The digest that the depth-32 tree then commits to as a leaf."""
    return h_tagged(TAG_RECOVERY, rho + cm)


class Tree:
    """Mirror of circuit/src/merkle.rs: frontier insert + right-fold over empty subtrees."""

    def __init__(self) -> None:
        self.empty = [b""] * (DEPTH + 1)
        self.empty[0] = h_tagged(TAG_EMPTY, b"\x00")
        for level in range(DEPTH):
            self.empty[level + 1] = h_tagged(TAG_NODE, self.empty[level] + self.empty[level])
        self.frontier = [self.empty[i] for i in range(DEPTH)]
        self.leaves: list[bytes] = []

    def push(self, data: bytes) -> int:
        index = len(self.leaves)
        leaf = h_tagged(TAG_LEAF, data)
        self.leaves.append(leaf)
        node, path, level = leaf, index, 0
        while path & 1 == 1:
            node = h_tagged(TAG_NODE, self.frontier[level] + node)
            path >>= 1
            level += 1
        self.frontier[level] = node
        return index

    def root(self) -> bytes:
        node, p = self.empty[0], len(self.leaves)
        for level in range(DEPTH):
            if p & 1 == 1:
                node = h_tagged(TAG_NODE, self.frontier[level] + node)
            else:
                node = h_tagged(TAG_NODE, node + self.empty[level])
            p >>= 1
        return node


def note(seed: int, v: int) -> dict:
    """A *synthetic* note: the field bytes are pattern-filled, not valid Pallas points.

    It exercises the hash path only. It is not a spendable note and must never be
    described as one.
    """
    rseed = bytes([seed]) * 32
    g_d = bytes([0x11]) * 32
    pk_d = bytes([0x22]) * 32
    rho = bytes([0x33]) * 32
    psi = bytes([0x44]) * 32
    rcm = derive_rcm(rseed, g_d, pk_d, v, rho, psi)
    # cm is opaque here: the real value needs Sinsemilla over Pallas, which this
    # repo cannot compute. Treat it as 32 bytes handed over by the chain.
    cm = h_tagged(0x33, bytes([seed]) * 32 + v.to_bytes(8, "little"))[:32]
    return {
        "seed": seed,
        "v": v,
        "rseed": rseed.hex(),
        "g_d": g_d.hex(),
        "pk_d": pk_d.hex(),
        "rho": rho.hex(),
        "psi": psi.hex(),
        "pre_rcm": pre_rcm(g_d, pk_d, v, rho, psi).hex(),
        "rcm": rcm.hex(),
        "to_scalar": hex(to_scalar(rcm)),
        "cm": cm.hex(),
        "leaf_data": recovery_leaf_data(rho, cm).hex(),
    }


def build() -> dict:
    notes = [note(seed, 1000 + seed) for seed in (1, 2, 3)]
    tree = Tree()
    for n in notes:
        tree.push(bytes.fromhex(n["leaf_data"]))

    out = {
        "personal_this_repo": PERSONAL_THIS_REPO.decode(),
        "personal_zcash": PERSONAL_ZCASH.decode(),
        "q_pallas": hex(Q_PALLAS),
        "depth": DEPTH,
        "notes": notes,
        "root": tree.root().hex(),
        "empty_leaf": tree.empty[0].hex(),
        "empty_level_1": tree.empty[1].hex(),
        "to_scalar_edges": {
            "zero": hex(to_scalar(bytes(64))),
            "q_minus_1": hex((Q_PALLAS - 1) % Q_PALLAS),
            "q": hex(Q_PALLAS % Q_PALLAS),
            "all_ones": hex(to_scalar(b"\xff" * 64)),
        },
        "anchor_vector": {
            "rseed": bytes(range(32)).hex(),
            "g_d": ("11" * 32),
            "pk_d": ("22" * 32),
            "v": 1000,
            "rho": ("33" * 32),
            "psi": ("44" * 32),
            "pre_rcm_len": len(pre_rcm(bytes([0x11]) * 32, bytes([0x22]) * 32, 1000,
                                       bytes([0x33]) * 32, bytes([0x44]) * 32)),
            "digest64": derive_rcm(bytes(range(32)), bytes([0x11]) * 32, bytes([0x22]) * 32,
                                   1000, bytes([0x33]) * 32, bytes([0x44]) * 32).hex(),
            "to_scalar": hex(to_scalar(
                derive_rcm(bytes(range(32)), bytes([0x11]) * 32, bytes([0x22]) * 32,
                           1000, bytes([0x33]) * 32, bytes([0x44]) * 32))),
        },
    }
    return out


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--out",
        type=pathlib.Path,
        help="write the vectors here (JSON, trailing newline). Without it, print to stdout.",
    )
    parser.add_argument(
        "--check",
        type=pathlib.Path,
        help="regenerate and compare against an existing file; exit 1 on drift.",
    )
    args = parser.parse_args()

    text = json.dumps(build(), indent=2) + "\n"

    if args.check is not None:
        current = args.check.read_text()
        if current != text:
            print(f"DRIFT: {args.check} does not match the generator", file=sys.stderr)
            print("re-run with --out to regenerate, then re-run the Rust tests", file=sys.stderr)
            sys.exit(1)
        print(f"ok: {args.check} is byte-identical to the generator output ({len(text)} bytes)")
        return

    if args.out is not None:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(text)
        print(f"wrote {args.out} ({len(text)} bytes)")
        return

    sys.stdout.write(text)


if __name__ == "__main__":
    main()
