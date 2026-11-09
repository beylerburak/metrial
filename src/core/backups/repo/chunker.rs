//! FastCDC content-defined chunking (gear hash, normalized chunking level 2). The gear table is
//! derived from the repository's seed, so chunk boundaries do not reveal content across repos.
use serde::{Deserialize, Serialize};
use std::io::{self, Read};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Params {
    pub min: usize,
    pub avg: usize,
    pub max: usize,
    pub seed: u64,
}

impl Params {
    pub fn standard(seed: u64) -> Self {
        Self {
            min: 256 * 1024,
            avg: 1024 * 1024,
            max: 4 * 1024 * 1024,
            seed,
        }
    }
    pub fn valid(&self) -> bool {
        self.min >= 1024
            && self.min < self.avg
            && self.avg < self.max
            && self.max <= 16 * 1024 * 1024
            && self.avg.is_power_of_two()
    }
}

pub struct Chunker {
    p: Params,
    gear: [u64; 256],
    mask_s: u64,
    mask_l: u64,
}

fn splitmix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// `bits` one-bits in the high end of the word (the gear hash's widest window).
fn mask(bits: u32) -> u64 {
    ((1u64 << bits) - 1) << (64 - bits)
}

impl Chunker {
    pub fn new(p: Params) -> Self {
        let mut s = p.seed;
        let mut gear = [0u64; 256];
        for g in gear.iter_mut() {
            *g = splitmix(&mut s);
        }
        let bits = p.avg.trailing_zeros();
        Self {
            p,
            gear,
            mask_s: mask(bits + 2),
            mask_l: mask(bits - 2),
        }
    }

    /// Length of the first chunk of `data` (`data` holds at most `max` bytes; at the end of
    /// the input it may be shorter).
    pub fn cut(&self, data: &[u8]) -> usize {
        let n = data.len().min(self.p.max);
        if n <= self.p.min {
            return n;
        }
        let normal = self.p.avg.min(n);
        let mut fp = 0u64;
        let mut i = self.p.min;
        while i < normal {
            fp = (fp << 1).wrapping_add(self.gear[data[i] as usize]);
            if fp & self.mask_s == 0 {
                return i + 1;
            }
            i += 1;
        }
        while i < n {
            fp = (fp << 1).wrapping_add(self.gear[data[i] as usize]);
            if fp & self.mask_l == 0 {
                return i + 1;
            }
            i += 1;
        }
        n
    }

    /// Calls `each` with every chunk of `input`, in order; returns the bytes read. Only one
    /// `max`-sized buffer is held.
    pub fn split<R: Read>(
        &self,
        mut input: R,
        mut each: impl FnMut(&[u8]) -> io::Result<()>,
    ) -> io::Result<u64> {
        let mut buf = vec![0u8; self.p.max];
        let mut len = 0;
        let mut eof = false;
        let mut total = 0u64;
        loop {
            while !eof && len < buf.len() {
                match input.read(&mut buf[len..]) {
                    Ok(0) => eof = true,
                    Ok(n) => len += n,
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                    Err(e) => return Err(e),
                }
            }
            if len == 0 {
                return Ok(total);
            }
            let cut = if eof && len <= self.p.min {
                len
            } else {
                self.cut(&buf[..len])
            };
            each(&buf[..cut])?;
            total += cut as u64;
            buf.copy_within(cut..len, 0);
            len -= cut;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn small() -> Params {
        Params {
            min: 2 * 1024,
            avg: 8 * 1024,
            max: 32 * 1024,
            seed: 42,
        }
    }

    fn data(n: usize, seed: u64) -> Vec<u8> {
        let mut s = seed;
        (0..n).map(|_| splitmix(&mut s) as u8).collect()
    }

    fn chunks(c: &Chunker, d: &[u8]) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        c.split(d, |b| {
            out.push(b.to_vec());
            Ok(())
        })
        .unwrap();
        out
    }

    #[test]
    fn bounds_and_reassembly() {
        let p = small();
        assert!(p.valid());
        assert!(Params::standard(1).valid());
        let c = Chunker::new(p);
        let d = data(500_000, 1);
        let parts = chunks(&c, &d);
        assert_eq!(parts.concat(), d);
        for part in &parts[..parts.len() - 1] {
            assert!(part.len() >= p.min && part.len() <= p.max, "{}", part.len());
        }
        let avg = d.len() / parts.len();
        assert!(avg > p.min && avg < p.max, "average {avg}");
        assert_eq!(chunks(&c, b"tiny"), vec![b"tiny".to_vec()]);
        assert!(chunks(&c, b"").is_empty());
    }

    #[test]
    fn an_insertion_changes_few_chunks() {
        let c = Chunker::new(small());
        let d = data(400_000, 2);
        let mut e = d.clone();
        e.splice(200_000..200_000, b"inserted in the middle".iter().copied());
        let a: std::collections::HashSet<_> = chunks(&c, &d).into_iter().collect();
        let b = chunks(&c, &e);
        let changed = b.iter().filter(|x| !a.contains(*x)).count();
        assert!(changed <= 2, "{changed} of {} chunks changed", b.len());
    }

    #[test]
    fn seed_changes_boundaries() {
        let d = data(300_000, 3);
        let a = chunks(&Chunker::new(small()), &d);
        let mut p = small();
        p.seed = 43;
        let b = chunks(&Chunker::new(p), &d);
        assert_ne!(
            a.iter().map(Vec::len).collect::<Vec<_>>(),
            b.iter().map(Vec::len).collect::<Vec<_>>()
        );
    }
}
