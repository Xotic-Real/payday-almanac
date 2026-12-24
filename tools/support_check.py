#!/usr/bin/env python3
"""Checks the way to pay that a built site shows, with code that shares nothing with the generator.

Usage: python tools/support_check.py BUILT_FOLDER SITE_FOLDER

The site shows one Bitcoin address, or no way to pay. The address stands alone in site/bitcoin-address.txt, or in
site.conf as `tip: bitcoin | ADDRESS`. With an address, this script checks that:
  - it is a mainnet address whose Bech32 or Bech32m checksum is good, and the site is given no other;
  - the support page shows it as text and links it for a wallet, and address.txt has it alone;
  - the QR code on the page, read back from the page's own markup, holds the same address;
  - those files and no others have it, and nothing in the built site looks like any other address;
  - every page leads to the support page.
Without one, it checks that the built site has no support page, no link to one and no address.
Either way it looks for a file that seems meant for the address and is where nothing reads it.
"""
import pathlib
import re
import sys
import urllib.parse

CHARSET = "qpzry9x8gf2tvdw0s3jn54khce6mua7l"
# Bitcoin addresses of the newer and the older kinds, silent payments, Ethereum and Monero, wherever they
# stand. It may take something else for an address, and then a person has to look. The older Bitcoin addresses
# and Monero's are in Base58, where a capital L is a digit and a small one isn't.
BASE58 = rb"[1-9A-HJ-NP-Za-km-z]"
ANY_ADDRESS = re.compile(
    rb"(?<![A-Za-z0-9])((?i:bc1[ac-hj-np-z02-9]{11,87}|sp1[ac-hj-np-z02-9]{50,1000}|0x[0-9a-f]{40})"
    rb"|[13]" + BASE58 + rb"{25,34}|[48]" + BASE58 + rb"{94}(?:" + BASE58 + rb"{11})?)(?![A-Za-z0-9])"
)
# The same in groups of four, as many wallets show an address.
GROUPS = re.compile(rb"(?<![A-Za-z0-9])(?:(?i:bc1|sp1|0x)|[1348])[A-Za-z0-9]{1,3}(?: [A-Za-z0-9]{4}){5,}(?: [A-Za-z0-9]{1,3})?(?![A-Za-z0-9])")
HOLDERS = ["support/address.txt", "support/index.html", "support/index.md"]


def polymod(values):
    """The checksum of BIP 173, as its reference code computes it."""
    generator = [0x3B6A57B2, 0x26508E6D, 0x1EA119FA, 0x3D4233DD, 0x2A1462B3]
    check = 1
    for value in values:
        top = check >> 25
        check = (check & 0x1FFFFFF) << 5 ^ value
        for i in range(5):
            check ^= generator[i] if (top >> i) & 1 else 0
    return check


def bitcoin_ok(text):
    """Whether it is a mainnet address of witness version 0 or 1, by BIP 173 and BIP 350."""
    if text.lower() != text and text.upper() != text:
        return False
    text = text.lower()
    if not text.startswith("bc1") or len(text) > 90 or any(c not in CHARSET for c in text[3:]):
        return False
    values = [CHARSET.index(c) for c in text[3:]]
    if len(values) < 8:
        return False
    constant = polymod([3, 3, 0, 2, 3] + values)
    total = bits = 0
    program = []
    for value in values[1:-6]:
        total = total << 5 | value
        bits += 5
        if bits >= 8:
            bits -= 8
            program.append(total >> bits & 255)
    if bits >= 5 or total & ((1 << bits) - 1):
        return False
    if values[0] == 0:
        return constant == 1 and len(program) in (20, 32)
    return values[0] == 1 and constant == 0x2BC830A3 and len(program) == 32


# For each version of QR code from 1 to 6 at error-correction level M: the data codewords of each block, and
# the error-correction codewords that follow each. (ISO/IEC 18004, table 9.) An address needs no more.
BLOCKS_M = {1: ([16], 10), 2: ([28], 16), 3: ([44], 26), 4: ([32, 32], 18), 5: ([43, 43], 24), 6: ([27] * 4, 16)}
MASKS = [
    lambda x, y: (x + y) % 2 == 0,
    lambda x, y: y % 2 == 0,
    lambda x, y: x % 3 == 0,
    lambda x, y: (x + y) % 3 == 0,
    lambda x, y: (y // 2 + x // 3) % 2 == 0,
    lambda x, y: x * y % 2 + x * y % 3 == 0,
    lambda x, y: (x * y % 2 + x * y % 3) % 2 == 0,
    lambda x, y: ((x + y) % 2 + x * y % 3) % 2 == 0,
]
ALPHANUMERIC = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:"


def remainder(data, count):
    """The Reed-Solomon codewords for a block, by long division over the field that the standard uses."""
    power, log = [1], {1: 0}
    for i in range(1, 255):
        value = power[-1] << 1
        power.append(value ^ 0x11D if value & 256 else value)
        log[power[-1]] = i
    times = lambda a, b: power[(log[a] + log[b]) % 255] if a and b else 0
    generator = [1]
    for i in range(count):
        longer = generator + [0]
        for j, coefficient in enumerate(generator):
            longer[j + 1] ^= times(coefficient, power[i])
        generator = longer
    rest = list(data) + [0] * count
    for i in range(len(data)):
        factor = rest[i]
        for j, coefficient in enumerate(generator):
            rest[i + j] ^= times(coefficient, factor)
    return rest[len(data):]


def read_qr(path, side):
    """The text of a QR code drawn as an SVG path of runs `Mx,yhNv1h-Nz`, with four light modules around it.
    There is nothing to correct in a drawing, so any codeword that is off is an error."""
    runs = re.findall(r"M(\d+),(\d+)h(\d+)v1h-(\d+)z", path)
    if "".join(f"M{x},{y}h{n}v1h-{m}z" for x, y, n, m in runs) != path or any(n != m for _, _, n, m in runs):
        return None
    size = side - 8
    version = (size - 17) // 4
    if version not in BLOCKS_M or size != version * 4 + 17:
        return None
    dark = {(int(x) - 4 + i, int(y) - 4) for x, y, n, _ in runs for i in range(int(n))}
    if any(not (0 <= x < size and 0 <= y < size) for x, y in dark):
        return None
    # The format, twice, each time with the level and the mask in its first five bits.
    first = [(8, y) for y in (0, 1, 2, 3, 4, 5, 7, 8)] + [(x, 8) for x in (7, 5, 4, 3, 2, 1, 0)]
    second = [(size - 1 - i, 8) for i in range(8)] + [(8, size - 7 + i) for i in range(7)]
    formats = [sum(1 << i for i, spot in enumerate(spots) if spot in dark) ^ 0x5412 for spots in (first, second)]
    check = formats[0] >> 10
    rest = check << 10
    for i in range(4, -1, -1):
        rest ^= 0x537 << i if rest >> (i + 10) & 1 else 0
    if formats[0] != formats[1] or formats[0] != (check << 10 | rest) or check >> 3 != 0:
        return None
    mask = MASKS[check & 7]
    centre = size - 7
    fixed = lambda x, y: (
        (x < 9 and y < 9) or (x >= size - 8 and y < 9) or (x < 9 and y >= size - 8) or x == 6 or y == 6
        or (version > 1 and abs(x - centre) <= 2 and abs(y - centre) <= 2)
    )
    bits = []
    up = True
    for right in [x for x in range(size - 1, 6, -2)] + [5, 3, 1]:
        for y in range(size - 1, -1, -1) if up else range(size):
            for x in (right, right - 1):
                if not fixed(x, y):
                    bits.append(((x, y) in dark) != mask(x, y))
        up = not up
    words = [sum(bit << (7 - j) for j, bit in enumerate(bits[i:i + 8])) for i in range(0, len(bits) // 8 * 8, 8)]
    lengths, extra = BLOCKS_M[version]
    if len(words) != sum(lengths) + extra * len(lengths):
        return None
    count = len(lengths)
    data = [words[i:sum(lengths):count] for i in range(count)]
    if any(remainder(data[i], extra) != words[sum(lengths) + i::count] for i in range(count)):
        return None
    stream = "".join(f"{word:08b}" for block in data for word in block)
    take = lambda n: (int(stream[:n], 2), stream[n:])
    mode, stream = take(4)
    if mode == 4:
        length, stream = take(8)
        return bytes(int(stream[i:i + 8], 2) for i in range(0, length * 8, 8)).decode("ascii", "replace")
    if mode != 2:
        return None
    length, stream = take(9)
    out = ""
    while len(out) < length:
        pair, stream = take(11 if length - len(out) > 1 else 6)
        out += ALPHANUMERIC[pair // 45] + ALPHANUMERIC[pair % 45] if length - len(out) > 1 else ALPHANUMERIC[pair]
    return out


def addresses_in(data):
    """Everything in a file that looks like an address: in one piece, in groups of four, or, for one with a good
    checksum that starts with bc1, however it is broken up by marks, spaces or lines."""
    found = {match.decode().lower() for match in ANY_ADDRESS.findall(data + b"\n" + b"\n".join(run.replace(b" ", b"") for run in GROUPS.findall(data)))}
    plain = re.sub(rb"<[^>]*>|[^A-Za-z0-9]+", b"", data).decode().lower()
    for start in (match.start() for match in re.finditer("bc1", plain)):
        found |= {plain[start:start + size] for size in (42, 62) if bitcoin_ok(plain[start:start + size])}
    return found


def strays():
    """Files that are meant for the payment address, by their name or because an address is all that they hold,
    anywhere but in the one place that is read."""
    top = pathlib.Path(__file__).resolve().parent.parent
    found = []
    for path in sorted(top.rglob("*")):
        name = path.relative_to(top).as_posix()
        # A Mac puts a file of its own beside another, with two marks and the same name.
        if name == "site/bitcoin-address.txt" or name.startswith(".git/") or path.name.startswith("._") or not path.is_file():
            continue
        named = "bitcoin" in path.name.lower() and not name.endswith(".md")
        if named or (path.stat().st_size < 200 and bitcoin_ok("".join(path.read_bytes().decode("utf-8-sig", "replace").split()))):
            found.append(name)
    return found


def leads_to_support(name, page):
    """Whether a page has a link to the support page. Links are written from the page's own folder, except on the
    page for a missing address, which is served at any address and so has whole ones."""
    links = re.findall(r'<a [^>]*?href="([^"]*)"', page)
    if name == "404.html":
        home = re.search(r'<a class="brand" href="([^"]*)"', page)
        return home is not None and home[1] + "support/" in links
    return "https://site.example/support/" in [urllib.parse.urljoin("https://site.example/" + name, link) for link in links]


def self_test():
    """The checksum against the test vectors of BIP 173 and BIP 350, so that a pass means something."""
    good = [
        "BC1QW508D6QEJXTDG4Y5R3ZARVARY0C5XW7KV8F3T4",
        "bc1qrp33g0q5c5txsp9arysrx4k6zdkfs4nce4xj0gdcccefvpysxf3qccfmv3",
        "bc1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vqzk5jj0",
    ]
    bad = [
        "bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t5",  # a wrong checksum
        "BC1QW508D6QEJXTDG4Y5R3ZARVARY0C5XW7KV8F3t4",  # mixed case
        "tb1qw508d6qejxtdg4y5r3zarvary0c5xw7kxpjzsx",  # a test network
        "bc1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vqh2y7hd",  # version 1 with the old checksum
        "bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kemeawh",  # version 0 with the new checksum
        "bc1zw508d6qejxtdg4y5r3zarvaryvaxxpcs",  # version 2, which has no standard use
        "bc1pw5dgrnzv",  # too short a program
    ]
    if not all(bitcoin_ok(a) for a in good) or any(bitcoin_ok(a) for a in bad):
        sys.exit("this script is broken: its checksum disagrees with the test vectors of BIP 173 and BIP 350")
    # Published addresses of the other kinds, and text in the shape of a Monero one.
    digits = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz"
    others = ["1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa", "3J98t1WpEZ73CNmQviecrnyiWrnqRhWNLy", "0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed", "4" + (digits * 2)[:94], "8" + (digits * 2)[-94:], "4" + (digits * 2)[:105]]
    for a in good + others:
        groups = " ".join(a[i:i + 4] for i in range(0, len(a), 4))
        if any(addresses_in(f"Send it to {shown}.".encode()) != {a.lower()} for shown in (a, groups)):
            sys.exit("this script is broken: it doesn't find every kind of address")
    if any(addresses_in(f"BTC{a[:20]}<b>{a[20:]}</b>, please".encode()) != {a.lower()} for a in good) or addresses_in(b"Pay 30 days late, or pay 1234 5678 in July 2026, and see bc1."):
        sys.exit("this script is broken: it doesn't tell an address from other text")


def main():
    self_test()
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    built = pathlib.Path(sys.argv[1])
    given = pathlib.Path(sys.argv[2])
    lines = [line.strip() for line in (given / "site.conf").read_text().splitlines()]
    ways = [line for line in lines if re.match(r"(tip|shop)\s*:", line)]
    if (given / "bitcoin-address.txt").is_file():
        # It may stand in groups of four, as many wallets show it. The checksum is for the whole.
        ways.append("tip: bitcoin | " + "".join((given / "bitcoin-address.txt").read_text(encoding="utf-8-sig").split()))
    files = {str(path.relative_to(built)): path.read_bytes() for path in sorted(built.rglob("*")) if path.is_file()}
    problems = [f"nothing reads {name}; the payment address goes in site/bitcoin-address.txt" for name in strays()]
    found = {name: addresses_in(data) for name, data in files.items()}
    holders = [name for name in files if found[name]]

    if not ways:
        for name, data in files.items():
            if name.startswith("support/"):
                problems.append(f"{name} was built, and the site is given no way to pay")
            if b"/support/" in data or b'href="support/' in data:
                problems.append(f"{name} leads to a support page, which this build doesn't have")
        problems += [f"{name} holds what looks like a payment address" for name in holders]
        said = "none that shouldn't be there"
    else:
        address = ways[0].partition("|")[2].strip()
        if len(ways) != 1 or not re.match(r"tip\s*:\s*bitcoin\s*\|", ways[0]) or not bitcoin_ok(address):
            sys.exit("PROBLEM: the site should be given one way to pay, and it should be a Bitcoin address that starts with bc1 and has a good checksum")
        page = files.get("support/index.html", b"").decode()
        if files.get("support/address.txt") != f"bitcoin {address.lower()}\n".encode():
            problems.append("support/address.txt doesn't hold the address that the site is given, and nothing else")
        if re.findall(r"<code>([^<]*)</code>", page) != [address.lower()]:
            problems.append("the support page doesn't show the address that the site is given as its one piece of code")
        links = set(re.findall(r'href="(bitcoin:[^"]*)"', page))
        if links != {f"bitcoin:{address.lower()}"}:
            problems.append(f"the support page's links for a wallet are {sorted(links)}")
        codes = re.findall(r'<svg [^>]*viewBox="0 0 (\d+) \1"[^>]*><rect [^>]*/><path fill="#000" d="([^"]*)"/></svg>', page)
        texts = [read_qr(path, int(side)) for side, path in codes]
        if len(texts) != 1 or page.count("<svg") != 1 or (texts[0] or "").lower() != f"bitcoin:{address.lower()}":
            problems.append(f"the QR code on the support page reads as {texts}")
        if holders != HOLDERS or any(found[name] != {address.lower()} for name in holders):
            problems.append(f"payment addresses are in {holders}, and they should be the one that the site is given, in {HOLDERS}")
        problems += [f"{name} doesn't lead to the support page" for name, data in files.items() if name.endswith(".html") and not leads_to_support(name, data.decode())]
        said = f"the one Bitcoin address that the site is given, in {len(holders)} of them, with its QR code read back"
    for problem in problems[:20]:
        print("PROBLEM:", problem)
    print(f"{len(files)} files searched for ways to pay: {said}; {len(problems)} problems")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
