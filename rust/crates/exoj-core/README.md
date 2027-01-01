# exoj-core

Shared substrate for the exoj family (design of record: fleet design lane
`qb6-exoj-rust-design`). Zero external dependencies; `#![forbid(unsafe_code)]`;
MSRV 1.75.

- `canon` — canonical JSON in the exact `exoj/core.mjs` dialect (recursive
  `Object.keys().sort()` in UTF-16 code-unit order, `undefined` skip, numbers
  via ECMAScript `Number::toString`), `js_round` = `floor(x + 0.5)` (JS
  `Math.round` half-toward-+∞ trap), `r4`/`r6`, string escaping and
  `JSON.stringify` compact/pretty writers, a strict JSON reader, and exact
  `toFixed`.
- `sha256` — FIPS 180-4, copy-with-KATs from `fleet-cell/src/sha256.rs`
  (`sha256("") = e3b0c442…`).
- `rng` — `mulberry32` (copy of `exoj/receipts.mjs`), FNV-1a 32
  (`gan/unitTable.mjs` dialect: full UTF-16 code unit), FNV-1a 64
  (`jev-garden/src/canon.mjs` dialect: UTF-16 low byte), garden LCG.
- `hex` — `hex_dist`, `hex_ring`, `lattice_keys` (build order is identity:
  nested `q=-R..R`, `r=-R..R`, keep `hexDist ≤ R`).
- `field` — the ExoJ field: SoA cells, four conservation policies, chain
  genesis `EXOJ-GENESIS`, `jev_emit`/`observe`/`attend`/`attach_program`/
  `tick`/`sense`/`verify_chain`/`save`/`load` byte-compatible with `core.mjs`.

JS is the oracle; the differential gate lives in the sibling `exoj` crate
(`cargo test --test differential`).
