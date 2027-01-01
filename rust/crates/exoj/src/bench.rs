// Thor measurement harness (design §4.1, PREREGISTERED list).
// Warmup 3, measure 11, report the median. The JS baseline is measured with
// rust/tools/bench_js.mjs on the same box before any Rust number is claimed.

use exoj_core::field::EmitOpts;
use exoj_core::{Field, Policy};
use std::time::Instant;

pub fn run(args: &[String]) {
    let which = args.get(1).map(|s| s.as_str()).unwrap_or("all");
    for (name, f) in BENCHES {
        if which != "all" && which != name {
            continue;
        }
        let (median_ns, iters) = bench(f);
        println!("{name}\t{iters}\t{median_ns:.3}");
    }
}

type BenchFn = fn() -> u64;

static BENCHES: [(&str, BenchFn); 7] = [
    ("field_emit_ledger", bench_field_emit_ledger),
    ("field_emit_seed", bench_field_emit_seed),
    ("chain_append", bench_chain_append),
    ("sense_61", bench_sense),
    ("atlas_sweep", bench_atlas_sweep),
    ("gan_step", bench_gan_step),
    // DIAGNOSTIC (not in the preregistered §4.1 set): the sha256 floor —
    // scalar in-crate sha (fleet-cell vendored, forbid(unsafe_code)) over a
    // typical 256-byte canonical row. Node's createHash(...).digest('hex')
    // measured separately with rust/tools/sha_diag.mjs.
    ("sha256_256B_diag", bench_sha_diag),
];

fn bench(f: fn() -> u64) -> (f64, u64) {
    // warmup 3
    for _ in 0..3 {
        let _ = f();
    }
    let mut samples: Vec<f64> = Vec::new();
    let mut iters = 0u64;
    for _ in 0..11 {
        let t = Instant::now();
        let n = f();
        samples.push(t.elapsed().as_nanos() as f64 / n as f64);
        iters += n;
    }
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap());
    (samples[samples.len() / 2], iters)
}

// field_emit_ledger: 1e5 jevEmit radius-4 ledger, no save (pre-reg >=8x)
fn bench_field_emit_ledger() -> u64 {
    let n = 100_000u64;
    let mut field = Field::new("bench", 4, Policy::Ledger);
    for i in 0..n {
        let q = ((i % 7) as i32) - 3;
        let r = ((i / 7) as i32 % 7) - 3;
        field.jev_emit(
            q,
            r,
            0.75,
            0.25,
            0.5,
            &EmitOpts {
                tag: "",
                program: None,
                backend: "bench",
                alpha: 0.4,
            },
        );
    }
    let _ = field.chain_tip();
    n
}

// field_emit_seed: 1e5 emits seed policy (norm fires) (pre-reg >=8x)
fn bench_field_emit_seed() -> u64 {
    let n = 100_000u64;
    let mut field = Field::new("bench", 4, Policy::Seed);
    for i in 0..n {
        let q = ((i % 7) as i32) - 3;
        let r = ((i / 7) as i32 % 7) - 3;
        field.jev_emit(
            q,
            r,
            0.9,
            0.8,
            0.5,
            &EmitOpts {
                tag: "",
                program: None,
                backend: "bench",
                alpha: 0.4,
            },
        );
    }
    let _ = field.stats();
    n
}

// chain_append: 1e5 chain hashes of typical deform rows (pre-reg >=4x)
fn bench_chain_append() -> u64 {
    let n = 100_000u64;
    let mut field = Field::new("bench", 1, Policy::Ledger);
    let opts = EmitOpts::default();
    for i in 0..n {
        field.jev_emit(0, 0, (i as f64 % 100.0) / 100.0, 0.5, 0.5, &opts);
    }
    n
}

// sense_61: 1e6 sense() on a 61-cell field (pre-reg >=10x)
fn bench_sense() -> u64 {
    let n = 1_000_000u64;
    let mut field = Field::new("bench", 4, Policy::Ledger);
    for i in 0..61i64 {
        let q = ((i % 7) as i32) - 3;
        let r = ((i / 7) as i32 % 7) - 3;
        field.jev_emit(
            q,
            r,
            0.6,
            0.3,
            0.5,
            &EmitOpts {
                tag: "",
                program: None,
                backend: "bench",
                alpha: 0.4,
            },
        );
    }
    let mut acc = 0.0f64;
    for _ in 0..n {
        let s = field.sense();
        acc += s.get("\u{3a3}").and_then(|x| x.as_f64()).unwrap_or(0.0);
    }
    if acc > 1e18 {
        println!("impossible");
    }
    n
}

// atlas_sweep: the full committed sweep replay (pre-reg >=5x; wall time ms)
fn bench_atlas_sweep() -> u64 {
    // parity with the JS harness: full sweepDir incl. writing sweep_field.json
    // and gate-map.json (pinned walls, injected date)
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("..");
    let walls = [
        ("keeper", 1791097167600u64),
        ("jev-sweep", 1791097167601u64),
    ];
    let opts = crate::atlas::SweepOpts {
        date: "1970-01-01T00:00:00Z",
        walls: Some(&walls[..]),
    };
    let out_dir = std::env::temp_dir().join("exoj-bench-rs");
    crate::atlas::sweep_write(&root.join("atlas-data").join("parts"), &out_dir, &opts)
        .expect("sweep");
    1
}

// gan_step: 1e4 generator steps W=16 (pre-reg >=6x)
fn bench_gan_step() -> u64 {
    let n = 10_000u64;
    let ids: Vec<String> = (0..8).map(|i| format!("u{i:02}")).collect();
    let refs: Vec<&str> = ids.iter().map(|s| s.as_str()).collect();
    let base = crate::gan::unit_table::UnitTable::seeded(&refs, 16);
    let mut t = base.cloned();
    for i in 0..n {
        t = crate::gan::generator::step(&t, "beadseed", &format!("b-{i}")).table;
    }
    if t.rows.is_empty() {
        println!("impossible");
    }
    n
}

fn bench_sha_diag() -> u64 {
    let data = vec![b'x'; 256];
    let mut acc = 0u8;
    for _ in 0..1000 {
        let d = exoj_core::sha256::sha256(&data);
        acc ^= d[0];
    }
    if acc == 0xAB && data.is_empty() {
        println!("impossible");
    }
    1000
}
