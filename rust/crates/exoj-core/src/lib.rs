#![forbid(unsafe_code)]
//! exoj-core — shared substrate for the exoj family (qb6 design report).
//! Zero external dependencies; `#![forbid(unsafe_code)]`; MSRV 1.75.
//! JS is the oracle: this crate reproduces `exoj/core.mjs` bit-exactly and is
//! gated by `cargo test --test differential` in the sibling `exoj` crate.

pub mod canon;
pub mod field;
pub mod hex;
pub mod rng;
pub mod sha256;
pub mod value;

pub use canon::{
    canonical_json, chain_hash, js_number, js_round, js_to_fixed, r4, r6, r6z, sha256_hex_str,
};
pub use field::{Field, Policy, WallPolicy};
pub use hex::{hex_dist, hex_ring, lattice_count, lattice_keys};
pub use rng::{fnv1a32, fnv1a64, Lcg, Mulberry32};
pub use sha256::sha256_hex;
pub use value::{parse, Value};
