#![forbid(unsafe_code)]
//! exoj — the Rust rebuild of the JS lane. Bit-exactness is identity; the
//! acceptance gate is `tests/differential.rs` against `rust/goldens/`
//! (regenerable with `node rust/tools/extract_goldens.mjs`).

pub mod atlas;
pub mod atlas_const;
pub mod bench;
pub mod gan;
pub mod receipts;
pub mod spec;

pub use exoj_core::{canonical_json, js_number, sha256_hex_str, Field, Policy, Value};
