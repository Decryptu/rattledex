// A raw DEFLATE (RFC 1951) decoder, the same as goosedex's, with every table on the stack.
//
// Rattle's verified decoder (examples/zlib/inflate) gives the same bytes, but it keeps its
// tables in Vecs, and a program's first heap allocation maps and faults in fresh memory. On a
// run this short that cost more than everything else together. Rattle still proves this one
// free of out-of-bounds access; a malformed stream ends in a short or zero length.
//
// Huffman codes up to FAST_BITS long resolve with one table lookup, longer ones by walking the
// canonical code a bit at a time.

const FAST_BITS: u32 = 10;
const FAST_LEN: usize = 1 << FAST_BITS;
const MAX_SYMBOLS: usize = 320;

const LEN_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LEN_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13,
];
// The order in which a dynamic block lists its code length code lengths.
const CLEN_ORDER: [u8; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

struct Huffman {
    /// Codes of each length.
    counts: [u16; 16],
    /// Symbols in canonical code order.
    symbols: [u16; MAX_SYMBOLS],
    /// `length << 9 | symbol` for a short code, 0 for a long one.
    fast: [u16; FAST_LEN],
}

impl Huffman {
    /// Builds the decoding tables for `lengths[i]`, the code length of symbol i.
    fn build(&mut self, lengths: &[u8]) {
        self.counts = [0; 16];
        self.fast = [0; FAST_LEN];
        for &l in lengths {
            self.counts[(l & 15) as usize] += 1;
        }
        self.counts[0] = 0;
        let mut offsets = [0u16; 16];
        let mut next_code = [0u32; 16];
        let mut code: u32 = 0;
        for len in 1..16 {
            offsets[len] = offsets[len - 1] + self.counts[len - 1];
            code = (code + self.counts[len - 1] as u32) << 1;
            next_code[len] = code;
        }
        let mut sym = 0;
        while sym < lengths.len() && sym < MAX_SYMBOLS {
            let l = (lengths[sym] & 15) as usize;
            sym += 1;
            if l == 0 {
                continue;
            }
            let slot = offsets[l] as usize;
            if slot < MAX_SYMBOLS {
                self.symbols[slot] = (sym - 1) as u16;
            }
            offsets[l] += 1;
            let c = next_code[l];
            next_code[l] = c + 1;
            if l > FAST_BITS as usize {
                continue;
            }
            // Codes are sent most significant bit first, so the table is indexed by the code
            // reversed, with every filler for the unused high bits.
            let mut rev: usize = 0;
            for i in 0..l {
                rev |= ((c >> i) as usize & 1) << (l - 1 - i);
            }
            let entry = (l as u16) << 9 | (sym - 1) as u16;
            let mut k = rev;
            while k < FAST_LEN {
                self.fast[k] = entry;
                k += 1 << l;
            }
        }
    }
}

struct Bits<'a> {
    src: &'a [u8],
    pos: usize,
    buf: u64,
    count: u32,
}

impl<'a> Bits<'a> {
    /// Keeps at least 56 bits buffered; past the end of `src` it feeds zeros, which a
    /// well-formed stream never reaches.
    fn refill(&mut self) {
        while self.count <= 56 {
            if self.pos < self.src.len() {
                self.buf |= (self.src[self.pos] as u64) << self.count;
            }
            self.pos += 1;
            self.count += 8;
        }
    }

    /// Takes up to 16 bits.
    fn take(&mut self, n: u32) -> usize {
        if self.count < n {
            self.refill();
        }
        let v = (self.buf & ((1u64 << n) - 1)) as usize;
        self.buf >>= n;
        self.count -= n;
        v
    }

    /// The next symbol, or MAX_SYMBOLS for a code that the table doesn't have.
    fn decode(&mut self, h: &Huffman) -> usize {
        if self.count < 15 {
            self.refill();
        }
        let e = h.fast[(self.buf & (FAST_LEN as u64 - 1)) as usize];
        if e != 0 {
            let l = (e >> 9) as u32;
            self.buf >>= l;
            self.count -= l;
            return (e & 511) as usize;
        }
        // Canonical codes of one length are consecutive, after `first`.
        let mut code: usize = 0;
        let mut first: usize = 0;
        let mut index: usize = 0;
        for len in 1..16u32 {
            code |= (self.buf >> (len - 1)) as usize & 1;
            let count = h.counts[len as usize] as usize;
            if code >= first && code - first < count {
                self.buf >>= len;
                self.count -= len;
                let at = index + code - first;
                return if at < MAX_SYMBOLS { h.symbols[at] as usize } else { MAX_SYMBOLS };
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        MAX_SYMBOLS
    }
}

/// Decodes `src` into `out` until the final block ends or `out` is full, and gives the bytes
/// written. A malformed stream gives fewer than a well-formed one would, often 0.
pub fn inflate(src: &[u8], out: &mut [u8]) -> usize {
    let limit = out.len();
    let mut len = 0;
    let mut bits = Bits { src, pos: 0, buf: 0, count: 0 };
    // Built here, not by a constructor, since Rattle would copy a returned table.
    let mut lit = Huffman { counts: [0; 16], symbols: [0; MAX_SYMBOLS], fast: [0; FAST_LEN] };
    let mut dist = Huffman { counts: [0; 16], symbols: [0; MAX_SYMBOLS], fast: [0; FAST_LEN] };
    let mut lengths = [0u8; MAX_SYMBOLS];
    loop {
        if len >= limit {
            return len;
        }
        if bits.pos > src.len() + 8 {
            return 0;
        }
        let last = bits.take(1) == 1;
        let kind = bits.take(2);
        if kind == 0 {
            // Stored: byte aligned, a length and its complement, raw bytes.
            let skip = bits.count % 8;
            bits.buf >>= skip;
            bits.count -= skip;
            let n = bits.take(16);
            if bits.take(16) != !n & 0xffff {
                return 0;
            }
            for _ in 0..n {
                if len >= limit {
                    return len;
                }
                out[len] = bits.take(8) as u8;
                len += 1;
            }
        } else {
            if kind == 1 {
                for (i, l) in lengths.iter_mut().enumerate() {
                    *l = if i < 144 { 8 } else if i < 256 { 9 } else if i < 280 { 7 } else { 8 };
                }
                lit.build(&lengths[..288]);
                dist.build(&[5; 30]);
            } else if kind == 2 {
                let hlit = bits.take(5) + 257;
                let hdist = bits.take(5) + 1;
                let hclen = bits.take(4) + 4;
                let mut clens = [0u8; 19];
                for i in 0..hclen {
                    clens[CLEN_ORDER[i] as usize] = bits.take(3) as u8;
                }
                lit.build(&clens);
                let total = hlit + hdist;
                let mut n = 0;
                while n < total {
                    let sym = bits.decode(&lit);
                    if sym < 16 {
                        lengths[n] = sym as u8;
                        n += 1;
                        continue;
                    }
                    let (fill, times) = if sym == 16 {
                        if n == 0 {
                            return 0;
                        }
                        (lengths[n - 1], 3 + bits.take(2))
                    } else if sym == 17 {
                        (0, 3 + bits.take(3))
                    } else if sym == 18 {
                        (0, 11 + bits.take(7))
                    } else {
                        return 0;
                    };
                    if n + times > total {
                        return 0;
                    }
                    for i in n..n + times {
                        lengths[i] = fill;
                    }
                    n += times;
                }
                lit.build(&lengths[..hlit]);
                dist.build(&lengths[hlit..total]);
            } else {
                return 0;
            }
            loop {
                let sym = bits.decode(&lit);
                if sym < 256 {
                    if len >= limit {
                        return len;
                    }
                    out[len] = sym as u8;
                    len += 1;
                    continue;
                }
                if sym == 256 {
                    break;
                }
                if sym > 285 {
                    return 0;
                }
                let li = sym - 257;
                let n = LEN_BASE[li] as usize + bits.take(LEN_EXTRA[li] as u32);
                let ds = bits.decode(&dist);
                if ds > 29 {
                    return 0;
                }
                let d = DIST_BASE[ds] as usize + bits.take(DIST_EXTRA[ds] as u32);
                if d > len {
                    return 0;
                }
                let end = if len + n < limit { len + n } else { limit };
                while len < end {
                    out[len] = out[len - d];
                    len += 1;
                }
                if len >= limit {
                    return len;
                }
            }
        }
        if last {
            return len;
        }
    }
}
