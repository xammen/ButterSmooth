// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Unpacks a gzip file. The models of dictation come packed that way, and Windows only unpacks what lies in a cabinet or a zip.
//! What comes out is checked against a sum the program carries, so a file that is broken in a way this does not notice is noticed there.

/// At most `most` bytes come out of it; what would be longer is not what was asked for.
pub fn gunzip(b: &[u8], most: usize) -> Option<Vec<u8>> {
    let head = b.get(..10)?;
    if head[..3] != [0x1f, 0x8b, 8] {
        return None;
    }
    let flags = head[3];
    let mut at = 10;
    if flags & 4 != 0 {
        at += 2 + u16::from_le_bytes([*b.get(at)?, *b.get(at + 1)?]) as usize;
    }
    for name in [8, 16] {
        if flags & name != 0 {
            at += b.get(at..)?.iter().position(|c| *c == 0)? + 1;
        }
    }
    if flags & 2 != 0 {
        at += 2;
    }
    inflate(b.get(at..)?, most)
}

struct Bits<'a> {
    b: &'a [u8],
    at: usize,
    held: u64,
    n: u32,
}
impl Bits<'_> {
    /// Have as many as fit. Beyond the end there are zeros, and `spent` tells.
    fn fill(&mut self) {
        while self.n <= 56 {
            self.held |= (self.b.get(self.at).copied().unwrap_or(0) as u64) << self.n;
            (self.at, self.n) = (self.at + 1, self.n + 8);
        }
    }
    fn take(&mut self, n: u32) -> usize {
        if self.n < n {
            self.fill();
        }
        let v = self.held & ((1 << n) - 1);
        (self.held, self.n) = (self.held >> n, self.n - n);
        v as usize
    }
    fn spent(&self) -> bool {
        self.at - self.n as usize / 8 > self.b.len()
    }
}

/// So many bits are looked up at once. Longer codes are rare, and found one bit after the other.
const FAST: u32 = 10;
struct Codes {
    /// The symbol, and the length of its code in the lowest four bits. 0: a longer one, or none.
    fast: Vec<u16>,
    count: [u16; 16],
    symbols: Vec<u16>,
}
impl Codes {
    fn new(lengths: &[u8]) -> Option<Codes> {
        let mut count = [0u16; 16];
        lengths.iter().for_each(|l| count[*l as usize] += 1);
        count[0] = 0;
        let (mut left, mut next, mut first) = (1i32, [0usize; 16], [0u32; 16]);
        let mut code = 0u32;
        for l in 1..16 {
            left = left * 2 - count[l] as i32;
            if left < 0 {
                return None;
            }
            code = (code + count[l - 1] as u32) << 1;
            (first[l], next[l]) = (code, next[l - 1] + count[l - 1] as usize);
        }
        let mut symbols = vec![0; lengths.len()];
        let mut fast = vec![0; 1 << FAST];
        for (s, l) in lengths.iter().enumerate().filter(|(_, l)| **l > 0) {
            let len = *l as u32;
            symbols[next[*l as usize]] = s as u16;
            next[*l as usize] += 1;
            if len <= FAST {
                let mut i = (first[*l as usize].reverse_bits() >> (32 - len)) as usize;
                while i < fast.len() {
                    fast[i] = (s as u16) << 4 | len as u16;
                    i += 1 << len;
                }
            }
            first[*l as usize] += 1;
        }
        Some(Codes { fast, count, symbols })
    }
    fn read(&self, b: &mut Bits) -> Option<usize> {
        if b.n < 16 {
            b.fill();
        }
        let f = self.fast[(b.held & ((1 << FAST) - 1)) as usize];
        if f != 0 {
            b.take((f & 15) as u32);
            return Some((f >> 4) as usize);
        }
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for l in 1..16 {
            code |= b.take(1) as i32;
            let n = self.count[l] as i32;
            if code - n < first {
                return Some(self.symbols[(index + code - first) as usize] as usize);
            }
            (index, first) = (index + n, (first + n) << 1);
            code <<= 1;
        }
        None
    }
}

const LENGTH: [(u16, u8); 29] = [
    (3, 0),
    (4, 0),
    (5, 0),
    (6, 0),
    (7, 0),
    (8, 0),
    (9, 0),
    (10, 0),
    (11, 1),
    (13, 1),
    (15, 1),
    (17, 1),
    (19, 2),
    (23, 2),
    (27, 2),
    (31, 2),
    (35, 3),
    (43, 3),
    (51, 3),
    (59, 3),
    (67, 4),
    (83, 4),
    (99, 4),
    (115, 4),
    (131, 5),
    (163, 5),
    (195, 5),
    (227, 5),
    (258, 0),
];
const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

fn inflate(b: &[u8], most: usize) -> Option<Vec<u8>> {
    let mut b = Bits { b, at: 0, held: 0, n: 0 };
    let mut out: Vec<u8> = Vec::with_capacity(most);
    loop {
        let last = b.take(1) == 1;
        match b.take(2) {
            0 => {
                b.take(b.n % 8);
                let n = b.take(16);
                if b.take(16) != !n & 0xffff || b.spent() {
                    return None;
                }
                // Whole bytes are held already.
                let from = b.at - b.n as usize / 8;
                let part = b.b.get(from..from + n)?;
                if out.len() + n > most {
                    return None;
                }
                out.extend_from_slice(part);
                b = Bits { b: b.b, at: from + n, held: 0, n: 0 };
            }
            kind @ (1 | 2) => {
                let (lengths, ways) = if kind == 1 { usual() } else { told(&mut b)? };
                block(&mut b, &mut out, most, &Codes::new(&lengths)?, &Codes::new(&ways)?)?;
            }
            _ => return None,
        }
        if last {
            return Some(out);
        }
    }
}
fn usual() -> (Vec<u8>, Vec<u8>) {
    (
        (0..288)
            .map(|i| {
                if i < 144 {
                    8
                } else if i < 256 {
                    9
                } else if i < 280 {
                    7
                } else {
                    8
                }
            })
            .collect(),
        vec![5; 30],
    )
}
fn told(b: &mut Bits) -> Option<(Vec<u8>, Vec<u8>)> {
    let (n, d, c) = (b.take(5) + 257, b.take(5) + 1, b.take(4) + 4);
    let mut l = [0u8; 19];
    for i in &ORDER[..c] {
        l[*i] = b.take(3) as u8;
    }
    let (codes, mut all) = (Codes::new(&l)?, vec![]);
    while all.len() < n + d {
        let (v, times) = match codes.read(b)? {
            16 => (*all.last()?, 3 + b.take(2)),
            17 => (0, 3 + b.take(3)),
            18 => (0, 11 + b.take(7)),
            v => (v as u8, 1),
        };
        all.resize(all.len() + times, v);
    }
    (all.len() == n + d && !b.spent()).then(|| (all[..n].to_vec(), all[n..].to_vec()))
}
fn block(b: &mut Bits, out: &mut Vec<u8>, most: usize, lengths: &Codes, ways: &Codes) -> Option<()> {
    loop {
        let s = lengths.read(b)?;
        match s {
            0..=255 => out.push(s as u8),
            256 => return (!b.spent()).then_some(()),
            _ => {
                let (base, more) = *LENGTH.get(s - 257)?;
                let n = base as usize + b.take(more as u32);
                let d = ways.read(b)?;
                let more = (d as u32 / 2).saturating_sub(1);
                let far = if d < 4 {
                    d + 1
                } else if d < 30 {
                    ((2 + (d & 1)) << more) + 1 + b.take(more)
                } else {
                    return None;
                };
                let from = out.len().checked_sub(far)?;
                if out.len() + n > most {
                    return None;
                }
                // It may repeat what it is just writing.
                for i in from..from + n {
                    out.push(out[i]);
                }
            }
        }
        if out.len() > most || b.spent() {
            return None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
    }
    include!("packed.rs");

    #[test]
    fn unpacks_every_kind_of_block() {
        let long: String = (0..400).map(|i| format!("{} butter, ", i * i)).collect();
        assert_eq!(gunzip(&hex(STORED), 100).unwrap(), b"smooth as butter");
        assert_eq!(gunzip(&hex(USUAL), 100).unwrap(), "a".repeat(60).as_bytes());
        assert_eq!(gunzip(&hex(TOLD), 1 << 16).unwrap(), long.as_bytes());
    }
    #[test]
    fn what_is_broken_is_refused_and_never_grows() {
        assert_eq!(gunzip(&hex(USUAL), 59), None);
        let whole = hex(TOLD);
        for n in 0..whole.len() - 9 {
            assert_eq!(gunzip(&whole[..n], 1 << 16), None, "{n}");
        }
        // Whatever is changed in it, it comes to an end.
        for i in 0..whole.len() {
            for bit in [1, 16, 128] {
                let mut b = whole.clone();
                b[i] ^= bit;
                assert!(gunzip(&b, 1 << 13).is_none_or(|o| o.len() <= 1 << 13));
            }
        }
    }
}
