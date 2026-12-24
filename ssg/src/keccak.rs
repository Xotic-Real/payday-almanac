//! Keccak-256 with the original padding, which Ethereum's and Monero's address checksums use.
//! (SHA3-256 differs only in its padding byte.)

const ROUND: [u64; 24] = [
    0x0000000000000001, 0x0000000000008082, 0x800000000000808a, 0x8000000080008000,
    0x000000000000808b, 0x0000000080000001, 0x8000000080008081, 0x8000000000008009,
    0x000000000000008a, 0x0000000000000088, 0x0000000080008009, 0x000000008000000a,
    0x000000008000808b, 0x800000000000008b, 0x8000000000008089, 0x8000000000008003,
    0x8000000000008002, 0x8000000000000080, 0x000000000000800a, 0x800000008000000a,
    0x8000000080008081, 0x8000000000008080, 0x0000000080000001, 0x8000000080008008,
];

const ROTATION: [u32; 24] = [1, 3, 6, 10, 15, 21, 28, 36, 45, 55, 2, 14, 27, 41, 56, 8, 25, 43, 62, 18, 39, 61, 20, 44];

const LANE: [usize; 24] = [10, 7, 11, 17, 18, 3, 5, 16, 8, 21, 24, 4, 15, 23, 19, 13, 12, 2, 20, 14, 22, 9, 6, 1];

/// The rate in bytes of Keccak-256: 1600 bits of state less twice the digest's 256.
const RATE: usize = 136;

fn permute(state: &mut [u64; 25]) {
    let mut round = 0;
    while round < 24 {
        let mut column = [0u64; 5];
        let mut x = 0;
        while x < 5 {
            column[x] = state[x] ^ state[x + 5] ^ state[x + 10] ^ state[x + 15] ^ state[x + 20];
            x += 1;
        }
        let mut x = 0;
        while x < 5 {
            let mix = column[(x + 4) % 5] ^ column[(x + 1) % 5].rotate_left(1);
            let mut y = 0;
            while y < 25 {
                state[y + x] ^= mix;
                y += 5;
            }
            x += 1;
        }
        let mut carried = state[1];
        let mut i = 0;
        while i < 24 {
            let lane = LANE[i];
            let next = state[lane];
            state[lane] = carried.rotate_left(ROTATION[i]);
            carried = next;
            i += 1;
        }
        let mut y = 0;
        while y < 25 {
            let mut row = [0u64; 5];
            let mut x = 0;
            while x < 5 {
                row[x] = state[y + x];
                x += 1;
            }
            let mut x = 0;
            while x < 5 {
                state[y + x] = row[x] ^ (!row[(x + 1) % 5] & row[(x + 2) % 5]);
                x += 1;
            }
            y += 5;
        }
        state[0] ^= ROUND[round];
        round += 1;
    }
}

fn absorb(state: &mut [u64; 25], block: &[u8]) {
    let mut i = 0;
    while i < RATE / 8 {
        let mut lane = 0u64;
        let mut byte = 0;
        while byte < 8 {
            lane |= (block[8 * i + byte] as u64) << (8 * byte as u32);
            byte += 1;
        }
        state[i] ^= lane;
        i += 1;
    }
    permute(state);
}

/// The Keccak-256 digest of `bytes`.
pub fn digest(bytes: &[u8]) -> [u8; 32] {
    let mut state = [0u64; 25];
    let mut start = 0;
    while start + RATE <= bytes.len() {
        absorb(&mut state, &bytes[start..start + RATE]);
        start += RATE;
    }
    let mut last = [0u8; RATE];
    let mut i = 0;
    while start + i < bytes.len() {
        last[i] = bytes[start + i];
        i += 1;
    }
    last[i] ^= 0x01;
    last[RATE - 1] ^= 0x80;
    absorb(&mut state, &last);
    let mut out = [0u8; 32];
    let mut i = 0;
    while i < 32 {
        out[i] = (state[i / 8] >> (8 * (i % 8) as u32)) as u8;
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sha256::hex;

    #[test]
    fn known_digests() {
        assert_eq!(hex(&digest(b"")), "c5d2460186f7233c927e7db2dcc703c0e500b653ca82273b7bfad8045d85a470");
        assert_eq!(hex(&digest(b"abc")), "4e03657aea45a94fc7d47ba826c8d667c0d1e6e33a64a036ec44f58fa12d6c45");
    }

    #[test]
    fn around_a_block() {
        // 135 bytes leave room for one byte of padding, which then holds both of its bits. 136 fill a block.
        let text = [b'a'; 300];
        assert_eq!(hex(&digest(&text[..135])), "34367dc248bbd832f4e3e69dfaac2f92638bd0bbd18f2912ba4ef454919cf446");
        assert_eq!(hex(&digest(&text[..136])), "a6c4d403279fe3e0af03729caada8374b5ca54d8065329a3ebcaeb4b60aa386e");
        assert_eq!(hex(&digest(&text[..137])), "d869f639c7046b4929fc92a4d988a8b22c55fbadb802c0c66ebcd484f1915f39");
        assert_eq!(hex(&digest(&text)), "5b7e0e47a96f32a88b4f14ca177982790807c40e1a105742ba0fc1babe1ef826");
    }
}
