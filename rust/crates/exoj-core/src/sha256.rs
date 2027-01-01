// Vendored from fleet-cell/src/sha256.rs (SuperInstance fleet-cell, MIT), which
// is itself adapted from gguf-mmap (SuperInstance/gguf-mmap, MIT OR Apache-2.0).
// FIPS 180-4 SHA-256, zero dependencies. Provenance: this is the in-tree copy
// for exoj-core per the qb6 design report §2.1 ("sha256: copy-with-KATs from
// fleet-cell/src/sha256.rs"). The compression function and padding are carried
// verbatim; the only change is the streaming buffer (fleet-cell drains a Vec
// per 64-byte block; here full blocks are compressed in place — identical
// digests, fewer allocations). Do not drift the compression function
// (QB4 Rank 9 law: same KATs, comment provenance).
//
// KATs: sha256("") = e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855
//       sha256("abc") = ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad
// plus the exoj-side atlas chain goldens in ../tests (rust/goldens/sha256.json).

/// Incremental SHA-256 hasher (streaming: `update` chunks, then `finish`).
#[derive(Clone)]
pub struct Sha256 {
    h: [u32; 8],
    buf: [u8; 64],
    buflen: usize,
    total: u64,
}

impl Sha256 {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];

    /// Fresh hasher.
    pub fn new() -> Sha256 {
        Sha256 {
            h: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            buf: [0u8; 64],
            buflen: 0,
            total: 0,
        }
    }

    /// Feed more data.
    pub fn update(mut self, data: &[u8]) -> Self {
        self.total = self.total.wrapping_add(data.len() as u64);
        let mut rest = data;
        if self.buflen > 0 {
            let need = 64 - self.buflen;
            if rest.len() < need {
                self.buf[self.buflen..self.buflen + rest.len()].copy_from_slice(rest);
                self.buflen += rest.len();
                return self;
            }
            self.buf[self.buflen..64].copy_from_slice(&rest[..need]);
            rest = &rest[need..];
            let buf = self.buf;
            self.compress(&buf);
            self.buflen = 0;
        }
        let mut chunks = rest.chunks_exact(64);
        for chunk in chunks.by_ref() {
            self.compress(chunk);
        }
        let rem = chunks.remainder();
        self.buf[..rem.len()].copy_from_slice(rem);
        self.buflen = rem.len();
        self
    }

    fn compress(&mut self, chunk: &[u8]) {
        let mut w = [0u32; 64];
        for (wi, b) in w.iter_mut().zip(chunk.chunks_exact(4)) {
            *wi = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) = (
            self.h[0], self.h[1], self.h[2], self.h[3], self.h[4], self.h[5], self.h[6], self.h[7],
        );
        // FIPS 6.2 reference structure: the round counter indexes the message
        // schedule and the constant table together.
        #[allow(clippy::needless_range_loop)] // fleet-cell verbatim
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(Self::K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        self.h[0] = self.h[0].wrapping_add(a);
        self.h[1] = self.h[1].wrapping_add(b);
        self.h[2] = self.h[2].wrapping_add(c);
        self.h[3] = self.h[3].wrapping_add(d);
        self.h[4] = self.h[4].wrapping_add(e);
        self.h[5] = self.h[5].wrapping_add(f);
        self.h[6] = self.h[6].wrapping_add(g);
        self.h[7] = self.h[7].wrapping_add(hh);
    }

    /// Finalize: pad (0x80, zeros, 64-bit big-endian bit length), compress the
    /// tail, return the digest.
    pub fn finish(mut self) -> [u8; 32] {
        let bitlen = self.total.wrapping_mul(8);
        let mut tail = Vec::with_capacity(128);
        tail.extend_from_slice(&self.buf[..self.buflen]);
        tail.push(0x80);
        while tail.len() % 64 != 56 {
            tail.push(0);
        }
        tail.extend_from_slice(&bitlen.to_be_bytes());
        for chunk in tail.chunks_exact(64) {
            self.compress(chunk);
        }
        let mut out = [0u8; 32];
        for (i, v) in self.h.iter().enumerate() {
            out[4 * i..4 * i + 4].copy_from_slice(&v.to_be_bytes());
        }
        out
    }

    /// Finalize to lowercase hex.
    pub fn finish_hex(self) -> String {
        let d = self.finish();
        hex(&d)
    }
}

impl Default for Sha256 {
    fn default() -> Self {
        Self::new()
    }
}

const HEX_LUT: &[u8; 16] = b"0123456789abcdef";

fn hex(d: &[u8; 32]) -> String {
    // table-driven hex (format! per byte measured ~2us/hash; this ~60ns)
    let mut s = String::with_capacity(64);
    for b in d {
        s.push(HEX_LUT[(b >> 4) as usize] as char);
        s.push(HEX_LUT[(b & 0xf) as usize] as char);
    }
    s
}

/// SHA-256 digest of `data`.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    Sha256::new().update(data).finish()
}

/// Lowercase hex SHA-256 of `data`.
pub fn sha256_hex(data: &[u8]) -> String {
    hex(&sha256(data))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn known_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let long = vec![0x61u8; 1_000_000];
        assert_eq!(
            sha256_hex(&long),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
    }
    #[test]
    fn incremental_equals_oneshot() {
        let data: Vec<u8> = (0..1000u32).map(|i| (i % 251) as u8).collect();
        for split in [0usize, 1, 63, 64, 65, 127, 500, 999, 1000] {
            let h = Sha256::new()
                .update(&data[..split])
                .update(&data[split..])
                .finish();
            assert_eq!(h, sha256(&data), "split {split}");
        }
    }
}
