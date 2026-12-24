// A QR Code generator (ISO/IEC 18004, model 2, byte mode), written from the standard's rules.
// It turns a payment address or a link into an SVG while the site is built, so a page can show a
// scannable code without any script, image service or third-party request.

/// Error correction levels, from least to most redundancy.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Level {
    Low,
    Medium,
    Quartile,
    High,
}

fn level_index(level: Level) -> usize {
    match level {
        Level::Low => 0,
        Level::Medium => 1,
        Level::Quartile => 2,
        Level::High => 3,
    }
}

fn format_bits(level: Level) -> u32 {
    match level {
        Level::Low => 1,
        Level::Medium => 0,
        Level::Quartile => 3,
        Level::High => 2,
    }
}

// Error correction codewords in each block, by level and then by version (1 to 40).
const ECC_PER_BLOCK: [[u8; 40]; 4] = [
    [
        7, 10, 15, 20, 26, 18, 20, 24, 30, 18, 20, 24, 26, 30, 22, 24, 28, 30, 28, 28, 28, 28, 30, 30, 26, 28, 30, 30,
        30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30,
    ],
    [
        10, 16, 26, 18, 24, 16, 18, 22, 22, 26, 30, 22, 22, 24, 24, 28, 28, 26, 26, 26, 26, 28, 28, 28, 28, 28, 28, 28,
        28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28,
    ],
    [
        13, 22, 18, 26, 18, 24, 18, 22, 20, 24, 28, 26, 24, 20, 30, 24, 28, 28, 26, 30, 28, 30, 30, 30, 30, 28, 30, 30,
        30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30,
    ],
    [
        17, 28, 22, 16, 22, 28, 26, 26, 24, 28, 24, 28, 22, 24, 24, 30, 28, 28, 26, 28, 30, 24, 30, 30, 30, 30, 30, 30,
        30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30,
    ],
];

// The number of error correction blocks, by level and then by version (1 to 40).
const BLOCKS: [[u8; 40]; 4] = [
    [
        1, 1, 1, 1, 1, 2, 2, 2, 2, 4, 4, 4, 4, 4, 6, 6, 6, 6, 7, 8, 8, 9, 9, 10, 12, 12, 12, 13, 14, 15, 16, 17, 18, 19,
        19, 20, 21, 22, 24, 25,
    ],
    [
        1, 1, 1, 2, 2, 4, 4, 4, 5, 5, 5, 8, 9, 9, 10, 10, 11, 13, 14, 16, 17, 17, 18, 20, 21, 23, 25, 26, 28, 29, 31, 33,
        35, 37, 38, 40, 43, 45, 47, 49,
    ],
    [
        1, 1, 2, 2, 4, 4, 6, 6, 8, 8, 8, 10, 12, 16, 12, 17, 16, 18, 21, 20, 23, 23, 25, 27, 29, 34, 34, 35, 38, 40, 43,
        45, 48, 51, 53, 56, 59, 62, 65, 68,
    ],
    [
        1, 1, 2, 4, 4, 4, 5, 6, 8, 8, 11, 11, 16, 16, 18, 16, 19, 21, 25, 25, 25, 34, 30, 32, 35, 37, 40, 42, 45, 48, 51,
        54, 57, 60, 63, 66, 70, 74, 77, 81,
    ],
];

/// A finished symbol: `size` modules on each side, where `true` is a dark module.
#[derive(Debug, Clone, PartialEq)]
pub struct Qr {
    pub version: usize,
    pub size: usize,
    pub mask: usize,
    pub level: Level,
    modules: Vec<bool>,
}

impl Qr {
    pub fn is_dark(&self, x: usize, y: usize) -> bool {
        x < self.size && y < self.size && self.modules[y * self.size + x]
    }
}

/// The number of modules that carry data and error correction in a version, after the finder,
/// timing, alignment, format and version patterns are taken away.
fn raw_data_modules(version: usize) -> usize {
    let mut result = (16 * version + 128) * version + 64;
    if version >= 2 {
        let align = version / 7 + 2;
        result -= (25 * align - 10) * align - 55;
        if version >= 7 {
            result -= 36;
        }
    }
    result
}

fn data_codewords(version: usize, level: Level) -> usize {
    let index = level_index(level);
    raw_data_modules(version) / 8 - (ECC_PER_BLOCK[index][version - 1] as usize) * (BLOCKS[index][version - 1] as usize)
}

/// The row and column positions of the alignment patterns' centres.
fn alignment_positions(version: usize) -> Vec<usize> {
    if version == 1 {
        return Vec::new();
    }
    let count = version / 7 + 2;
    let step = if version == 32 { 26 } else { (version * 4 + count * 2 + 1) / (count * 2 - 2) * 2 };
    let size = version * 4 + 17;
    let mut positions = vec![0usize; count];
    positions[0] = 6;
    let mut position = size - 7;
    let mut index = count - 1;
    while index >= 1 {
        positions[index] = position;
        if index > 1 {
            position -= step;
        }
        index -= 1;
    }
    positions
}

// Arithmetic in the field GF(2^8) with the polynomial x^8 + x^4 + x^3 + x^2 + 1.
fn field_multiply(x: u8, y: u8) -> u8 {
    let mut z: u32 = 0;
    let mut bit = 8;
    while bit > 0 {
        bit -= 1;
        z = (z << 1) ^ ((z >> 7) * 0x11D);
        z ^= (((y as u32) >> bit) & 1) * (x as u32);
    }
    (z & 0xFF) as u8
}

/// The Reed-Solomon generator polynomial of a degree, without its leading 1.
fn generator(degree: usize) -> Vec<u8> {
    let mut result = vec![0u8; degree];
    result[degree - 1] = 1;
    let mut root: u8 = 1;
    let mut round = 0;
    while round < degree {
        let mut index = 0;
        while index < degree {
            result[index] = field_multiply(result[index], root);
            if index + 1 < degree {
                result[index] ^= result[index + 1];
            }
            index += 1;
        }
        root = field_multiply(root, 2);
        round += 1;
    }
    result
}

/// The error correction codewords for one block of data.
fn remainder(data: &[u8], divisor: &[u8]) -> Vec<u8> {
    let mut result = vec![0u8; divisor.len()];
    for &byte in data {
        let factor = byte ^ result[0];
        result.remove(0);
        result.push(0);
        let mut index = 0;
        while index < divisor.len() {
            result[index] ^= field_multiply(divisor[index], factor);
            index += 1;
        }
    }
    result
}

/// Splits the data into blocks, adds error correction to each and interleaves them.
fn add_error_correction(data: &[u8], version: usize, level: Level) -> Vec<u8> {
    let index = level_index(level);
    let block_count = BLOCKS[index][version - 1] as usize;
    let ecc_len = ECC_PER_BLOCK[index][version - 1] as usize;
    let raw_codewords = raw_data_modules(version) / 8;
    let short_blocks = block_count - raw_codewords % block_count;
    let short_len = raw_codewords / block_count;

    let divisor = generator(ecc_len);
    let mut blocks: Vec<Vec<u8>> = Vec::new();
    let mut offset = 0;
    let mut block = 0;
    while block < block_count {
        let data_len = short_len - ecc_len + if block < short_blocks { 0 } else { 1 };
        let mut codewords: Vec<u8> = Vec::new();
        let mut position = 0;
        while position < data_len {
            codewords.push(data[offset + position]);
            position += 1;
        }
        offset += data_len;
        let ecc = remainder(&codewords, &divisor);
        if block < short_blocks {
            codewords.push(0); // A placeholder, skipped below, so that every block has one length.
        }
        for byte in ecc {
            codewords.push(byte);
        }
        blocks.push(codewords);
        block += 1;
    }

    let mut result: Vec<u8> = Vec::with_capacity(raw_codewords);
    let mut position = 0;
    while position < short_len + 1 {
        let mut block = 0;
        while block < block_count {
            if position != short_len - ecc_len || block >= short_blocks {
                result.push(blocks[block][position]);
            }
            block += 1;
        }
        position += 1;
    }
    result
}

fn bit(bits: u32, index: usize) -> bool {
    ((bits >> index) & 1) != 0
}

struct Grid {
    size: usize,
    modules: Vec<bool>,
    is_function: Vec<bool>,
}

impl Grid {
    fn new(size: usize) -> Grid {
        Grid { size, modules: vec![false; size * size], is_function: vec![false; size * size] }
    }

    fn get(&self, x: usize, y: usize) -> bool {
        self.modules[y * self.size + x]
    }

    fn set_function(&mut self, x: usize, y: usize, dark: bool) {
        self.modules[y * self.size + x] = dark;
        self.is_function[y * self.size + x] = true;
    }

    /// A finder pattern with its light separator, centred at (cx, cy). Parts off the grid are skipped.
    fn draw_finder(&mut self, cx: usize, cy: usize) {
        let size = self.size as i64;
        let mut dy: i64 = -4;
        while dy <= 4 {
            let mut dx: i64 = -4;
            while dx <= 4 {
                let x = cx as i64 + dx;
                let y = cy as i64 + dy;
                if x >= 0 && x < size && y >= 0 && y < size {
                    let distance = if dx.abs() > dy.abs() { dx.abs() } else { dy.abs() };
                    self.set_function(x as usize, y as usize, distance != 2 && distance != 4);
                }
                dx += 1;
            }
            dy += 1;
        }
    }

    fn draw_alignment(&mut self, cx: usize, cy: usize) {
        let mut dy: i64 = -2;
        while dy <= 2 {
            let mut dx: i64 = -2;
            while dx <= 2 {
                let distance = if dx.abs() > dy.abs() { dx.abs() } else { dy.abs() };
                self.set_function((cx as i64 + dx) as usize, (cy as i64 + dy) as usize, distance != 1);
                dx += 1;
            }
            dy += 1;
        }
    }

    fn draw_format(&mut self, level: Level, mask: usize) {
        let data = (format_bits(level) << 3) | (mask as u32);
        let mut rem = data;
        let mut round = 0;
        while round < 10 {
            rem = (rem << 1) ^ ((rem >> 9) * 0x537);
            round += 1;
        }
        let bits = ((data << 10) | rem) ^ 0x5412;
        let size = self.size;

        // The first copy, around the top left finder.
        let mut index = 0;
        while index <= 5 {
            self.set_function(8, index, bit(bits, index));
            index += 1;
        }
        self.set_function(8, 7, bit(bits, 6));
        self.set_function(8, 8, bit(bits, 7));
        self.set_function(7, 8, bit(bits, 8));
        index = 9;
        while index < 15 {
            self.set_function(14 - index, 8, bit(bits, index));
            index += 1;
        }

        // The second copy, split between the other two finders.
        index = 0;
        while index < 8 {
            self.set_function(size - 1 - index, 8, bit(bits, index));
            index += 1;
        }
        index = 8;
        while index < 15 {
            self.set_function(8, size - 15 + index, bit(bits, index));
            index += 1;
        }
        self.set_function(8, size - 8, true); // Always dark.
    }

    fn draw_version(&mut self, version: usize) {
        if version < 7 {
            return;
        }
        let mut rem = version as u32;
        let mut round = 0;
        while round < 12 {
            rem = (rem << 1) ^ ((rem >> 11) * 0x1F25);
            round += 1;
        }
        let bits = ((version as u32) << 12) | rem;
        let size = self.size;
        let mut index = 0;
        while index < 18 {
            let dark = ((bits >> index) & 1) != 0;
            let a = size - 11 + index % 3;
            let b = index / 3;
            self.set_function(a, b, dark);
            self.set_function(b, a, dark);
            index += 1;
        }
    }

    fn draw_function_patterns(&mut self, version: usize, level: Level) {
        let size = self.size;
        let mut index = 0;
        while index < size {
            self.set_function(6, index, index % 2 == 0);
            self.set_function(index, 6, index % 2 == 0);
            index += 1;
        }

        self.draw_finder(3, 3);
        self.draw_finder(size - 4, 3);
        self.draw_finder(3, size - 4);

        let positions = alignment_positions(version);
        let count = positions.len();
        let mut i = 0;
        while i < count {
            let mut j = 0;
            while j < count {
                // The three corners that hold finder patterns get no alignment pattern.
                let in_corner = (i == 0 && j == 0) || (i == 0 && j == count - 1) || (i == count - 1 && j == 0);
                if !in_corner {
                    self.draw_alignment(positions[i], positions[j]);
                }
                j += 1;
            }
            i += 1;
        }

        self.draw_format(level, 0); // Reserves the modules. The real mask is written later.
        self.draw_version(version);
    }

    /// Places the codewords in the zigzag order, in the modules that no function pattern uses.
    fn draw_codewords(&mut self, data: &[u8]) {
        let size = self.size;
        let total_bits = data.len() * 8;
        let mut bit_index = 0;
        let mut right = size as i64 - 1;
        while right >= 1 {
            if right == 6 {
                right = 5;
            }
            let mut vert = 0;
            while vert < size {
                let mut j = 0;
                while j < 2 {
                    let x = (right - j) as usize;
                    let upward = ((right + 1) & 2) == 0;
                    let y = if upward { size - 1 - vert } else { vert };
                    if !self.is_function[y * size + x] && bit_index < total_bits {
                        let byte = data[bit_index >> 3];
                        self.modules[y * size + x] = ((byte >> (7 - (bit_index & 7))) & 1) != 0;
                        bit_index += 1;
                    }
                    j += 1;
                }
                vert += 1;
            }
            right -= 2;
        }
    }

    fn apply_mask(&mut self, mask: usize) {
        let size = self.size;
        let mut y = 0;
        while y < size {
            let mut x = 0;
            while x < size {
                let invert = match mask {
                    0 => (x + y) % 2 == 0,
                    1 => y % 2 == 0,
                    2 => x % 3 == 0,
                    3 => (x + y) % 3 == 0,
                    4 => (x / 3 + y / 2) % 2 == 0,
                    5 => x * y % 2 + x * y % 3 == 0,
                    6 => (x * y % 2 + x * y % 3) % 2 == 0,
                    _ => ((x + y) % 2 + x * y % 3) % 2 == 0,
                };
                if invert && !self.is_function[y * size + x] {
                    self.modules[y * size + x] = !self.modules[y * size + x];
                }
                x += 1;
            }
            y += 1;
        }
    }

    /// The standard's penalty score. A lower score is easier for a scanner to read.
    fn penalty(&self) -> usize {
        let size = self.size;
        let mut result = 0;

        // Runs of one colour, and finder-like patterns, in each row and then each column.
        let mut pass = 0;
        while pass < 2 {
            let mut a = 0;
            while a < size {
                let mut run_color = false;
                let mut run = 0;
                let mut history = [0usize; 7];
                let mut b = 0;
                while b < size {
                    let dark = if pass == 0 { self.get(b, a) } else { self.get(a, b) };
                    if dark == run_color {
                        run += 1;
                        if run == 5 {
                            result += 3;
                        } else if run > 5 {
                            result += 1;
                        }
                    } else {
                        add_history(run, &mut history, size);
                        if !run_color {
                            result += count_patterns(&history) * 40;
                        }
                        run_color = dark;
                        run = 1;
                    }
                    b += 1;
                }
                result += terminate_and_count(run_color, run, &mut history, size) * 40;
                a += 1;
            }
            pass += 1;
        }

        // Blocks of two by two in one colour.
        let mut y = 0;
        while y + 1 < size {
            let mut x = 0;
            while x + 1 < size {
                let color = self.get(x, y);
                if color == self.get(x + 1, y) && color == self.get(x, y + 1) && color == self.get(x + 1, y + 1) {
                    result += 3;
                }
                x += 1;
            }
            y += 1;
        }

        // The balance of dark and light.
        let mut dark = 0;
        for &module in &self.modules {
            if module {
                dark += 1;
            }
        }
        let total = size * size;
        let difference = if dark * 20 >= total * 10 { dark * 20 - total * 10 } else { total * 10 - dark * 20 };
        let k = (difference + total - 1) / total;
        result += (if k > 0 { k - 1 } else { 0 }) * 10;
        result
    }
}

fn add_history(run: usize, history: &mut [usize; 7], size: usize) {
    let mut current = run;
    if history[0] == 0 {
        current += size; // A light border lies before the first run of a line.
    }
    let mut index = 6;
    while index > 0 {
        history[index] = history[index - 1];
        index -= 1;
    }
    history[0] = current;
}

/// Counts the finder-like patterns (1:1:3:1:1 with light on a side) that end at the last run.
fn count_patterns(history: &[usize; 7]) -> usize {
    let n = history[1];
    let core = n > 0 && history[2] == n && history[3] == n * 3 && history[4] == n && history[5] == n;
    let mut count = 0;
    if core && history[0] >= n * 4 && history[6] >= n {
        count += 1;
    }
    if core && history[6] >= n * 4 && history[0] >= n {
        count += 1;
    }
    count
}

fn terminate_and_count(run_color: bool, run: usize, history: &mut [usize; 7], size: usize) -> usize {
    let mut current = run;
    if run_color {
        add_history(current, history, size);
        current = 0;
    }
    current += size; // A light border lies after the last run of a line.
    add_history(current, history, size);
    count_patterns(history)
}

struct Bits {
    bytes: Vec<u8>,
    len: usize,
}

impl Bits {
    fn push(&mut self, value: u32, count: usize) {
        let mut index = count;
        while index > 0 {
            index -= 1;
            if self.len % 8 == 0 {
                self.bytes.push(0);
            }
            if ((value >> index) & 1) != 0 {
                let last = self.bytes.len() - 1;
                self.bytes[last] |= 0x80 >> (self.len % 8);
            }
            self.len += 1;
        }
    }
}

/// The largest number of bytes that byte mode can hold in a version at a level.
pub fn capacity(version: usize, level: Level) -> usize {
    let count_bits = if version <= 9 { 8 } else { 16 };
    let bits = data_codewords(version, level) * 8;
    if bits < 4 + count_bits {
        0
    } else {
        (bits - 4 - count_bits) / 8
    }
}

/// The 45 characters of alphanumeric mode, each at its value.
const ALPHANUMERIC: &[u8; 45] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:";

fn alphanumeric_value(byte: u8) -> Option<u32> {
    let mut i = 0;
    while i < 45 {
        if ALPHANUMERIC[i] == byte {
            return Some(i as u32);
        }
        i += 1;
    }
    None
}

/// Whether alphanumeric mode can hold these bytes, which makes a smaller symbol than byte mode does.
pub fn is_alphanumeric(data: &[u8]) -> bool {
    let mut i = 0;
    while i < data.len() {
        if alphanumeric_value(data[i]).is_none() {
            return false;
        }
        i += 1;
    }
    !data.is_empty()
}

/// The bits that the mode, the count and the data take in a symbol of this version.
fn payload_bits(length: usize, alphanumeric: bool, version: usize) -> usize {
    if alphanumeric {
        let count_bits = if version <= 9 {
            9
        } else if version <= 26 {
            11
        } else {
            13
        };
        4 + count_bits + 11 * (length / 2) + 6 * (length % 2)
    } else {
        let count_bits = if version <= 9 { 8 } else { 16 };
        4 + count_bits + 8 * length
    }
}

/// Encodes bytes as the smallest symbol that holds them at `level` or better.
/// It uses alphanumeric mode when every byte allows it, and byte mode otherwise.
/// It gives `None` when they are too long for the largest symbol.
pub fn encode(data: &[u8], level: Level) -> Option<Qr> {
    let alphanumeric = is_alphanumeric(data);
    let mut version = 1;
    while version <= 40 && data_codewords(version, level) * 8 < payload_bits(data.len(), alphanumeric, version) {
        version += 1;
    }
    if version > 40 {
        return None;
    }

    // Use a stronger level if the data still fits in the same version.
    let mut level = level;
    for stronger in [Level::Medium, Level::Quartile, Level::High] {
        if level_index(stronger) > level_index(level)
            && data_codewords(version, stronger) * 8 >= payload_bits(data.len(), alphanumeric, version)
        {
            level = stronger;
        }
    }

    let mut bits = Bits { bytes: Vec::new(), len: 0 };
    if alphanumeric {
        let count_bits = if version <= 9 {
            9
        } else if version <= 26 {
            11
        } else {
            13
        };
        bits.push(2, 4);
        bits.push(data.len() as u32, count_bits);
        let mut i = 0;
        while i + 1 < data.len() {
            let first = alphanumeric_value(data[i]).unwrap_or(0);
            let second = alphanumeric_value(data[i + 1]).unwrap_or(0);
            bits.push(first * 45 + second, 11);
            i += 2;
        }
        if i < data.len() {
            bits.push(alphanumeric_value(data[i]).unwrap_or(0), 6);
        }
    } else {
        let count_bits = if version <= 9 { 8 } else { 16 };
        bits.push(4, 4);
        bits.push(data.len() as u32, count_bits);
        for &byte in data {
            bits.push(byte as u32, 8);
        }
    }

    let capacity_bits = data_codewords(version, level) * 8;
    let terminator = if capacity_bits - bits.len < 4 { capacity_bits - bits.len } else { 4 };
    bits.push(0, terminator);
    let to_byte = (8 - bits.len % 8) % 8;
    bits.push(0, to_byte);
    let mut pad: u32 = 0xEC;
    while bits.bytes.len() < capacity_bits / 8 {
        bits.push(pad, 8);
        pad ^= 0xEC ^ 0x11;
    }

    let codewords = add_error_correction(&bits.bytes, version, level);
    let size = version * 4 + 17;
    let mut grid = Grid::new(size);
    grid.draw_function_patterns(version, level);
    grid.draw_codewords(&codewords);

    let mut best_mask = 0;
    let mut best_penalty = usize::MAX;
    let mut mask = 0;
    while mask < 8 {
        grid.apply_mask(mask);
        grid.draw_format(level, mask);
        let penalty = grid.penalty();
        if penalty < best_penalty {
            best_penalty = penalty;
            best_mask = mask;
        }
        grid.apply_mask(mask); // Masking twice undoes it.
        mask += 1;
    }
    grid.apply_mask(best_mask);
    grid.draw_format(level, best_mask);

    Some(Qr { version, size, mask: best_mask, level, modules: grid.modules })
}

/// The symbol as one SVG path, in units of one module, with a quiet zone of `border` modules.
/// Each run of dark modules in a row becomes one rectangle.
pub fn svg_path(qr: &Qr, border: usize) -> String {
    let mut path = String::new();
    let mut y = 0;
    while y < qr.size {
        let mut x = 0;
        while x < qr.size {
            if qr.is_dark(x, y) {
                let start = x;
                while x < qr.size && qr.is_dark(x, y) {
                    x += 1;
                }
                let run = x - start;
                path.push_str(&format!("M{},{}h{}v1h-{}z", start + border, y + border, run, run));
            } else {
                x += 1;
            }
        }
        y += 1;
    }
    path
}

/// A complete, self-contained SVG image of the symbol.
pub fn svg(qr: &Qr, border: usize, label: &str) -> String {
    let side = qr.size + border * 2;
    let mut out = String::new();
    out.push_str(&format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {side} {side}\" role=\"img\" aria-label=\"{}\" shape-rendering=\"crispEdges\">",
        crate::escape::html(label)
    ));
    out.push_str(&format!("<rect width=\"{side}\" height=\"{side}\" fill=\"#fff\"/>"));
    out.push_str("<path fill=\"#000\" d=\"");
    out.push_str(&svg_path(qr, border));
    out.push_str("\"/></svg>");
    out
}

/// The symbol as rows of `#` and `.`, for tests and for comparing with other implementations.
pub fn text(qr: &Qr) -> String {
    let mut out = String::with_capacity((qr.size + 1) * qr.size);
    let mut y = 0;
    while y < qr.size {
        let mut x = 0;
        while x < qr.size {
            out.push(if qr.is_dark(x, y) { '#' } else { '.' });
            x += 1;
        }
        out.push('\n');
        y += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_capacities_match_the_standard() {
        // Byte-mode capacities from the standard's table 7.
        assert_eq!(capacity(1, Level::Low), 17);
        assert_eq!(capacity(1, Level::Medium), 14);
        assert_eq!(capacity(1, Level::Quartile), 11);
        assert_eq!(capacity(1, Level::High), 7);
        assert_eq!(capacity(2, Level::Medium), 26);
        assert_eq!(capacity(5, Level::Quartile), 60);
        assert_eq!(capacity(9, Level::Low), 230);
        assert_eq!(capacity(10, Level::Low), 271);
        assert_eq!(capacity(10, Level::Medium), 213);
        assert_eq!(capacity(20, Level::Medium), 666);
        assert_eq!(capacity(27, Level::High), 625);
        assert_eq!(capacity(40, Level::Low), 2953);
        assert_eq!(capacity(40, Level::Medium), 2331);
        assert_eq!(capacity(40, Level::Quartile), 1663);
        assert_eq!(capacity(40, Level::High), 1273);
    }

    #[test]
    fn raw_modules() {
        assert_eq!(raw_data_modules(1), 208);
        assert_eq!(raw_data_modules(2), 359);
        assert_eq!(raw_data_modules(7), 1568);
        assert_eq!(raw_data_modules(40), 29648);
    }

    #[test]
    fn alignment_pattern_positions() {
        assert_eq!(alignment_positions(1), Vec::<usize>::new());
        assert_eq!(alignment_positions(2), vec![6, 18]);
        assert_eq!(alignment_positions(7), vec![6, 22, 38]);
        assert_eq!(alignment_positions(14), vec![6, 26, 46, 66]);
        assert_eq!(alignment_positions(32), vec![6, 34, 60, 86, 112, 138]);
        assert_eq!(alignment_positions(36), vec![6, 24, 50, 76, 102, 128, 154]);
        assert_eq!(alignment_positions(40), vec![6, 30, 58, 86, 114, 142, 170]);
    }

    #[test]
    fn field_arithmetic() {
        assert_eq!(field_multiply(0, 7), 0);
        assert_eq!(field_multiply(1, 7), 7);
        assert_eq!(field_multiply(2, 0x80), 0x1D);
        assert_eq!(field_multiply(0x53, 0xCA), 0x8F);
    }

    #[test]
    fn reed_solomon_of_the_standard_example() {
        // The data codewords of "01234567" in version 1-M, from the standard's annex.
        let data = [0x10, 0x20, 0x0C, 0x56, 0x61, 0x80, 0xEC, 0x11, 0xEC, 0x11, 0xEC, 0x11, 0xEC, 0x11, 0xEC, 0x11];
        let ecc = remainder(&data, &generator(10));
        assert_eq!(ecc, vec![0xA5, 0x24, 0xD4, 0xC1, 0xED, 0x36, 0xC7, 0x87, 0x2C, 0x55]);
    }

    #[test]
    fn picks_the_smallest_version_and_boosts_the_level() {
        let qr = encode(b"hello", Level::Low).unwrap();
        assert_eq!(qr.version, 1);
        assert_eq!(qr.size, 21);
        assert_eq!(qr.level, Level::High);
        let qr = encode(&[b'a'; 100], Level::Medium).unwrap();
        assert_eq!(qr.version, 6);
        assert!(encode(&vec![0u8; 3000], Level::Low).is_none());
    }

    #[test]
    fn finder_patterns_are_in_three_corners() {
        let qr = encode(b"https://example.org/", Level::Medium).unwrap();
        let last = qr.size - 1;
        for (x, y) in [(0, 0), (last - 6, 0), (0, last - 6)] {
            assert!(qr.is_dark(x, y));
            assert!(qr.is_dark(x + 6, y + 6));
            assert!(!qr.is_dark(x + 1, y + 1));
            assert!(qr.is_dark(x + 3, y + 3));
        }
        assert!(qr.is_dark(8, qr.size - 8));
    }

    #[test]
    fn alphanumeric_mode_makes_a_smaller_symbol() {
        // A Bitcoin address in capitals fits version 3 in alphanumeric mode, and needs version 4 in byte mode.
        let upper = b"BITCOIN:BC1QW508D6QEJXTDG4Y5R3ZARVARY0C5XW7KV8F3T4";
        let lower = b"bitcoin:bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4";
        assert!(is_alphanumeric(upper));
        assert!(!is_alphanumeric(lower));
        assert!(!is_alphanumeric(b""));
        assert_eq!(encode(upper, Level::Medium).unwrap().version, 3);
        assert_eq!(encode(lower, Level::Medium).unwrap().version, 4);
        // The standard's example "HELLO WORLD" is a version 1 symbol even at level Q.
        let hello = encode(b"HELLO WORLD", Level::Quartile).unwrap();
        assert_eq!(hello.version, 1);
        assert_eq!(payload_bits(11, true, 1), 4 + 9 + 55 + 6);
    }

    #[test]
    fn svg_path_merges_runs() {
        let qr = encode(b"hi", Level::Low).unwrap();
        let path = svg_path(&qr, 4);
        assert!(path.starts_with("M4,4h7v1h-7z"));
        let svg = svg(&qr, 4, "QR code for <hi>");
        assert!(svg.contains("viewBox=\"0 0 29 29\""));
        assert!(svg.contains("aria-label=\"QR code for &lt;hi&gt;\""));
    }
}
