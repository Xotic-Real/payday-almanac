#!/usr/bin/env python3
"""Differential test for the generator's QR encoder.

For each sample text it runs `ssg qr-text LEVEL TEXT`, then checks two things with independent code:
  1. the modules equal those that the `qrcode` library produces for the same version, level and mask;
  2. the `zxing-cpp` decoder reads the symbol back as the original text.
It also reports how often the `segno` library draws the same modules and how often the two
libraries choose the same mask as we do, which is informative only: a symbol is valid under any mask.
Usage: qr_check.py PATH_TO_SSG [COUNT]
"""
import random
import subprocess
import sys

import numpy
import qrcode
import segno
import zxingcpp
from qrcode import constants, util

LEVELS = {"Low": "L", "Medium": "M", "Quartile": "Q", "High": "H"}
QRCODE_LEVELS = {"L": constants.ERROR_CORRECT_L, "M": constants.ERROR_CORRECT_M,
                 "Q": constants.ERROR_CORRECT_Q, "H": constants.ERROR_CORRECT_H}


def ours(binary, text, level="M"):
    out = subprocess.run([binary, "qr-text", level, text], capture_output=True, text=True, check=True).stdout
    header, *rows = out.splitlines()
    fields = dict(part.split("=") for part in header.split())
    return int(fields["version"]), int(fields["mask"]), LEVELS[fields["level"]], rows


ALPHANUMERIC = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:"


def is_alphanumeric(text):
    return bool(text) and all(c in ALPHANUMERIC for c in text)


def reference(text, version, mask, level):
    """The same symbol from the `qrcode` library. With mask None the library picks the mask."""
    code = qrcode.QRCode(version=version, error_correction=QRCODE_LEVELS[level], box_size=1, border=0,
                         mask_pattern=mask)
    # We use alphanumeric mode where every character allows it and byte mode otherwise, and never numeric
    # mode, so the mode is set here: the library would otherwise pick numeric mode for digits.
    mode = util.MODE_ALPHA_NUM if is_alphanumeric(text) else util.MODE_8BIT_BYTE
    code.add_data(util.QRData(text.encode("utf-8"), mode=mode))
    code.make(fit=False)
    rows = ["".join("#" if module else "." for module in row) for row in code.get_matrix()]
    return rows, code.best_mask_pattern() if mask is None else mask


def capacities(binary):
    """Our byte-mode capacity for each version and level, checked against segno's table of the standard's."""
    out = subprocess.run([binary, "qr-capacities"], capture_output=True, text=True, check=True).stdout
    table = {}
    for line in out.splitlines():
        version, *values = (int(word) for word in line.split())
        for level, value in zip("LMQH", values):
            data_bits = segno.consts.SYMBOL_CAPACITY[version][getattr(segno.consts, "ERROR_LEVEL_" + level)]
            expected = (data_bits - 4 - (8 if version <= 9 else 16)) // 8
            if value != expected:
                raise SystemExit(f"capacity of version {version}-{level} is {value}, but the standard's is {expected}")
            table[(version, level)] = value
    return table


def segno_reference(text, version, mask, level):
    mode = "alphanumeric" if is_alphanumeric(text) else "byte"
    data = text if mode == "alphanumeric" else text.encode("utf-8")
    code = segno.make(data, version=version, error=level, mask=mask, mode=mode, boost_error=False, micro=False)
    return ["".join("#" if module else "." for module in row) for row in code.matrix]


def decode(rows):
    scale, border = 4, 4
    size = len(rows)
    side = (size + 2 * border) * scale
    image = numpy.full((side, side), 255, dtype=numpy.uint8)
    for y, row in enumerate(rows):
        for x, module in enumerate(row):
            if module == "#":
                image[(y + border) * scale:(y + border + 1) * scale, (x + border) * scale:(x + border + 1) * scale] = 0
    results = zxingcpp.read_barcodes(image)
    return results[0].text if results else None


def samples(count):
    fixed = [
        "a", "hello", "https://example.org/",
        "bitcoin:bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq",
        "bitcoin:BC1QAR0SRRR7XFKVY5L643LYDNW9RE59GTZZWF5MDQ?amount=0.0001&label=Tip",
        "monero:888tNkZrPN6JsEgekjMnABU4TBzc2Dt29EPAvkRxbANsAnjyPbb3iQ1YBRk1UXcdRsiKc9dhwMVgN5S9cQUiyoogDavup3H",
        "lightning:lno1qgsqvgnwgcg35z6ee2h3yczraddm72xrfua9uve2rlrm9deu7xyfzrcgqgn3qzsyvfkx26qkyypvr5hfx60h9w9k934lt8s2n6zc0wwtgqlulw7dythr83dqx8tzumg",
        "ünïcödé text ✓ with emoji 🎉",
        "x" * 17, "x" * 18, "x" * 230, "x" * 231, "x" * 271, "x" * 2331,
        # Alphanumeric mode: an address in capitals, the standard's example, digits, and odd and even lengths.
        "BITCOIN:BC1QAR0SRRR7XFKVY5L643LYDNW9RE59GTZZWF5MDQ", "HELLO WORLD", "0123456789", "A", "AB", "ABC",
        "LIGHTNING:LNURL1DP68GURN8GHJ7UM9WFMXJCM99E3K7MF0V9CXJ0M385EKVCENXC6R2C35XVUKXEFCV5MKVV34X5EKZD3EV56NYD3HXQURZEPEXEJXXEPNXSCRVWFNV9NXZCN9XQ6XYEFHVGCXXCMYXYMNSERXFQ5FNS",
        "$%*+-./: " * 5,
    ]
    rng = random.Random(20261223)
    alphabet = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789:/?&=.-_%+"
    while len(fixed) < count:
        # Lengths are spread so that every version from 1 to 40 is exercised.
        length = rng.choice([rng.randint(1, 60), rng.randint(1, 400), rng.randint(1, 2331)])
        fixed.append("".join(rng.choice(alphabet) for _ in range(length)))
    return fixed[:count]


def main():
    binary = sys.argv[1]
    count = int(sys.argv[2]) if len(sys.argv) > 2 else 200
    versions = set()
    levels = set()
    same_mask = 0
    same_as_segno = 0
    table = capacities(binary)
    print(f"ok: all {len(table)} byte-mode capacities equal the standard's (via segno's table)")
    rng = random.Random(18004)
    alphabet = "abcdefghijklmnopqrstuvwxyz0123456789:/?&=.-_"
    cases = [(text, "M") for text in samples(count)]
    # Every version at every level, filled to its capacity, so that each table entry is exercised.
    for (version, level), capacity in sorted(table.items()):
        cases.append(("".join(rng.choice(alphabet) for _ in range(capacity)), level))
    # The same in alphanumeric mode, where the count of characters takes 9, 11 or 13 bits.
    alphanumeric_cases = 0
    for (version, level) in sorted(table):
        data_bits = segno.consts.SYMBOL_CAPACITY[version][getattr(segno.consts, "ERROR_LEVEL_" + level)]
        left = data_bits - 4 - (9 if version <= 9 else 11 if version <= 26 else 13)
        capacity = left // 11 * 2 + (1 if left % 11 >= 6 else 0)
        for length in {capacity, max(1, capacity - 1)}:
            cases.append(("".join(rng.choice(ALPHANUMERIC) for _ in range(length)), level))
            alphanumeric_cases += 1
    seen = set()
    for text, asked in cases:
        version, mask, level, rows = ours(binary, text, asked)
        versions.add(version)
        levels.add(level)
        seen.add((version, level))
        expected, _ = reference(text, version, mask, level)
        if rows != expected:
            print(f"MISMATCH with qrcode: version {version} level {level} mask {mask} text {text[:40]!r}")
            return 1
        decoded = decode(rows)
        if decoded != text:
            print(f"DECODE FAILED: version {version} level {level} mask {mask}: {decoded!r} != {text[:40]!r}")
            return 1
        _, automatic = reference(text, version, None, level)
        same_mask += int(automatic == mask)
        same_as_segno += int(segno_reference(text, version, mask, level) == rows)
    missing = set(table) - seen
    if missing:
        print(f"NOT COVERED: {sorted(missing)[:8]}")
        return 1
    print(f"ok: {len(cases)} symbols equal the qrcode library's module for module, and all decode with zxing-cpp")
    print(f"    covered all {len(seen)} combinations of version (1-40) and level ({', '.join(sorted(levels))}) "
          f"in byte mode, and {alphanumeric_cases} symbols at or one under capacity in alphanumeric mode")
    print(f"    informative: qrcode picks the same mask in {same_mask}/{len(cases)}; "
          f"segno draws the same modules in {same_as_segno}/{len(cases)} "
          f"(it adds a zero codeword after an aligned terminator)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
