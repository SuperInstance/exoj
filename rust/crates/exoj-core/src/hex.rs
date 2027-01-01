// Axial hex geometry — verbatim semantics from exoj/core.mjs.
// Lattice build order is part of identity (design §1.1): nested
// q = -R..R, r = -R..R, keep hexDist(q,r,0,0) <= R; Map insertion order
// equals tick()/norm scan order.

/// core.mjs hexDist: (|q1-q2| + |q1+r1-q2-r2| + |r1-r2|) / 2 (exact on ints).
pub fn hex_dist(q1: i32, r1: i32, q2: i32, r2: i32) -> i32 {
    (iabs(q1 - q2) + iabs(q1 + r1 - q2 - r2) + iabs(r1 - r2)) / 2
}

fn iabs(x: i32) -> i32 {
    if x < 0 {
        -x
    } else {
        x
    }
}

/// core.mjs hexRing(q, r, radius): hexagon shell (center excluded) in the
/// dq/dr loop order of the JS source.
pub fn hex_ring(q: i32, r: i32, radius: i32) -> Vec<(i32, i32)> {
    let mut out = Vec::new();
    for dq in -radius..=radius {
        let lo = (-radius).max(-dq - radius);
        let hi = radius.min(-dq + radius);
        for dr in lo..=hi {
            if dq != 0 || dr != 0 {
                out.push((q + dq, r + dr));
            }
        }
    }
    out
}

/// The lattice in build order (nested q, r, keep hexDist <= R).
pub fn lattice_keys(radius: i32) -> Vec<(i32, i32)> {
    let mut out = Vec::new();
    for q in -radius..=radius {
        for r in -radius..=radius {
            if hex_dist(q, r, 0, 0) <= radius {
                out.push((q, r));
            }
        }
    }
    out
}

/// Cell count of the radius-R hexagon: 1 + 3R(R+1).
pub fn lattice_count(radius: i32) -> usize {
    let r = radius as usize;
    1 + 3 * r * (r + 1)
}
