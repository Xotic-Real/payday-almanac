#!/usr/bin/env python3
"""Differential test of the generator's address checks against independent libraries.

For each kind it makes random valid addresses with a reference encoder, and expects ours to accept each
and to refuse every copy with one character changed.

Usage: address_check.py PATH_TO_SSG [COUNT [BIP352_VECTORS_JSON]]
"""
import os
import random
import re
import subprocess
import sys

import base58
import bech32
from Crypto.Hash import keccak
from monero import base58 as monero_base58
from monero.address import address as monero_address

B58 = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz"
B32 = "qpzry9x8gf2tvdw0s3jn54khce6mua7l"


def ours(binary, kind, text):
    done = subprocess.run([binary, "address-check", kind, text], capture_output=True, text=True)
    fields = done.stdout.rstrip("\n").split("\t")
    return fields[0] == "ok", fields


def keccak256(data):
    return keccak.new(digest_bits=256, data=data).digest()


def eip55(raw):
    lower = raw.hex()
    digest = keccak256(lower.encode()).hex()
    return "0x" + "".join(c.upper() if int(d, 16) >= 8 else c for c, d in zip(lower, digest))


def monero_encode(prefix, rng):
    body = bytes([prefix]) + bytes(rng.randrange(256) for _ in range(64))
    return monero_base58.encode((body + keccak256(body)[:4]).hex())


def polymod(values):
    check = 1
    for value in values:
        top = check >> 25
        check = (check & 0x1FFFFFF) << 5 ^ value
        for bit, generator in enumerate((0x3B6A57B2, 0x26508E6D, 0x1EA119FA, 0x3D4233DD, 0x2A1462B3)):
            if top >> bit & 1:
                check ^= generator
    return check


def segwit(prefix, version, program, modern=False):
    """A native SegWit address by BIP-173 and BIP-350, written here since the bech32 package predates Bech32m.
    With `modern` the checksum is Bech32m's even for version 0, as BIP-352's silent-payment addresses have it."""
    fives, held, bits = [version], 0, 0
    for byte in program:
        held, bits = held << 8 | byte, bits + 8
        while bits >= 5:
            bits -= 5
            fives.append(held >> bits & 31)
    if bits:
        fives.append(held << (5 - bits) & 31)
    expanded = [ord(c) >> 5 for c in prefix] + [0] + [ord(c) & 31 for c in prefix]
    constant = 0x2BC830A3 if version != 0 or modern else 1
    check = polymod(expanded + fives + [0] * 6) ^ constant
    fives += [check >> 5 * (5 - i) & 31 for i in range(6)]
    return prefix + "1" + "".join(B32[five] for five in fives)


def makers(rng):
    def bytes_of(n):
        return bytes(rng.randrange(256) for _ in range(n))

    return {
        "bitcoin": [
            ("legacy (P2PKH)", lambda: base58.b58encode_check(b"\x00" + bytes_of(20)).decode(), B58),
            ("script hash (P2SH)", lambda: base58.b58encode_check(b"\x05" + bytes_of(20)).decode(), B58),
            ("native SegWit (P2WPKH)", lambda: bech32.encode("bc", 0, bytes_of(20)), B32),
            ("native SegWit (P2WSH)", lambda: bech32.encode("bc", 0, bytes_of(32)), B32),
            ("Taproot (P2TR)", lambda: segwit("bc", 1, bytes_of(32)), B32),
        ],
        "litecoin": [
            ("legacy (P2PKH)", lambda: base58.b58encode_check(b"\x30" + bytes_of(20)).decode(), B58),
            ("script hash (P2SH)", lambda: base58.b58encode_check(b"\x32" + bytes_of(20)).decode(), B58),
            ("native SegWit (P2WPKH)", lambda: bech32.encode("ltc", 0, bytes_of(20)), B32),
        ],
        "monero": [
            ("standard address", lambda: monero_encode(18, rng), B58),
            ("subaddress", lambda: monero_encode(42, rng), B58),
        ],
        "ethereum": [
            ("account (EIP-55 checksum)", lambda: eip55(bytes_of(20)), "0123456789abcdefABCDEF"),
        ],
        "silent-payment": [
            ("silent payment (BIP 352), reusable",
             lambda: segwit("sp", 0, bytes([rng.choice((2, 3))]) + bytes_of(32) + bytes([rng.choice((2, 3))]) + bytes_of(32), modern=True), B32),
        ],
    }


def main():
    binary = os.path.abspath(sys.argv[1])
    count = int(sys.argv[2]) if len(sys.argv) > 2 else 40
    rng = random.Random(20261223)
    failures = 0
    # The reference package and the encoder above have to agree where both apply.
    for _ in range(50):
        program = bytes(rng.randrange(256) for _ in range(rng.choice((20, 32))))
        if segwit("bc", 0, program) != bech32.encode("bc", 0, program):
            print("FAIL: this script's SegWit encoder disagrees with the bech32 package")
            failures += 1
            break
    for kind, forms in makers(rng).items():
        accepted = refused = missed = 0
        for form, make, alphabet in forms:
            for _ in range(count):
                address = make()
                if kind == "monero":
                    monero_address(address)  # the reference decoder raises on a bad address
                ok, fields = ours(binary, kind, address)
                if not ok or fields[4] != form or fields[1] != address:
                    if failures < 5:
                        print(f"REFUSED a valid {kind} {form}: {address} -> {fields}")
                    failures += 1
                    continue
                accepted += 1
                # Change one character, a few places each.
                for _ in range(6):
                    at = rng.randrange(len(address))
                    if kind == "ethereum" and at < 2:
                        continue
                    if kind in ("bitcoin", "litecoin", "silent-payment") and address[:3] in ("bc1", "ltc", "sp1") and at < address.index("1") + 1:
                        continue
                    other = rng.choice([c for c in alphabet if c != address[at]])
                    changed = address[:at] + other + address[at + 1:]
                    if changed.lower() == address.lower() and kind != "ethereum":
                        continue
                    ok, fields = ours(binary, kind, changed)
                    if ok:
                        missed += 1
                    else:
                        refused += 1
        # EIP-55 has only about 15 bits of checksum on average, so a change can slip through. The others must catch all.
        allowed = refused // 500 if kind == "ethereum" else 0
        verdict = "ok" if missed <= allowed else "FAIL"
        if missed > allowed:
            failures += 1
        print(f"{verdict}: {kind}: accepted {accepted} valid addresses, refused {refused} changed ones, missed {missed}")
    # Addresses that their projects publish, as a check that the references and ours agree with the real networks.
    published = [
        ("monero", "888tNkZrPN6JsEgekjMnABU4TBzc2Dt29EPAvkRxbANsAnjyPbb3iQ1YBRk1UXcdRsiKc9dhwMVgN5S9cQUiyoogDavup3H", "subaddress"),
        ("monero", "44AFFq5kSiGBoZ4NMDwYtN18obc8AemS33DBLWs3H7otXft3XjrpDtQGv7SqSsaBYBb98uNbr2VBBEt7f2wfn3RVGQBEP3A", "standard address"),
        ("bitcoin", "1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa", "legacy (P2PKH)"),
    ]
    # Every silent-payment address in BIP-352's published test vectors, if a copy of them is given.
    if len(sys.argv) > 3:
        with open(sys.argv[3], encoding="utf-8") as vectors:
            for address in sorted(set(re.findall(r"\bsp1[a-z0-9]{50,}\b", vectors.read()))):
                published.append(("silent-payment", address, "silent payment (BIP 352), reusable"))
    for kind, address, form in published:
        ok, fields = ours(binary, kind, address)
        if not ok or fields[4] != form:
            print(f"FAIL: published {kind} address {address[:12]}...: {fields}")
            failures += 1
        else:
            print(f"ok: published {kind} address {address[:12]}... is a {form}")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
