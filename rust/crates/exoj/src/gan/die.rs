// gan/die.mjs — Deterministic Stochasticity (SPEC I5). Pure functions; every
// roll is receiptable ({roll, raw}); the die is the ONLY sanctioned surprise
// and it is fully deterministic.

use exoj_core::sha256_hex_str;

/// roll20: raw = sha256Hex(`seedHex:d20:nonce`); first 8 bytes big-endian u64
/// mod 20 + 1 (JS: Buffer.readBigUInt64BE(0) % 20n + 1).
pub fn roll20(seed_hex: &str, nonce: &str) -> (u8, String) {
    let raw = sha256_hex_str(&format!("{seed_hex}:d20:{nonce}"));
    let mut bytes = [0u8; 8];
    for (i, b) in bytes.iter_mut().enumerate() {
        *b = u8::from_str_radix(&raw[i * 2..i * 2 + 2], 16).expect("sha256 hex");
    }
    let uint = u64::from_be_bytes(bytes);
    ((uint % 20) as u8 + 1, raw)
}

/// The pre-registered drift table (SPEC §2): EXACTLY 20 named structural
/// pivots, in pre-registration order (entry k is selected by roll k+1).
pub const DRIFTS: [(&str, &str); 20] = [
    (
        "argmin-reparent",
        "move the lightest row halfway to the densest row vector",
    ),
    ("mass-flood", "multiply the densest row mass by 1.1"),
    (
        "row-split",
        "split the densest row into two equal-mass rows",
    ),
    ("row-merge", "merge the two lightest rows into one"),
    ("band-rotate", "rotate row order by one position"),
    ("floor-lift", "raise the lightest row mass by half"),
    (
        "entropy-dam",
        "pull the densest vector halfway to the table mean",
    ),
    ("mirror-fold", "negate every odd vector component"),
    (
        "spring-cut",
        "halve the vector most aligned with the densest row",
    ),
    (
        "phase-nudge",
        "add a small sinusoidal phase term to every component",
    ),
    ("border-widen", "widen the first and last vector components"),
    (
        "core-hollow",
        "subtract the table mean from the densest vector",
    ),
    (
        "lattice-shear",
        "shear each component toward its neighbour component",
    ),
    ("weight-fast", "double the lightest row mass"),
    ("weight-slow", "halve the lightest row mass"),
    ("shallow-till", "add a small constant to every component"),
    (
        "deep-till",
        "add an alternating-sign constant to every component",
    ),
    ("reverse-mass", "multiply every row mass by 0.9"),
    ("prune-tail", "halve the last row mass"),
    (
        "head-graft",
        "graft the head row direction onto the lightest row",
    ),
];

pub fn drift_for(seed_hex: &str, nonce: &str) -> &'static (&'static str, &'static str) {
    let (roll, _) = roll20(seed_hex, nonce);
    &DRIFTS[(roll - 1) as usize]
}
