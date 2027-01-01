// Deterministic streams — copy-with-KATs, zero deps.
//
// - mulberry32: verbatim from exoj/receipts.mjs (fleet offline JEV driver).
//   JS works on i32 bit patterns; u32 wrapping arithmetic is bit-identical
//   (`a |= 0` / `| 0` preserve the low 32 bits, Math.imul == wrapping_mul low
//   32 bits, `>>> n` == logical shr, `>>> 0` == reinterpret as u32).
// - fnv1a32: exoj gan/unitTable.mjs dialect — XOR with the FULL UTF-16 code
//   unit (NOT & 0xff, NOT UTF-8 bytes).
// - fnv1a64: jev-garden src/canon.mjs dialect — XOR with `charCodeAt(i) & 0xff`
//   (UTF-16 LOW BYTE of each code unit), mod 2^64 multiply by 0x100000001b3.
// - Lcg: jev-garden src/canon.mjs class — seed = fnv1a64(seedHex),
//   s = s * 6364136223846793005 + 1442695040888963407 (mod 2^64),
//   next = (s >> 33) / 2^31.
// KATs: rust/goldens/rng/*.json (generated from the JS sources).

/// mulberry32 PRNG stream (receipts.mjs). `next()` returns the f64 in [0,1).
#[derive(Clone)]
pub struct Mulberry32 {
    a: u32,
}

#[allow(clippy::should_implement_trait)] // JS rng() callable shape kept
impl Mulberry32 {
    pub fn new(seed: u32) -> Mulberry32 {
        Mulberry32 { a: seed }
    }
    pub fn next(&mut self) -> f64 {
        self.a = self.a.wrapping_add(0x6D2B_79F5);
        let a = self.a;
        let mut t = wrapping_imul(a ^ (a >> 15), 1 | a);
        t = t.wrapping_add(wrapping_imul(t ^ (t >> 7), 61 | t)) ^ t;
        let u = t ^ (t >> 14);
        // JS: (u >>> 0) / 4294967296 — u32 -> f64 is exact, division by 2^32 exact
        u as f64 / 4294967296.0
    }
    /// JS `Math.floor(rng() * n)` — used by the Fisher-Yates orderings in e_x1.
    pub fn floor_scale(&mut self, n: f64) -> f64 {
        (self.next() * n).floor()
    }
}

/// Math.imul: low 32 bits of the signed product (bit-identical to
/// wrapping u32 multiply).
#[inline]
fn wrapping_imul(a: u32, b: u32) -> u32 {
    a.wrapping_mul(b)
}

/// FNV-1a 32 — exoj `gan/unitTable.mjs` `fnv1a`: `h ^= str.charCodeAt(i)`
/// over full UTF-16 code units, then `h = Math.imul(h, 0x01000193) >>> 0`.
pub fn fnv1a32(s: &str) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for unit in s.encode_utf16() {
        h ^= unit as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

/// FNV-1a 64 — jev-garden `src/canon.mjs` `fnv1a64`: XOR `charCodeAt(i) & 0xff`
/// (UTF-16 low byte, NOT UTF-8 bytes) then multiply mod 2^64.
pub fn fnv1a64(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for unit in s.encode_utf16() {
        h ^= (unit & 0xff) as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// jev-garden LCG stream (`src/canon.mjs`).
#[derive(Clone)]
pub struct Lcg {
    s: u64,
}

#[allow(clippy::should_implement_trait)] // JS stream shape kept
impl Lcg {
    pub fn new(seed_hex: &str) -> Lcg {
        Lcg {
            s: fnv1a64(seed_hex),
        }
    }
    pub fn state(&self) -> u64 {
        self.s
    }
    pub fn next(&mut self) -> f64 {
        self.s = self
            .s
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        // JS: Number(this.s >> 33n) / 2^31 — 31-bit value, exact in f64
        (self.s >> 33) as f64 / 2147483648.0
    }
    /// JS `int(n) = Math.floor(next() * n)`.
    pub fn int(&mut self, n: i64) -> i64 {
        (self.next() * n as f64).floor() as i64
    }
}
