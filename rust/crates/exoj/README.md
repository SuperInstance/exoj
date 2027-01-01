# exoj (Rust)

Rust rebuild of `@superinstance/exoj` — the atlas kit, the receipts chain,
the wave-69 unit-table GAN (sxc1 envelopes, float ban), and the spec gate.
Depends only on `exoj-core` (path). Zero external dependencies,
`#![forbid(unsafe_code)]`, MSRV 1.75.

JS is the oracle and stays in-repo forever; the differential gate is
`cargo test --test differential` against the committed `rust/goldens/`.

```
cargo test --test differential        # acceptance gate
exoj atlas-verify                     # re-verify the artifact of record
exoj atlas-sweep [partsDir] [outDir]  # injectable-clock sweep (deterministic date)
exoj gan-demo [out.json]              # wave-69 bridge3 receipt
exoj spec-gate                        # fail-closed SPEC seal check
exoj bench                            # Thor measurement harness
```
