//! Checks of payment addresses, so that the site can't publish one with a typo in it.
//! Each check follows the format's own specification, and recomputes its checksum.

use crate::keccak;
use crate::sha256;

const BASE58: &[u8; 58] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
const BECH32: &[u8; 32] = b"qpzry9x8gf2tvdw0s3jn54khce6mua7l";

/// A checked destination for a payment.
#[derive(Debug, Clone, PartialEq)]
pub struct Checked {
    /// The address as a person should read and copy it.
    pub address: String,
    /// The link that opens a wallet.
    pub uri: String,
    /// What the QR code holds. It is in capitals where that makes a smaller code and the format allows it.
    pub qr_text: String,
    /// What kind of address it is, for the page.
    pub form: String,
}

fn base58_value(character: u8) -> Option<u32> {
    let mut i = 0;
    while i < 58 {
        if BASE58[i] == character {
            return Some(i as u32);
        }
        i += 1;
    }
    None
}

/// Bitcoin's base58: one big number in base 58, where each leading `1` stands for a zero byte.
pub fn base58_decode(text: &str) -> Option<Vec<u8>> {
    let characters = text.as_bytes();
    if characters.is_empty() {
        return None;
    }
    // The number's bytes, least significant first.
    let mut number: Vec<u8> = Vec::new();
    let mut i = 0;
    while i < characters.len() {
        let mut carry = match base58_value(characters[i]) {
            Some(value) => value,
            None => return None,
        };
        let mut j = 0;
        while j < number.len() {
            carry += (number[j] as u32) * 58;
            number[j] = (carry & 0xff) as u8;
            carry >>= 8;
            j += 1;
        }
        while carry > 0 {
            number.push((carry & 0xff) as u8);
            carry >>= 8;
        }
        i += 1;
    }
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0;
    while i < characters.len() && characters[i] == b'1' {
        out.push(0);
        i += 1;
    }
    let mut j = number.len();
    while j > 0 {
        j -= 1;
        out.push(number[j]);
    }
    Some(out)
}

/// Decodes base58 with its four-byte checksum, and gives the version byte and what follows it.
pub fn base58check_decode(text: &str) -> Option<Vec<u8>> {
    let bytes = match base58_decode(text) {
        Some(bytes) => bytes,
        None => return None,
    };
    if bytes.len() < 5 {
        return None;
    }
    let split = bytes.len() - 4;
    let once = sha256::digest(&bytes[..split]);
    let twice = sha256::digest(&once);
    let mut i = 0;
    while i < 4 {
        if twice[i] != bytes[split + i] {
            return None;
        }
        i += 1;
    }
    let mut payload: Vec<u8> = Vec::new();
    let mut i = 0;
    while i < split {
        payload.push(bytes[i]);
        i += 1;
    }
    Some(payload)
}

/// Monero's base58 works in blocks: 8 bytes are 11 characters, and a shorter last block has a fixed length too.
pub fn monero_base58_decode(text: &str) -> Option<Vec<u8>> {
    // The number of characters that encode a block of 0 to 8 bytes.
    let lengths: [usize; 9] = [0, 2, 3, 5, 6, 7, 9, 10, 11];
    let characters = text.as_bytes();
    let mut out: Vec<u8> = Vec::new();
    let mut start = 0;
    while start < characters.len() {
        let mut end = start + 11;
        if end > characters.len() {
            end = characters.len();
        }
        let mut size = 9;
        let mut n = 1;
        while n < 9 {
            if lengths[n] == end - start {
                size = n;
            }
            n += 1;
        }
        if size == 9 {
            return None;
        }
        let mut value: u64 = 0;
        let mut i = start;
        while i < end {
            let digit = match base58_value(characters[i]) {
                Some(digit) => digit as u64,
                None => return None,
            };
            value = match value.checked_mul(58) {
                Some(product) => match product.checked_add(digit) {
                    Some(sum) => sum,
                    None => return None,
                },
                None => return None,
            };
            i += 1;
        }
        if size < 8 && (value >> (8 * size as u32)) != 0 {
            return None;
        }
        let mut byte = size;
        while byte > 0 {
            byte -= 1;
            out.push((value >> (8 * byte as u32)) as u8);
        }
        start = end;
    }
    Some(out)
}

/// Which checksum a Bech32 string has.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Variant {
    Bech32,
    Bech32m,
}

fn bech32_polymod(values: &[u8]) -> u32 {
    let generators: [u32; 5] = [0x3b6a57b2, 0x26508e6d, 0x1ea119fa, 0x3d4233dd, 0x2a1462b3];
    let mut check: u32 = 1;
    let mut i = 0;
    while i < values.len() {
        let top = check >> 25;
        check = ((check & 0x01ff_ffff) << 5) ^ (values[i] as u32);
        let mut bit = 0;
        while bit < 5 {
            if (top >> bit) & 1 == 1 {
                check ^= generators[bit];
            }
            bit += 1;
        }
        i += 1;
    }
    check
}

/// Decodes a Bech32 or Bech32m string into its prefix, its 5-bit values without the checksum, and the kind of checksum.
/// `limit` is the longest string allowed, which is 90 for an address.
pub fn bech32_decode(text: &str, limit: usize) -> Option<(String, Vec<u8>, Variant)> {
    let characters = text.as_bytes();
    if characters.len() < 8 || characters.len() > limit {
        return None;
    }
    let mut has_lower = false;
    let mut has_upper = false;
    let mut separator = characters.len();
    let mut i = 0;
    while i < characters.len() {
        let c = characters[i];
        if c < 33 || c > 126 {
            return None;
        }
        if c >= b'a' && c <= b'z' {
            has_lower = true;
        }
        if c >= b'A' && c <= b'Z' {
            has_upper = true;
        }
        if c == b'1' {
            separator = i;
        }
        i += 1;
    }
    if has_lower && has_upper {
        return None;
    }
    if separator == characters.len() || separator == 0 || separator + 7 > characters.len() {
        return None;
    }
    let mut prefix = String::new();
    let mut values: Vec<u8> = Vec::new();
    let mut i = 0;
    while i < separator {
        values.push(characters[i].to_ascii_lowercase() >> 5);
        prefix.push(characters[i].to_ascii_lowercase() as char);
        i += 1;
    }
    values.push(0);
    let mut i = 0;
    while i < separator {
        values.push(characters[i].to_ascii_lowercase() & 31);
        i += 1;
    }
    let mut data: Vec<u8> = Vec::new();
    let mut i = separator + 1;
    while i < characters.len() {
        let c = characters[i].to_ascii_lowercase();
        let mut value = 32;
        let mut j = 0;
        while j < 32 {
            if BECH32[j] == c {
                value = j;
            }
            j += 1;
        }
        if value == 32 {
            return None;
        }
        data.push(value as u8);
        values.push(value as u8);
        i += 1;
    }
    let variant = match bech32_polymod(&values) {
        1 => Variant::Bech32,
        0x2bc8_30a3 => Variant::Bech32m,
        _ => return None,
    };
    data.truncate(data.len() - 6);
    Some((prefix, data, variant))
}

/// Regroups 5-bit values into bytes, as a witness program is. Any bits left over must be zero, and fewer than five.
fn bytes_of_fives(fives: &[u8]) -> Option<Vec<u8>> {
    let mut out: Vec<u8> = Vec::new();
    let mut held: u32 = 0;
    let mut bits: u32 = 0;
    let mut i = 0;
    while i < fives.len() {
        held = ((held << 5) | (fives[i] as u32)) & 0x0fff;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push(((held >> bits) & 0xff) as u8);
        }
        i += 1;
    }
    if bits >= 5 || ((held << (8 - bits)) & 0xff) != 0 {
        return None;
    }
    Some(out)
}

/// The witness version and program of a native SegWit address with the given prefix, by BIP-173 and BIP-350.
pub fn segwit_decode(prefix: &str, text: &str) -> Option<(u8, Vec<u8>)> {
    let (found, data, variant) = match bech32_decode(text, 90) {
        Some(parts) => parts,
        None => return None,
    };
    if found != prefix || data.is_empty() {
        return None;
    }
    let version = data[0];
    if version > 16 {
        return None;
    }
    let program = match bytes_of_fives(&data[1..]) {
        Some(program) => program,
        None => return None,
    };
    if program.len() < 2 || program.len() > 40 {
        return None;
    }
    if version == 0 {
        if variant != Variant::Bech32 || (program.len() != 20 && program.len() != 32) {
            return None;
        }
    } else if variant != Variant::Bech32m {
        return None;
    }
    Some((version, program))
}

fn is_lower_hex(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if !((c >= b'0' && c <= b'9') || (c >= b'a' && c <= b'f')) {
            return false;
        }
        i += 1;
    }
    true
}

/// An Ethereum address with its capitals as EIP-55 sets them, from one in any case. `None` unless it is 0x and 40 hex digits.
pub fn eip55(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    if bytes.len() != 42 || bytes[0] != b'0' || bytes[1] != b'x' {
        return None;
    }
    let lower = text[2..].to_ascii_lowercase();
    if !is_lower_hex(&lower) {
        return None;
    }
    let hash = keccak::digest(lower.as_bytes());
    let digits = lower.as_bytes();
    let mut out = String::from("0x");
    let mut i = 0;
    while i < 40 {
        let nibble = if i % 2 == 0 { hash[i / 2] >> 4 } else { hash[i / 2] & 15 };
        if digits[i] >= b'a' && nibble >= 8 {
            out.push(digits[i].to_ascii_uppercase() as char);
        } else {
            out.push(digits[i] as char);
        }
        i += 1;
    }
    Some(out)
}

fn bitcoin(text: &str) -> Result<Checked, String> {
    let lower = text.to_ascii_lowercase();
    // What a wallet's share button gives.
    if lower.starts_with("bitcoin:") {
        return Err(String::from("it is a wallet's link; give the address alone, without 'bitcoin:' before it and without a '?' and what follows it"));
    }
    if lower.starts_with("bc1") {
        let (version, program) = match segwit_decode("bc", text) {
            Some(parts) => parts,
            None => return Err(String::from("its checksum is wrong, so something in it is missing or mistyped; copy it from the wallet again")),
        };
        let form = if version == 0 && program.len() == 20 {
            "native SegWit (P2WPKH)"
        } else if version == 0 {
            "native SegWit (P2WSH)"
        } else if version == 1 && program.len() == 32 {
            "Taproot (P2TR)"
        } else {
            return Err(format!("witness version {version} has no standard use yet, so funds sent to it could be lost"));
        };
        return Ok(Checked {
            uri: format!("bitcoin:{lower}"),
            qr_text: format!("BITCOIN:{}", lower.to_ascii_uppercase()),
            address: lower,
            form: String::from(form),
        });
    }
    if lower.starts_with("tb1") || lower.starts_with("bcrt1") {
        return Err(String::from("it is a test network's address"));
    }
    let payload = match base58check_decode(text) {
        Some(payload) => payload,
        // Copying another coin's address again would never help.
        None if !text.starts_with('1') && !text.starts_with('3') => return Err(String::from("it isn't a Bitcoin address, which starts with bc1, 1 or 3")),
        None => return Err(String::from("its checksum is wrong, so something in it is missing or mistyped; copy it from the wallet again")),
    };
    if payload.len() != 21 {
        return Err(String::from("it doesn't hold a 20-byte hash"));
    }
    let form = match payload[0] {
        0 => "legacy (P2PKH)",
        5 => "script hash (P2SH)",
        111 | 196 => return Err(String::from("it is a test network's address")),
        _ => return Err(String::from("its version byte isn't Bitcoin's")),
    };
    Ok(Checked {
        address: String::from(text),
        uri: format!("bitcoin:{text}"),
        qr_text: format!("bitcoin:{text}"),
        form: String::from(form),
    })
}

/// A silent-payment address (BIP 352): one address that may be published for good, as each payment to it
/// goes to a fresh address on the chain that only its owner can link to it.
fn silent_payment(text: &str) -> Result<Checked, String> {
    let lower = text.to_ascii_lowercase();
    if lower.starts_with("tsp1") {
        return Err(String::from("it is a test network's address"));
    }
    // BIP 352 allows these addresses the longest Bech32m text, as they are longer than the usual 90 characters.
    let (prefix, fives, variant) = match bech32_decode(text, 1023) {
        Some(parts) => parts,
        None => return Err(String::from("its Bech32m checksum is wrong")),
    };
    if prefix != "sp" {
        return Err(String::from("it doesn't start with sp1"));
    }
    if variant != Variant::Bech32m {
        return Err(String::from("its checksum is Bech32's, and silent payments use Bech32m"));
    }
    if fives.is_empty() {
        return Err(String::from("it has no version"));
    }
    if fives[0] != 0 {
        return Err(format!("it is version {} of silent payments, and this check knows only version 0", fives[0]));
    }
    let keys = match bytes_of_fives(&fives[1..]) {
        Some(keys) => keys,
        None => return Err(String::from("its data doesn't end on a whole byte")),
    };
    if keys.len() != 66 {
        return Err(format!("it holds {} bytes, and a version 0 address holds two keys of 33 bytes", keys.len()));
    }
    // Each key is a compressed point, which starts with 2 or 3. Whether it is on the curve isn't checked here.
    if (keys[0] != 2 && keys[0] != 3) || (keys[33] != 2 && keys[33] != 3) {
        return Err(String::from("its keys aren't compressed public keys"));
    }
    Ok(Checked {
        uri: format!("bitcoin:?sp={lower}"),
        qr_text: format!("bitcoin:?sp={lower}"),
        address: lower,
        form: String::from("silent payment (BIP 352), reusable"),
    })
}

fn litecoin(text: &str) -> Result<Checked, String> {
    let lower = text.to_ascii_lowercase();
    if lower.starts_with("ltc1") {
        let (version, program) = match segwit_decode("ltc", text) {
            Some(parts) => parts,
            None => return Err(String::from("its Bech32 checksum or its witness program is wrong")),
        };
        if version != 0 {
            return Err(format!("witness version {version} isn't in standard use on Litecoin"));
        }
        let form = if program.len() == 20 { "native SegWit (P2WPKH)" } else { "native SegWit (P2WSH)" };
        return Ok(Checked {
            uri: format!("litecoin:{lower}"),
            qr_text: format!("LITECOIN:{}", lower.to_ascii_uppercase()),
            address: lower,
            form: String::from(form),
        });
    }
    let payload = match base58check_decode(text) {
        Some(payload) => payload,
        None => return Err(String::from("its Base58Check checksum is wrong")),
    };
    if payload.len() != 21 {
        return Err(String::from("it doesn't hold a 20-byte hash"));
    }
    let form = match payload[0] {
        48 => "legacy (P2PKH)",
        50 => "script hash (P2SH)",
        5 => return Err(String::from("it is in the old `3...` form, which Bitcoin shares, so use the `M...` form of the same address")),
        _ => return Err(String::from("its version byte isn't Litecoin's")),
    };
    Ok(Checked {
        address: String::from(text),
        uri: format!("litecoin:{text}"),
        qr_text: format!("litecoin:{text}"),
        form: String::from(form),
    })
}

fn monero(text: &str) -> Result<Checked, String> {
    let bytes = match monero_base58_decode(text) {
        Some(bytes) => bytes,
        None => return Err(String::from("it isn't Monero's base58")),
    };
    if bytes.len() != 69 && bytes.len() != 77 {
        return Err(String::from("it has the wrong length"));
    }
    let split = bytes.len() - 4;
    let hash = keccak::digest(&bytes[..split]);
    let mut i = 0;
    while i < 4 {
        if hash[i] != bytes[split + i] {
            return Err(String::from("its checksum is wrong"));
        }
        i += 1;
    }
    let form = match (bytes[0], bytes.len()) {
        (18, 69) => "standard address",
        (42, 69) => "subaddress",
        (19, 77) => {
            return Err(String::from(
                "it is an integrated address, which fixes one payment ID for every sender, so publish a standard address or a subaddress",
            ));
        }
        (53, _) | (54, _) | (63, _) | (24, _) | (25, _) | (36, _) => {
            return Err(String::from("it is a test or stage network's address"));
        }
        _ => return Err(String::from("its network byte isn't Monero's main network")),
    };
    Ok(Checked {
        address: String::from(text),
        uri: format!("monero:{text}"),
        qr_text: format!("monero:{text}"),
        form: String::from(form),
    })
}

fn ethereum(text: &str) -> Result<Checked, String> {
    let expected = match eip55(text) {
        Some(expected) => expected,
        None => return Err(String::from("it isn't 0x and 40 hexadecimal digits")),
    };
    if expected != text {
        let digits = &text[2..];
        let plain = digits.to_ascii_lowercase() == digits || digits.to_ascii_uppercase() == digits;
        if plain {
            return Err(format!(
                "it has no checksum, so a typo couldn't be caught: if you are sure of every digit, write it as {expected}"
            ));
        }
        return Err(String::from("its capitals don't match its EIP-55 checksum, so a digit is probably wrong"));
    }
    Ok(Checked {
        address: expected.clone(),
        uri: format!("ethereum:{expected}"),
        qr_text: format!("ethereum:{expected}"),
        form: String::from("account (EIP-55 checksum)"),
    })
}

fn is_label(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.is_empty() || bytes.len() > 63 || bytes[0] == b'-' || bytes[bytes.len() - 1] == b'-' {
        return false;
    }
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if !((c >= b'a' && c <= b'z') || (c >= b'0' && c <= b'9') || c == b'-') {
            return false;
        }
        i += 1;
    }
    true
}

/// Whether `text` is a host name of two or more labels, in lowercase.
pub fn is_host(text: &str) -> bool {
    if text.len() > 253 {
        return false;
    }
    let mut labels = 0;
    let mut last_is_numeric = false;
    for label in text.split('.') {
        if !is_label(label) {
            return false;
        }
        last_is_numeric = label.as_bytes()[0] >= b'0' && label.as_bytes()[0] <= b'9';
        labels += 1;
    }
    labels >= 2 && !last_is_numeric
}

fn lightning(text: &str) -> Result<Checked, String> {
    let lower = text.to_ascii_lowercase();
    if lower.starts_with("lnurl1") {
        let (prefix, _, variant) = match bech32_decode(text, 2000) {
            Some(parts) => parts,
            None => return Err(String::from("its Bech32 checksum is wrong")),
        };
        if prefix != "lnurl" || variant != Variant::Bech32 {
            return Err(String::from("it isn't an LNURL"));
        }
        return Ok(Checked {
            uri: format!("lightning:{lower}"),
            qr_text: format!("LIGHTNING:{}", lower.to_ascii_uppercase()),
            address: lower,
            form: String::from("LNURL-pay"),
        });
    }
    if lower.starts_with("lnbc") || lower.starts_with("lntb") {
        return Err(String::from(
            "it is an invoice, which can be paid once and expires, so publish a Lightning address, an LNURL or a BOLT12 offer",
        ));
    }
    if lower.starts_with("lno1") {
        // An offer has no checksum, so only its alphabet can be checked.
        let bytes = lower.as_bytes();
        let mut i = 4;
        while i < bytes.len() {
            let mut known = false;
            let mut j = 0;
            while j < 32 {
                if BECH32[j] == bytes[i] {
                    known = true;
                }
                j += 1;
            }
            if !known {
                return Err(String::from("it has a character that no offer can have"));
            }
            i += 1;
        }
        if text != lower && text != lower.to_ascii_uppercase() {
            return Err(String::from("it mixes capitals and small letters"));
        }
        return Ok(Checked {
            uri: format!("lightning:{lower}"),
            qr_text: format!("LIGHTNING:{}", lower.to_ascii_uppercase()),
            address: lower,
            form: String::from("BOLT12 offer (it has no checksum, so compare it with your wallet's)"),
        });
    }
    let (name, host) = match text.split_once('@') {
        Some(parts) => parts,
        None => return Err(String::from("it is neither a Lightning address (name@host), an LNURL nor a BOLT12 offer")),
    };
    let bytes = name.as_bytes();
    if bytes.is_empty() || bytes.len() > 64 {
        return Err(String::from("its name is empty or too long"));
    }
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if !((c >= b'a' && c <= b'z') || (c >= b'0' && c <= b'9') || c == b'-' || c == b'_' || c == b'.' || c == b'+') {
            return Err(String::from("its name may have only a-z, 0-9, '-', '_', '.' and '+'"));
        }
        i += 1;
    }
    if !is_host(host) {
        return Err(String::from("its host isn't a lowercase domain name"));
    }
    Ok(Checked {
        address: String::from(text),
        uri: format!("lightning:{text}"),
        qr_text: format!("lightning:{text}"),
        form: String::from("Lightning address"),
    })
}

/// The kinds of address that [`check`] knows.
pub const KINDS: [&str; 6] = ["bitcoin", "silent-payment", "lightning", "monero", "ethereum", "litecoin"];

/// What a text would give away about a wallet, besides one address.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Secret {
    Nothing,
    /// An extended public key: every address of the wallet, and so every payment to it.
    Addresses,
    /// Recovery words or a private key: all that the wallet holds.
    Everything,
}

/// The parts of a text between its spaces and signs. A key is one part and so is a recovery word, however they are
/// listed, numbered or wrapped.
fn parts(text: &str) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    let mut part = String::new();
    for c in text.chars() {
        // An accent or a Japanese sound mark can be a character of its own, after the letter that it belongs to.
        if (c >= '\u{300}' && c <= '\u{36f}') || c == '\u{3099}' || c == '\u{309a}' {
            continue;
        }
        if c.is_alphanumeric() {
            part.push(c);
        } else if !part.is_empty() {
            parts.push(part.clone());
            part.clear();
        }
    }
    if !part.is_empty() {
        parts.push(part);
    }
    parts
}

/// How many recovery words a part may be: none, one, or as many as it has Chinese characters, each of which is one.
/// They come in ten languages and more. In Latin letters they have 3 to 9, the longest in Italian, and never a digit.
fn recovery_words(part: &str) -> usize {
    let mut letters = 0;
    let mut chinese = 0;
    let mut latin = true;
    for c in part.chars() {
        if c.is_ascii_digit() {
            return 0;
        }
        if c >= '\u{4e00}' && c <= '\u{9fff}' {
            chinese += 1;
        }
        latin = latin && c < '\u{250}';
        letters += 1;
    }
    if chinese > 0 {
        return chinese;
    }
    // Three words that most sentences have, and no list of recovery words.
    let lower = part.to_ascii_lowercase();
    let common = lower == "the" || lower == "and" || lower == "for";
    if !latin || (letters >= 3 && letters <= 9 && !common) { 1 } else { 0 }
}

/// Whether a part is a key in one of the usual forms, also with a character too many or too few.
fn key_in(part: &str) -> Secret {
    let bytes = part.as_bytes();
    let size = bytes.len();
    // Extended keys, such as xpub and xprv, whose first letter says which kind of address they are for.
    if size > 20 && bytes[1] == b'p' {
        if bytes[2] == b'r' && bytes[3] == b'v' {
            return Secret::Everything;
        }
        if bytes[2] == b'u' && bytes[3] == b'b' {
            return Secret::Addresses;
        }
    }
    let digits = match part.strip_prefix("0x") {
        Some(rest) => rest,
        None => part,
    };
    let mut hex = digits.len() >= 63 && digits.len() <= 66;
    for c in digits.chars() {
        if !c.is_ascii_hexdigit() {
            hex = false;
        }
    }
    // One key locked with a password (BIP 38), and one in the form that wallets export.
    let locked = size >= 57 && size <= 59 && bytes[0] == b'6' && bytes[1] == b'P';
    let exported = size >= 50 && size <= 53 && b"59KLc".contains(&bytes[0]);
    if hex || locked || exported { Secret::Everything } else { Secret::Nothing }
}

/// What a text gives away. It may take something harmless for a secret, but no address on its own.
fn secret(text: &str) -> Secret {
    let mut words = 0;
    let mut found = Secret::Nothing;
    let parts = parts(text);
    // A key can stand in groups, or on two lines: parts of one length, and a last one of any.
    let mut whole = String::new();
    let mut even = true;
    let mut i = 0;
    while i < parts.len() {
        let part = &parts[i];
        match key_in(part) {
            Secret::Everything => return Secret::Everything,
            Secret::Addresses => found = Secret::Addresses,
            Secret::Nothing => {}
        }
        // The words that stand in a row, whatever numbers are between them. A sentence soon has a shorter or a
        // longer one. A wallet has 12 or more, and one may have been lost on the way here.
        let is_number = part.chars().all(|c| c.is_ascii_digit());
        let more = recovery_words(part);
        if more > 0 {
            words += more;
        } else if !is_number {
            words = 0;
        }
        if words >= 11 {
            return Secret::Everything;
        }
        even = even && (i + 1 == parts.len() || part.len() == parts[0].len());
        whole.push_str(part);
        i += 1;
    }
    if even && key_in(&whole) == Secret::Everything { Secret::Everything } else { found }
}

/// Refuses a text that gives away more about a wallet than one address.
pub fn check_secrets(text: &str) -> Result<(), String> {
    match secret(text) {
        Secret::Everything => Err(String::from("it looks like a wallet's recovery words or a private key. If it is, whoever reads the file's history can take all that the wallet holds, even after the file is deleted: move everything out of that wallet now, and never use it again")),
        // Anyone who has one can work out every address of the wallet, and so see every payment to it.
        Secret::Addresses => Err(String::from("it has an extended public key, which shows every address of the wallet to whoever reads the file's history; make a new wallet for the site, and give one address of that")),
        Secret::Nothing => Ok(()),
    }
}

/// Checks an address of the given kind. The error says what is wrong with it, and never repeats it.
pub fn check(kind: &str, text: &str) -> Result<Checked, String> {
    let bytes = text.as_bytes();
    if bytes.is_empty() {
        return Err(String::from("it is empty"));
    }
    if let Err(why) = check_secrets(text) {
        return Err(why);
    }
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] <= b' ' || bytes[i] > b'~' {
            return Err(String::from("it has a space, a second line or a character that no address has; give one address and nothing else"));
        }
        i += 1;
    }
    if text.contains("://") {
        return Err(String::from("it is a link; give the address alone"));
    }
    // The longest addresses are those of silent payments.
    if bytes.len() > 1200 {
        return Err(String::from("it is too long for an address"));
    }
    // A wallet's descriptor or a path of keys isn't an address either.
    i = 0;
    while i < bytes.len() {
        if bytes[i] == b'[' || bytes[i] == b']' || bytes[i] == b'(' || bytes[i] == b')' || bytes[i] == b'/' || bytes[i] == b'*' {
            return Err(String::from("it looks like a wallet's descriptor or a path of keys; give single addresses"));
        }
        i += 1;
    }
    match kind {
        "bitcoin" => bitcoin(text),
        "silent-payment" => silent_payment(text),
        "lightning" => lightning(text),
        "monero" => monero(text),
        "ethereum" => ethereum(text),
        "litecoin" => litecoin(text),
        _ => Err(format!("'{kind}' isn't one of the kinds, which are {}", KINDS.join(", "))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_opens_a_wallet_is_told_apart() {
        // Published examples: BIP 39, BIP 32, BIP 38 and the Bitcoin wiki's page on the export format. Each key is
        // in two parts, so that no program which looks for keys in this file finds a whole one.
        for (first, second) in [
            ("legal winner thank year wave sausage ", "worth useful legal winner thank yellow"),
            ("legal\nwinner\nthank\nyear\nwave\nsausage\n", "worth\nuseful\nlegal\nwinner\nthank\nyellow\n"),
            ("legal, winner, thank, year, wave, sausage, ", "worth, useful, legal, winner, thank, yellow"),
            ("1. legal 2. winner 3. thank 4. year 5. wave 6. sausage ", "7. worth 8. useful 9. legal 10. winner 11. thank 12. yellow"),
            ("xprv9s21ZrQH143K3QTDL4LXw2F7HEK3wJUD2nW2nRk4stbPy6cq3jPP", "qjiChkVvvNKmPGJxWUtg6LnF5kejMRNNU3TGtRBeJgk33yuGBxrMPHi"),
            ("6PRVWUbkzzsbcVac2qwfssoUJAN1X", "hrg6bNk8J7Nzm5H7kxEbn2Nh2ZoGg"),
            ("5HueCGU8rMjxEXxiPuD5BDku4", "MkFqeZyd4dZ1jvhTVqvbTLvyTJ"),
            ("e8f32e723decf4051aefac8e2c93c9c5", "b214313817cdb01a1494b917c8436b35"),
            // A slip in a key makes no difference to what it was meant to be.
            ("5HueCGU8rMjxEXxiPuD5BDku4", "MkFqeZyd4dZ1jvhTVqvbTLvyT"),
            ("5HueCGU8rMjxEXxiPuD5BDku4", "\nMkFqeZyd4dZ1jvhTVqvbTLvyTJ"),
            ("6PRVWUbkzzsbcVac2qwfssoUJAN1X", "hrg6bNk8J7Nzm5H7kxEbn2Nh2ZoGgg"),
            ("e8f3 2e72 3dec f405 1aef ac8e 2c93 c9c5", " b214 3138 17cd b01a 1494 b917 c843 6b35"),
            // However they are listed or wrapped, and after an address too.
            ("1.legal,2.winner,3.thank,4.year,5.wave,6.sausage,", "7.worth,8.useful,9.legal,10.winner,11.thank,12.yellow"),
            ("legal-winner-thank-year-wave-sausage-", "worth-useful-legal-winner-thank-yellow"),
            ("bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4\nlegal winner thank year wave ", "sausage worth useful legal winner thank yellow"),
            ("wpkh([d34db33f/84h/0h/0h]xprv9s21ZrQH143K3QTDL4LXw2F7HEK3wJUD2nW2nRk4stbPy6cq3jPP", "qjiChkVvvNKmPGJxWUtg6LnF5kejMRNNU3TGtRBeJgk33yuGBxrMPHi/0/*)"),
            ("p2wpkh:5HueCGU8rMjxEXxiPuD5BDku4", "MkFqeZyd4dZ1jvhTVqvbTLvyTJ"),
            ("bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4\r\n0xe8f32e723decf4051aefac8e2c93c9c5", "b214313817cdb01a1494b917c8436b35"),
            // The first twelve words of the lists of BIP 39 in other languages, some with their accents apart.
            ("ábaco abdomen abeja abierto abogado abono ", "aborto abrazo abrir abuelo abuso acabar"),
            ("a\u{301}baco abdomen abeja abierto abogado abono ", "aborto abrazo abrir abuelo abuso acabar"),
            ("abaisser abandon abdiquer abeille abolir aborder ", "aboutir aboyer abrasif abreuver abriter abroger"),
            ("abaco abbaglio abbinato abete abisso abolire ", "abrasivo abrogato accadere accenno accusato acetone"),
            ("あいこくしん　あいさつ　あいだ　あおぞら　あかちゃん　あきる　", "あけがた　あける　あこがれる　あさい　あさひ　あしあと"),
            ("가격 가끔 가난 가능 가득 가르침 ", "가뭄 가방 가상 가슴 가운데 가을"),
            ("的 一 是 在 不 了 ", "有 和 人 这 中 大"),
            ("的一是在不了", "有和人这中大"),
        ] {
            let secret = format!("{first}{second}");
            for kind in KINDS {
                let said = check(kind, &secret).unwrap_err();
                assert!(said.contains("recovery words or a private key") && !said.contains(first), "{kind}: {said}");
            }
        }
        // An address isn't one of them, and nor is a short sentence or a slip in an address.
        for text in [
            "bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4",
            "BC1QW508D6QEJXTDG4Y5R3ZARVARY0C5XW7KV8F3T4",
            "bc1qrp33g0q5c5txsp9arysrx4k6zdkfs4nce4xj0gdcccefvpysxf3qccfmv3",
            "bc1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vqzk5jj0",
            "1BvBMSEYstWetqTFn5Au4m4GFg7xJaNVN2",
            "bc1qw508d6 qejxtdg4y5 r3zarvary0 c5xw7kv8f3 t4",
            "bc1q w508 d6qe jxtd g4y5 r3za rvar y0c5 xw7k v8f3 t4",
            "bc1p 0xlx vlhe mja6 c4dq v22u apct qupf hlxm 9h8z 3k2e 72q4 k9hc z7vq zk5j j0",
            "My address is bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4.",
            "bitcoin:bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4?amount=0.001&label=Payday%20Almanac",
            "Here is my Bitcoin address: bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4\nPlease send only Bitcoin to this address, and nothing else.",
            "This is the address where people can send something if the site saved them time.",
            "I will put the address here later, when the wallet has arrived and works.",
            "check this with the accountant before we give it to the readers",
        ] {
            assert_eq!(secret(text), Secret::Nothing, "{text}");
        }
        // Something else that is no address is told so quickly, however long it is.
        assert!(check("bitcoin", "https://example.org/address/bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4").unwrap_err().contains("it is a link"));
        assert!(check("bitcoin", &"3J98t1WpEZ73CNmQviecrnyiWrnqRhWNLy".repeat(3000)).unwrap_err().contains("too long"));
    }

    #[test]
    fn an_extended_public_key_is_never_an_address() {
        // The master public key of the first test vector of BIP 32.
        let key = "xpub661MyMwAqRbcFtXgS5sYJABqqG9YLmC4Q1Rdap9gSE8NqtwybGhePY2gZ29ESFjqJoCu1Rupje8YtGqsefD265TMg7usUDFdp6W1EGMcet8";
        for kind in KINDS {
            assert!(check(kind, key).unwrap_err().contains("extended public key"), "{kind}");
        }
        for wrapped in [key.replacen("xpub", "zpub", 1), key.replacen("xpub", "Zpub", 1), format!("wpkh([d34db33f/84h/0h/0h]{key}/0/*)"), format!("bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4\n{key}")] {
            assert!(check("bitcoin", &wrapped).unwrap_err().contains("extended public key"), "{wrapped}");
        }
    }

    #[test]
    fn bitcoin_base58() {
        assert_eq!(check("bitcoin", "1BvBMSEYstWetqTFn5Au4m4GFg7xJaNVN2").unwrap().form, "legacy (P2PKH)");
        assert_eq!(check("bitcoin", "1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa").unwrap().form, "legacy (P2PKH)");
        assert_eq!(check("bitcoin", "3J98t1WpEZ73CNmQviecrnyiWrnqRhWNLy").unwrap().form, "script hash (P2SH)");
        // One character changed.
        assert!(check("bitcoin", "1BvBMSEYstWetqTFn5Au4m4GFg7xJaNVN3").is_err());
        assert!(check("bitcoin", "1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNb").is_err());
        // Characters that base58 leaves out.
        assert!(check("bitcoin", "1BvBMSEYstWetqTFn5Au4m4GFg7xJaNVNO").is_err());
        assert!(check("bitcoin", "").is_err());
        assert!(check("bitcoin", "1").is_err());
    }

    #[test]
    fn bip173_and_bip350_vectors() {
        // Valid, from the two specifications.
        let valid = [
            ("BC1QW508D6QEJXTDG4Y5R3ZARVARY0C5XW7KV8F3T4", "native SegWit (P2WPKH)"),
            ("bc1qrp33g0q5c5txsp9arysrx4k6zdkfs4nce4xj0gdcccefvpysxf3qccfmv3", "native SegWit (P2WSH)"),
            ("bc1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vqzk5jj0", "Taproot (P2TR)"),
        ];
        let mut i = 0;
        while i < valid.len() {
            let checked = check("bitcoin", valid[i].0).unwrap();
            assert_eq!(checked.form, valid[i].1);
            assert_eq!(checked.address, valid[i].0.to_ascii_lowercase());
            assert!(checked.qr_text.starts_with("BITCOIN:BC1"));
            i += 1;
        }
        // Valid as SegWit, but of versions that nothing uses yet, so we refuse to publish them.
        assert!(segwit_decode("bc", "BC1SW50QGDZ25J").is_some());
        assert!(segwit_decode("bc", "bc1zw508d6qejxtdg4y5r3zarvaryvaxxpcs").is_some());
        assert!(check("bitcoin", "BC1SW50QGDZ25J").is_err());
        // Invalid, from the two specifications.
        let invalid = [
            "bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t5",
            "BC13W508D6QEJXTDG4Y5R3ZARVARY0C5XW7KN40WF2",
            "bc1rw5uspcuh",
            "bc10w508d6qejxtdg4y5r3zarvary0c5xw7kw508d6qejxtdg4y5r3zarvary0c5xw7kw5rljs90",
            "BC1QR508D6QEJXTDG4Y5R3ZARVARYV98GJ9P",
            "bc1zw508d6qejxtdg4y5r3zarvaryvqyzf3du",
            "bc1gmk9yu",
            "bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kemeawh",
            "BC1S0XLXVLHEMJA6C4DQV22UAPCTQUPFHLXM9H8Z3K2E72Q4K9HCZ7VQ54WELL",
            "bc1p38j9r5y49hruaue7wxjce0updqjuyyx0kh56v8s25huc6995vvpql3jow4",
            "BC130XLXVLHEMJA6C4DQV22UAPCTQUPFHLXM9H8Z3K2E72Q4K9HCZ7VQ7ZWS8R",
            "bc1pw5dgrnzv",
            "bc1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7v8n0nx0muaewav253zgeav",
            "BC1QR508D6QEJXTDG4Y5R3ZARVARYV98GJ9P",
            "bc1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7v07qwwzcrf",
            "bc1gmk9yu",
        ];
        let mut i = 0;
        while i < invalid.len() {
            assert!(segwit_decode("bc", invalid[i]).is_none(), "{} should be refused", invalid[i]);
            assert!(check("bitcoin", invalid[i]).is_err());
            i += 1;
        }
        // Mixed case, and a test network's address.
        assert!(check("bitcoin", "bc1qW508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4").is_err());
        assert!(check("bitcoin", "tb1qw508d6qejxtdg4y5r3zarvary0c5xw7kxpjzsx").is_err());
    }

    #[test]
    fn bech32_strings() {
        // Valid checksums from BIP-173 and BIP-350.
        assert_eq!(bech32_decode("A12UEL5L", 90).unwrap().2, Variant::Bech32);
        assert_eq!(bech32_decode("a12uel5l", 90).unwrap().2, Variant::Bech32);
        assert_eq!(bech32_decode("abcdef1qpzry9x8gf2tvdw0s3jn54khce6mua7lmqqqxw", 90).unwrap().1.len(), 32);
        assert_eq!(bech32_decode("A1LQFN3A", 90).unwrap().2, Variant::Bech32m);
        assert_eq!(bech32_decode("a1lqfn3a", 90).unwrap().2, Variant::Bech32m);
        assert_eq!(bech32_decode("abcdef1l7aum6echk45nj3s0wdvt2fg8x9yrzpqzd3ryx", 90).unwrap().0, "abcdef");
        // No separator, an empty prefix, a bad character, a bad checksum and mixed case.
        assert!(bech32_decode("pzry9x0s0muk", 90).is_none());
        assert!(bech32_decode("1pzry9x0s0muk", 90).is_none());
        assert!(bech32_decode("x1b4n0q5v", 90).is_none());
        assert!(bech32_decode("A1G7SGD8", 90).is_none());
        assert!(bech32_decode("A12UEL5l", 90).is_none());
    }

    #[test]
    fn ethereum_checksums() {
        // From EIP-55.
        let valid = [
            "0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed",
            "0xfB6916095ca1df60bB79Ce92cE3Ea74c37c5d359",
            "0xdbF03B407c01E7cD3CBea99509d93f8DDDC8C6FB",
            "0xD1220A0cf47c7B9Be7A2E6BA89F429762e7b9aDb",
            "0x52908400098527886E0F7030069857D2E4169EE7",
            "0xde709f2102306220921060314715629080e2fb77",
        ];
        let mut i = 0;
        while i < valid.len() {
            assert_eq!(check("ethereum", valid[i]).unwrap().address, valid[i]);
            i += 1;
        }
        // One capital changed, no checksum at all, and a bad length.
        assert!(check("ethereum", "0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAeD").is_err());
        let plain = check("ethereum", "0x5aaeb6053f3e94c9b9a09f33669435e7ef1beaed").unwrap_err();
        assert!(plain.contains("0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed"));
        assert!(check("ethereum", "0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAe").is_err());
        assert!(check("ethereum", "5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed00").is_err());
    }

    #[test]
    fn lightning_forms() {
        assert_eq!(check("lightning", "tips@example.com").unwrap().uri, "lightning:tips@example.com");
        assert!(check("lightning", "Tips@example.com").is_err());
        assert!(check("lightning", "tips@localhost").is_err());
        assert!(check("lightning", "tips@example.123").is_err());
        assert!(check("lightning", "tips").is_err());
        assert!(check("lightning", "lnbc1pvjluezsp5zyg3zyg3zyg3zyg3").is_err());
        // The example of LUD-01.
        let lnurl = "LNURL1DP68GURN8GHJ7UM9WFMXJCM99E3K7MF0V9CXJ0M385EKVCENXC6R2C35XVUKXEFCV5MKVV34X5EKZD3EV56NYD3HXQURZEPEXEJXXEPNXSCRVWFNV9NXZCN9XQ6XYEFHVGCXXCMYXYMNSERXFQ5FNS";
        let checked = check("lightning", lnurl).unwrap();
        assert_eq!(checked.form, "LNURL-pay");
        assert!(checked.qr_text.starts_with("LIGHTNING:LNURL1"));
        let mut broken = String::from(lnurl);
        broken.pop();
        broken.push('Q');
        assert!(check("lightning", &broken).is_err());
    }

    #[test]
    fn hosts() {
        assert!(is_host("example.com"));
        assert!(is_host("a-b.example.co"));
        assert!(!is_host("example"));
        assert!(!is_host("-a.example.com"));
        assert!(!is_host("a..com"));
        assert!(!is_host("Example.com"));
        assert!(!is_host("1.2.3.4"));
    }

    #[test]
    fn refuses_spaces_and_unknown_kinds() {
        assert!(check("bitcoin", " 1BvBMSEYstWetqTFn5Au4m4GFg7xJaNVN2").is_err());
        assert!(check("bitcoin", "1BvBMSEYstWetqTFn5Au4m4GFg7xJaNVN2\n").is_err());
        assert!(check("dogecoin", "D7Y55r6Yoc1G8EECxkQ6SuSjTgGJJ7M6yD").is_err());
        assert!(check("Bitcoin", "1BvBMSEYstWetqTFn5Au4m4GFg7xJaNVN2").unwrap_err().starts_with("'Bitcoin' isn't one of the kinds, which are bitcoin, "));
        // What a wallet's share button gives is refused with a reason that says what to do.
        for link in ["bitcoin:bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4", "BITCOIN:BC1QW508D6QEJXTDG4Y5R3ZARVARY0C5XW7KV8F3T4?amount=0.001"] {
            assert!(check("bitcoin", link).unwrap_err().starts_with("it is a wallet's link; give the address alone"));
        }
        assert!(check("bitcoin", "bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t5").unwrap_err().contains("copy it from the wallet again"));
        assert!(check("bitcoin", "1BvBMSEYstWetqTFn5Au4m4GFg7xJaNVN3").unwrap_err().contains("copy it from the wallet again"));
        for other in ["0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed", "ltc1qw508d6qejxtdg4y5r3zarvary0c5xw7kgmn4n9", "tips@example.com", "bitcoin-address.txt"] {
            assert_eq!(check("bitcoin", other).unwrap_err(), "it isn't a Bitcoin address, which starts with bc1, 1 or 3");
        }
    }

    #[test]
    fn silent_payment_addresses() {
        // From BIP 352's published test vectors.
        let published = [
            "sp1qqgste7k9hx0qftg6qmwlkqtwuy6cycyavzmzj85c6qdfhjdpdjtdgqjuexzk6murw56suy3e0rd2cgqvycxttddwsvgxe2usfpxumr70xc9pkqwv",
            "sp1qqgrz6j0lcqnc04vxccydl0kpsj4frfje0ktmgcl2t346hkw30226xqupawdf48k8882j0strrvcmgg2kdawz53a54dd376ngdhak364hzcmynqtn",
            "sp1qqgste7k9hx0qftg6qmwlkqtwuy6cycyavzmzj85c6qdfhjdpdjtdgqaxww2fnhrx05cghth75n0qcj59e3e2anscr0q9wyknjxtxycg07y3pevyj",
        ];
        for address in published {
            let checked = check("silent-payment", address).unwrap();
            assert_eq!(checked.address, address);
            assert_eq!(checked.uri, format!("bitcoin:?sp={address}"));
            assert_eq!(checked.form, "silent payment (BIP 352), reusable");
            // The same in capitals is the same address.
            assert_eq!(check("silent-payment", &address.to_ascii_uppercase()).unwrap().address, address);
            // One changed character breaks the checksum.
            let changed = address.replace("qqg", "qqf");
            assert!(check("silent-payment", &changed).is_err(), "{changed}");
        }
        // An ordinary address isn't one, and neither kind passes as the other.
        assert!(check("silent-payment", "bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq").is_err());
        assert!(check("bitcoin", published[0]).is_err());
        assert!(check("silent-payment", "tsp1qqgste7k9hx0qftg6qmwlkqtwuy6cycyavzmzj85c6qdfhjdpdjtdgqjuexzk6murw56suy3e0rd2cgqvycxttddwsvgxe2usfpxumr70xc9pkqwv").unwrap_err().contains("test network"));
    }
}
