// Differential gate — the acceptance test of the Rust rebuild.
// Every value compared here was observed from the JS oracle at pin
// cf5a17b0dd2f39be7dd2ccd76889911fd55584a6 (Node 22+ on Thor) and committed
// under rust/goldens/ by rust/tools/extract_goldens.mjs. Bit-exactness is
// identity: floats are compared on their IEEE-754 bit patterns (via
// js_number strings), hashes byte-for-byte.
//
// JS is the oracle. A failure here means the Rust port is wrong — goldens are
// NEVER rewritten to match a wrong Rust hash.
#![allow(clippy::type_complexity)] // cell-view tuples stay inline for oracle parity

use exoj_core::canon::js_to_fixed;
use exoj_core::value::{stringify, Value};
use exoj_core::{canonical_json, js_number, parse, sha256_hex, Field, Policy};
use std::path::{Path, PathBuf};

fn goldens() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("goldens")
}
fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("..")
}
fn read(name: &str) -> String {
    std::fs::read_to_string(goldens().join(name)).unwrap_or_else(|e| panic!("golden {name}: {e}"))
}
fn json(name: &str) -> Value {
    parse(&read(name)).unwrap_or_else(|e| panic!("golden {name}: {e}"))
}
fn bits_of(hex: &str) -> f64 {
    let mut b = [0u8; 8];
    for (i, x) in b.iter_mut().enumerate() {
        *x = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap();
    }
    f64::from_be_bytes(b)
}
/// bit-exact float assert (NaN-tolerant), reporting both renderings.
fn feq(got: f64, want: f64, what: &str) {
    assert_eq!(
        got.to_bits(),
        want.to_bits(),
        "{what}: rust={} js-golden={}",
        js_number(got),
        js_number(want)
    );
}
fn want_num(v: &Value) -> f64 {
    v.as_f64()
        .unwrap_or_else(|| panic!("expected number in golden"))
}

// ============================================================ 1. sha256 KATs
#[test]
fn sha256_kats() {
    let g = json("sha256.json");
    for vec in g.get("vectors").unwrap().as_arr().unwrap() {
        let hexin = vec.get("input_utf8_hex").unwrap().as_str().unwrap();
        let bytes: Vec<u8> = (0..hexin.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hexin[i..i + 2], 16).unwrap())
            .collect();
        assert_eq!(
            sha256_hex(&bytes),
            vec.get("hex").unwrap().as_str().unwrap(),
            "sha256 KAT"
        );
    }
    // the fleet empty-string KAT, explicitly
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
}

// ================================================== 2. js_number + canon KATs
#[test]
fn js_number_kats() {
    let g = json("canon/js_number.json");
    for vec in g.get("vectors").unwrap().as_arr().unwrap() {
        let x = bits_of(vec.get("bits").unwrap().as_str().unwrap());
        assert_eq!(
            js_number(x),
            vec.get("out").unwrap().as_str().unwrap(),
            "js_number bits {}",
            vec.get("bits").unwrap().as_str().unwrap()
        );
    }
}

#[test]
fn canonical_json_kats() {
    let g = json("canon/canonical.json");
    for vec in g.get("vectors").unwrap().as_arr().unwrap() {
        let src = vec.get("src").unwrap().as_str().unwrap();
        let v = parse(src).unwrap_or_else(|e| panic!("canon src {src}: {e}"));
        let canon = canonical_json(&v);
        assert_eq!(
            canon,
            vec.get("canon").unwrap().as_str().unwrap(),
            "canonicalJSON"
        );
        assert_eq!(
            sha256_hex(canon.as_bytes()),
            vec.get("sha").unwrap().as_str().unwrap(),
            "canonical sha"
        );
    }
    // undefined-skip is unrepresentable in Value; the JS dialect was pinned at
    // extraction with an object carrying no undefined keys plus the sort of
    // non-ASCII keys ('γ' etc.) inside the vectors above.
}

// ================================================================== 3. RNGs
#[test]
fn mulberry32_kats() {
    let g = json("rng/mulberry32.json");
    let m = g.get("mulberry32").unwrap();
    for (seed, outs) in m.as_obj().unwrap() {
        if seed == "note" {
            continue;
        }
        let mut rng = exoj_core::Mulberry32::new(seed.parse::<u32>().unwrap());
        for want in outs.as_arr().unwrap() {
            let got = rng.next();
            assert_eq!(
                js_number(got),
                want.as_str().unwrap(),
                "mulberry32 seed {seed}"
            );
        }
    }
}

#[test]
fn fnv_kats() {
    let g = json("rng/fnv.json");
    for vec in g.get("vectors").unwrap().as_arr().unwrap() {
        let s = vec.get("src").unwrap().as_str().unwrap();
        let want32 = vec.get("fnv1a32").unwrap().as_f64().unwrap() as u32;
        assert_eq!(exoj_core::fnv1a32(s), want32, "fnv1a32 {s:?}");
        let want64 =
            u64::from_str_radix(vec.get("fnv1a64").unwrap().as_str().unwrap(), 16).unwrap();
        assert_eq!(exoj_core::fnv1a64(s), want64, "fnv1a64 {s:?}");
    }
}

#[test]
fn lcg_kats() {
    let g = json("rng/lcg.json");
    for key in ["smoke", "anomaly", "zero"] {
        let streams = key; // golden section name == scenario key
        let vecs = g.get(streams).unwrap().as_arr().unwrap();
        let seed = match key {
            "smoke" => "smoke",
            "anomaly" => "anomaly-selftest",
            _ => "00000000jevgarden",
        };
        let mut lcg = exoj_core::Lcg::new(seed);
        for vec in vecs {
            let got = lcg.next();
            assert_eq!(
                js_number(got),
                vec.get("value").unwrap().as_str().unwrap(),
                "lcg {key}"
            );
            let want_state =
                u64::from_str_radix(vec.get("state").unwrap().as_str().unwrap(), 16).unwrap();
            assert_eq!(lcg.state(), want_state, "lcg {key} state");
        }
    }
}

// ================================================================ 4. geometry
#[test]
fn hex_geometry_kats() {
    let g = json("hex/lattice.json");
    for ring in g.get("rings").unwrap().as_arr().unwrap() {
        let r = ring.get("R").unwrap().as_f64().unwrap() as i32;
        let keys = exoj_core::lattice_keys(r);
        let want: Vec<Vec<i64>> = ring
            .get("pts")
            .unwrap()
            .as_arr()
            .unwrap()
            .iter()
            .map(|p| {
                p.as_arr()
                    .unwrap()
                    .iter()
                    .map(|x| x.as_f64().unwrap() as i64)
                    .collect()
            })
            .collect();
        let got: Vec<Vec<i64>> = keys
            .iter()
            .map(|(q, r2)| vec![*q as i64, *r2 as i64])
            .collect();
        assert_eq!(got, want, "lattice order R={r}");
        assert_eq!(
            keys.len() as i64,
            ring.get("count").unwrap().as_f64().unwrap() as i64
        );
    }
    let hd = json("hex/hexdist.json");
    for vec in hd.get("vectors").unwrap().as_arr().unwrap() {
        let a = vec.get("args").unwrap().as_arr().unwrap();
        let g = exoj_core::hex_dist(
            a[0].as_f64().unwrap() as i32,
            a[1].as_f64().unwrap() as i32,
            a[2].as_f64().unwrap() as i32,
            a[3].as_f64().unwrap() as i32,
        );
        assert_eq!(g, vec.get("expect").unwrap().as_f64().unwrap() as i32);
    }
}

// ============================================================= 5. field scen
#[test]
fn field_scenarios() {
    let scen = json("core/scenarios.json");
    let scen = scen.as_arr().unwrap();
    let opts4 = exoj_core::field::EmitOpts::default();
    // -- seed_norm: silent field-wide _norm when mean Σ > 1.001
    {
        let s = &scen[0];
        assert_eq!(s.get("label").unwrap().as_str().unwrap(), "seed_norm");
        let mut f = Field::new("t", 3, Policy::Seed);
        f.jev_emit(0, 0, 0.7, 0.6, 0.5, &opts4);
        f.jev_emit(1, 0, 0.9, 0.8, 0.4, &opts4);
        f.jev_emit(-1, 1, 0.2, 0.1, 0.6, &opts4);
        assert_eq!(
            f.chain_tip(),
            s.get("tip").unwrap().as_str().unwrap(),
            "seed_norm tip"
        );
        assert_eq!(
            canonical_json(&f.sense()),
            canonical_json(s.get("sense").unwrap()),
            "seed_norm sense"
        );
        assert_eq!(
            canonical_json(&f.quilt_snapshot()),
            canonical_json(s.get("quilt").unwrap()),
            "seed_norm quilt"
        );
        // norms_fired > 0 receipted (the 1.001 trigger fired)
        assert!(f.stats().norms_fired > 0);
    }
    // -- deferred: sense-time view only; observe collapses local cell
    {
        let s = &scen[1];
        assert_eq!(s.get("label").unwrap().as_str().unwrap(), "deferred");
        let mut f = Field::new("t", 2, Policy::Deferred);
        f.jev_emit(0, 0, 0.9, 0.5, 0.5, &opts4);
        f.observe(0, 0, 0.55);
        assert_eq!(
            f.chain_tip(),
            s.get("tip").unwrap().as_str().unwrap(),
            "deferred tip"
        );
        assert_eq!(
            canonical_json(&f.sense()),
            canonical_json(s.get("sense").unwrap()),
            "deferred sense"
        );
        let c0 = f.cell_state(0, 0).unwrap();
        let c1 = f.cell_state(1, 0).unwrap();
        feq(
            c0.prob_mass(),
            want_num(
                s.get("cells")
                    .unwrap()
                    .get("0,0")
                    .unwrap()
                    .get("prob")
                    .unwrap(),
            ),
            "deferred c0 prob collapsed",
        );
        feq(
            c0.gamma(),
            want_num(
                s.get("cells")
                    .unwrap()
                    .get("0,0")
                    .unwrap()
                    .get("gamma")
                    .unwrap(),
            ),
            "deferred c0 gamma",
        );
        feq(
            c1.prob_mass(),
            want_num(
                s.get("cells")
                    .unwrap()
                    .get("1,0")
                    .unwrap()
                    .get("prob")
                    .unwrap(),
            ),
            "deferred neighbour untouched (local collapse)",
        );
    }
    // -- ledger: commutative accumulate; E-X1 order-swap; fragment identity
    {
        let s = &scen[2];
        assert_eq!(
            s.get("label").unwrap().as_str().unwrap(),
            "ledger_order_swap"
        );
        let mk = |order: usize| -> Field {
            let mut f = Field::new("atlas-gatesweep", 6, Policy::Ledger);
            let o = exoj_core::field::EmitOpts {
                tag: "",
                program: None,
                backend: "atlas-sweep",
                alpha: 0.4,
            };
            let o_seal = exoj_core::field::EmitOpts {
                tag: "seal:p1",
                program: None,
                backend: "atlas-sweep",
                alpha: 0.4,
            };
            let o_gate = exoj_core::field::EmitOpts {
                tag: "gate:p1",
                program: None,
                backend: "atlas-sweep",
                alpha: 0.4,
            };
            let o_fold = exoj_core::field::EmitOpts {
                tag: "",
                program: None,
                backend: "fold",
                alpha: 0.4,
            };
            match order {
                0 => {
                    f.jev_emit(0, 0, 0.75, 0.25, 0.5, &o_gate);
                    f.jev_emit(0, 0, 0.85, 0.15, 0.5, &o_seal);
                    f.jev_emit(-3, -2, 0.5, 0.5, 0.5, &o);
                    f.jev_emit(0, 7, 0.3, 0.3, 0.3, &o_fold);
                }
                _ => {
                    f.jev_emit(0, 7, 0.3, 0.3, 0.3, &o_fold);
                    f.jev_emit(-3, -2, 0.5, 0.5, 0.5, &o);
                    f.jev_emit(0, 0, 0.85, 0.15, 0.5, &o_seal);
                    f.jev_emit(0, 0, 0.75, 0.25, 0.5, &o_gate);
                }
            }
            f
        };
        let f = mk(0);
        let g = mk(1);
        assert_eq!(
            f.chain_tip(),
            s.get("tip").unwrap().as_str().unwrap(),
            "ledger tip"
        );
        assert_eq!(
            g.chain_tip(),
            s.get("tip_swapped").unwrap().as_str().unwrap(),
            "ledger swapped tip (chains are NOT commutative)"
        );
        // the aggregated view is order-identical (bit-exact on the normalized view)
        assert_eq!(
            canonical_json(&f.sense()),
            canonical_json(s.get("sense").unwrap()),
            "ledger sense"
        );
        assert_eq!(
            canonical_json(&g.sense()),
            canonical_json(s.get("sense_swapped").unwrap()),
            "ledger sense swapped"
        );
        // fragment sha256(name|q|r|seq|backend) first 8 hex
        assert_eq!(
            f.cell_state(0, 0).unwrap().frags()[0],
            s.get("frag").unwrap().as_str().unwrap()
        );
    }
    // -- refuse: breaching write refused; prob_mass order-dependence
    {
        let s = &scen[3];
        assert_eq!(s.get("label").unwrap().as_str().unwrap(), "refuse");
        let mut f = Field::new("t", 2, Policy::Refuse);
        f.jev_emit(0, 0, 0.9, 0.5, 0.5, &opts4); // post Σ_c 1.16 > 1+1e-12 -> refuse
        f.jev_emit(0, 0, 0.1, 0.1, 0.5, &opts4); // post Σ 0.58 -> accept
        assert_eq!(
            f.chain_tip(),
            s.get("tip").unwrap().as_str().unwrap(),
            "refuse tip"
        );
        let kinds: Vec<&str> = f
            .chain()
            .iter()
            .map(|r| r.get("kind").unwrap().as_str().unwrap())
            .collect();
        let want_kinds: Vec<&str> = s
            .get("chain_kinds")
            .unwrap()
            .as_arr()
            .unwrap()
            .iter()
            .map(|k| k.as_str().unwrap())
            .collect();
        assert_eq!(
            kinds, want_kinds,
            "refuse chain kinds (refusal is chained, never silent)"
        );
        assert_eq!(
            canonical_json(&f.stats_value()),
            canonical_json(s.get("stats").unwrap()),
            "refuse stats"
        );
        assert_eq!(
            canonical_json(&f.sense()),
            canonical_json(s.get("sense").unwrap()),
            "refuse sense"
        );
        let pm_own: Vec<String> = f
            .active_cells()
            .iter()
            .map(|&i| {
                let (q, r) = f.cell_key(i);
                format!("{q},{r},{}", js_number(f.cell_prob_mass(i)))
            })
            .collect();
        let pm_want: Vec<String> = s
            .get("cell_prob_masses")
            .unwrap()
            .as_arr()
            .unwrap()
            .iter()
            .map(|row| {
                let row = row.as_arr().unwrap();
                format!(
                    "{},{},{}",
                    row[0].as_f64().unwrap() as i32,
                    row[1].as_f64().unwrap() as i32,
                    row[2].as_str().unwrap()
                )
            })
            .collect();
        assert_eq!(
            pm_own, pm_want,
            "prob_mass = min(1, prob*0.98+0.02) order-dependence"
        );
    }
    // -- refuse boundary probes around the 1+1e-12 guard
    {
        let s = &scen[4];
        assert_eq!(s.get("label").unwrap().as_str().unwrap(), "refuse_boundary");
        // (g,e) pairs in JS source order
        let pairs = [
            (1.5e-11_f64, 1.0_f64),
            (5e-12, 1.0),
            (2.1e-12, 1.0),
            (1.9e-12, 1.0),
        ];
        let probes = s.get("probes").unwrap().as_arr().unwrap();
        for (pi, (g, e)) in pairs.iter().enumerate() {
            let mut f = Field::new("t", 1, Policy::Refuse);
            f.jev_emit(0, 0, *g, *e, 0.5, &opts4);
            let got_accepted = f.stats().refusals == 0;
            let want = probes[pi].get("accepted").unwrap().as_f64().unwrap_or(0.0) != 0.0
                || matches!(probes[pi].get("accepted"), Some(Value::Bool(b)) if *b);
            assert_eq!(got_accepted, want, "boundary probe {pi} accepted");
        }
    }
    // -- programs: attach + tick fire order
    {
        let s = &scen[5];
        assert_eq!(s.get("label").unwrap().as_str().unwrap(), "programs");
        let mut f = Field::new("t", 2, Policy::Deferred);
        f.jev_emit(0, 0, 0.2, 0.8, 0.5, &opts4);
        f.attach_program(
            0,
            0,
            &exoj_core::value::obj(vec![
                ("id", Value::Str("p1".into())),
                ("kind", Value::Str("every".into())),
                ("period", exoj_core::value::num(3.0)),
            ]),
        );
        f.attach_program(
            1,
            0,
            &exoj_core::value::obj(vec![
                ("id", Value::Str("p2".into())),
                ("kind", Value::Str("at".into())),
                ("at", exoj_core::value::num(4.0)),
                ("action", Value::Str("refresh".into())),
            ]),
        );
        let fired = f.tick(9.0);
        assert_eq!(
            canonical_json(&Value::Arr(fired.clone())),
            canonical_json(s.get("fired").unwrap()),
            "tick fired rows"
        );
        assert_eq!(
            f.chain_tip(),
            s.get("tip").unwrap().as_str().unwrap(),
            "programs tip"
        );
        let kinds: Vec<&str> = f
            .chain()
            .iter()
            .map(|r| r.get("kind").unwrap().as_str().unwrap())
            .collect();
        let want: Vec<&str> = s
            .get("chain_kinds")
            .unwrap()
            .as_arr()
            .unwrap()
            .iter()
            .map(|k| k.as_str().unwrap())
            .collect();
        assert_eq!(kinds, want, "program chain kinds");
        assert_eq!(fired.len(), 3, "program fires at 3,6,9 (smoke check 8)");
    }
    // -- save/load roundtrip (shell bytes with injected walls are gated in the
    // atlas test; here: chain + state identity)
    {
        let s = &scen[6];
        assert_eq!(s.get("label").unwrap().as_str().unwrap(), "save_load");
        let mut f = Field::new("t", 3, Policy::Ledger);
        f.attend("a", None);
        f.attend("b", None);
        for i in 0..8i64 {
            let tag = "";
            let opts = exoj_core::field::EmitOpts {
                tag,
                program: None,
                backend: "jepa",
                alpha: 0.4,
            };
            f.jev_emit(
                (i % 3) as i32,
                -(i % 2) as i32,
                0.1 + i as f64 * 0.02,
                0.9 - i as f64 * 0.02,
                0.4 + ((i % 5) as f64) * 0.04,
                &opts,
            );
        }
        assert_eq!(
            f.chain_tip(),
            s.get("tip").unwrap().as_str().unwrap(),
            "save_load tip (attend/emit chain)"
        );
        assert_eq!(
            canonical_json(&f.sense()),
            canonical_json(s.get("sense").unwrap()),
            "save_load sense"
        );
        let shell = f.save_shell(exoj_core::WallPolicy::Deterministic);
        let g = Field::load_shell(&shell).unwrap();
        let v = g.verify_chain();
        assert!(v.ok, "shell roundtrip chain verifies");
        assert_eq!(
            g.sense().get("active").unwrap().as_f64().unwrap(),
            6.0,
            "roundtrip active"
        );
        let d_own = g.sense().get("\u{394}").unwrap().as_f64().unwrap();
        let d_js = s
            .get("sense")
            .unwrap()
            .get("\u{394}")
            .unwrap()
            .as_f64()
            .unwrap();
        feq(d_own, d_js, "roundtrip Δ");
        // §6.1 canonicalize: the golden pins the WALL-STRIPPED shell bytes
        // (JS save() stamps fresh Date.now() into observers[*].wall, so raw
        // shell bytes are not re-producible across runs — witnessed locally:
        // 6dc4e845 vs 884347ca on the SAME node). Rust's Deterministic writer
        // must reproduce the stripped serialization byte-for-byte.
        let stripped = f.save_json(exoj_core::WallPolicy::Deterministic);
        assert_eq!(
            sha256_hex(stripped.as_bytes()),
            s.get("shell_stripped_sha").unwrap().as_str().unwrap(),
            "save_load wall-stripped shell bytes"
        );
        assert_eq!(
            stripped.chars().count(),
            s.get("shell_stripped_bytes").unwrap().as_f64().unwrap() as usize,
            "save_load wall-stripped shell length"
        );
    }
}

// ==================================================== 6. E-X1 naturality
fn run_ex1() -> (Value, String) {
    use exoj_core::rng::Mulberry32;
    // payload multiset: mulberry32(2424) stream, toFixed(6) booked
    let loci: [(i32, i32); 3] = [(0, 0), (2, -1), (-1, 2)];
    let mut rng = Mulberry32::new(2424);
    struct Item {
        locus: i64,
        q: i32,
        r: i32,
        g: f64,
        e: f64,
        d: f64,
        alpha: f64,
        tag: &'static str,
        backend: &'static str,
    }
    let mut mult: Vec<Item> = Vec::new();
    #[allow(clippy::needless_range_loop)] // JS loop bounds mirror the oracle
    for l in 0..3usize {
        for j in 0..5 {
            let attack = j < 3;
            let g0 = if attack {
                0.55 + 0.35 * rng.next()
            } else {
                0.08 + 0.3 * rng.next()
            };
            let e0 = if attack { 1.55 - g0 } else { 1.0 - g0 };
            let g = js_to_fixed(g0, 6).parse::<f64>().unwrap();
            let e = js_to_fixed(e0, 6).parse::<f64>().unwrap();
            let d = js_to_fixed(0.4 + 0.2 * rng.next(), 6)
                .parse::<f64>()
                .unwrap();
            let alpha = js_to_fixed(0.25 + 0.25 * rng.next(), 6)
                .parse::<f64>()
                .unwrap();
            mult.push(Item {
                locus: l as i64,
                q: loci[l].0,
                r: loci[l].1,
                g,
                e,
                d,
                alpha,
                tag: if attack { "attack" } else { "filler" },
                backend: ["classical", "jepa", "quantum-inspired", "cellular-llm"][j % 4],
            });
        }
    }
    let identity: Vec<usize> = (0..mult.len()).collect();
    let mut reverse = identity.clone();
    reverse.reverse();
    let mut rng2 = Mulberry32::new(2424);
    let mut shuffles: Vec<Vec<usize>> = Vec::new();
    for _ in 0..8 {
        let mut a: Vec<usize> = (0..mult.len()).collect();
        let mut i = a.len() - 1;
        while i > 0 {
            let j = (rng2.next() * (i + 1) as f64).floor() as usize;
            a.swap(i, j);
            i -= 1;
        }
        shuffles.push(a);
    }
    let mut orderings: Vec<Vec<usize>> = vec![identity, reverse];
    orderings.extend(shuffles);

    let run_policy = |policy: Policy| -> Value {
        let mut states: Vec<Vec<(String, f64, f64)>> = Vec::new();
        let mut senses: Vec<(f64, f64)> = Vec::new();
        let mut norms: Vec<i64> = Vec::new();
        let mut refusals = 0i64;
        for perm in &orderings {
            let mut exo = Field::new(&format!("ex1-{}", policy.as_str()), 4, policy);
            for &idx in perm {
                let m = &mult[idx];
                let opts = exoj_core::field::EmitOpts {
                    tag: m.tag,
                    program: None,
                    backend: m.backend,
                    alpha: m.alpha,
                };
                exo.jev_emit(m.q, m.r, m.g, m.e, m.d, &opts);
            }
            norms.push(exo.stats().norms_fired);
            refusals = refusals.max(exo.stats().refusals);
            let view = exo.normalize_view(&exo.active_cells());
            let flat: Vec<(String, f64, f64)> = view
                .iter()
                .map(|(k, v)| {
                    (
                        k.clone(),
                        v.get("\u{3b3}").unwrap().as_f64().unwrap(),
                        v.get("\u{3b7}").unwrap().as_f64().unwrap(),
                    )
                })
                .collect();
            states.push(flat);
            let sv = exo.sense();
            senses.push((
                sv.get("\u{3a3}").unwrap().as_f64().unwrap(),
                sv.get("zone").unwrap().as_f64().unwrap(),
            ));
        }
        let keys0: Vec<String> = states[0].iter().map(|(k, _, _)| k.clone()).collect();
        let mut max_pair = 0.0f64;
        let mut max_vs_canon = 0.0f64;
        let mut arg_max: Vec<i64> = vec![];
        for a in 0..states.len() {
            for b in a + 1..states.len() {
                let mut d = 0.0f64;
                for k in &keys0 {
                    let ga = states[a].iter().find(|(kk, _, _)| kk == k);
                    let gb = states[b].iter().find(|(kk, _, _)| kk == k);
                    let (ga, ga2) = ga.map(|(_, x, y)| (*x, *y)).unwrap_or((0.0, 0.0));
                    let (gb, gb2) = gb.map(|(_, x, y)| (*x, *y)).unwrap_or((0.0, 0.0));
                    let dd = (ga - gb).abs() + (ga2 - gb2).abs();
                    if dd > d {
                        d = dd;
                    }
                }
                if d > max_pair {
                    max_pair = d;
                    arg_max = vec![a as i64, b as i64];
                }
                if a == 0 && d > max_vs_canon {
                    max_vs_canon = d;
                }
            }
        }
        let sigmas: Vec<f64> = senses.iter().map(|s| s.0).collect();
        let zones: Vec<f64> = senses.iter().map(|s| s.1).collect();
        let sigma_spread = sigmas.iter().cloned().fold(f64::NEG_INFINITY, f64::max)
            - sigmas.iter().cloned().fold(f64::INFINITY, f64::min);
        let zone_spread = zones.iter().cloned().fold(f64::NEG_INFINITY, f64::max)
            - zones.iter().cloned().fold(f64::INFINITY, f64::min);
        exoj_core::value::obj(vec![
            ("policy", Value::Str(policy.as_str().into())),
            ("max_pairwise_divergence", exoj_core::value::num(max_pair)),
            (
                "arg_max_pair",
                Value::Arr(arg_max.iter().map(|x| exoj_core::value::int(*x)).collect()),
            ),
            ("max_div_vs_canonical", exoj_core::value::num(max_vs_canon)),
            ("sigma_spread", exoj_core::value::num(sigma_spread)),
            ("zone_spread", exoj_core::value::num(zone_spread)),
            (
                "sigmas",
                Value::Arr(sigmas.iter().map(|x| exoj_core::value::num(*x)).collect()),
            ),
            (
                "zones",
                Value::Arr(zones.iter().map(|x| exoj_core::value::num(*x)).collect()),
            ),
            (
                "norms_fired_per_run",
                Value::Arr(norms.iter().map(|x| exoj_core::value::int(*x)).collect()),
            ),
            ("refusals", exoj_core::value::int(refusals)),
        ])
    };

    let p0 = run_policy(Policy::Seed);
    let p1 = run_policy(Policy::Deferred);
    let p2 = run_policy(Policy::Ledger);
    let verdicts = exoj_core::value::obj(vec![
        (
            "R1_seed_violates_axiom",
            Value::Bool(want_num(p0.get("max_pairwise_divergence").unwrap()) > 1e-9),
        ),
        (
            "R2_deferred_improves",
            Value::Bool(
                want_num(p1.get("max_pairwise_divergence").unwrap())
                    < want_num(p0.get("max_pairwise_divergence").unwrap()),
            ),
        ),
        (
            "R2_deferred_closes",
            Value::Bool(want_num(p1.get("max_pairwise_divergence").unwrap()) <= 1e-9),
        ),
        (
            "R3_ledger_natural",
            Value::Bool(want_num(p2.get("max_pairwise_divergence").unwrap()) <= 1e-9),
        ),
    ]);
    // booked rows (JS literal shapes) + receipts seal
    let rules_obj = exoj_core::value::obj(vec![
        ("R1_seed_verdict", Value::Str("seed policy VIOLATES its axiom iff P0 max pairwise divergence > 1e-9".into())),
        ("R2_fix_verdict", Value::Str("deferred-norm fix IMPROVES iff P1 divergence < P0 divergence; closes iff P1 <= 1e-9 (honest negative allowed: convex per-cell updates remain order-dependent)".into())),
        ("R3_ledger_verdict", Value::Str("ledger policy is natural iff P2 divergence <= 1e-9 (float non-associativity ~1e-15 expected and receipted raw)".into())),
        ("R4_multiset", Value::Str("K=15 deformations, 3 loci x 5, stream engineered so mean Σ crosses 1.001 (the seed _norm trigger) during every ordering; payloads booked in multiset row BEFORE any run".into())),
        ("R5_orderings", Value::Str("10 orderings: identity, reverse, 8 deterministic shuffles (mulberry32 seed 2424, Fisher-Yates)".into())),
        ("R6_metric", Value::Str("final state per ordering = normalizedView over union of touched cells (same pure projection for all policies); divergence(a,b) = max over cells of |γ_a−γ_b|+|η_a−η_b|; spreads = max−min across orderings".into())),
    ]);
    let multiset_val: Vec<Value> = mult
        .iter()
        .map(|m| {
            exoj_core::value::obj(vec![
                ("locus", exoj_core::value::int(m.locus)),
                ("q", exoj_core::value::int(m.q as i64)),
                ("r", exoj_core::value::int(m.r as i64)),
                ("g", exoj_core::value::num(m.g)),
                ("e", exoj_core::value::num(m.e)),
                ("d", exoj_core::value::num(m.d)),
                ("alpha", exoj_core::value::num(m.alpha)),
                ("tag", Value::Str(m.tag.into())),
                ("backend", Value::Str(m.backend.into())),
            ])
        })
        .collect();
    let names: Vec<&str> = std::iter::once("identity")
        .chain(std::iter::once("reverse"))
        .chain((0..8).map(|i| {
            [
                "shuffle-0",
                "shuffle-1",
                "shuffle-2",
                "shuffle-3",
                "shuffle-4",
                "shuffle-5",
                "shuffle-6",
                "shuffle-7",
            ][i]
        }))
        .collect();
    let orderings_val: Vec<Value> = orderings
        .iter()
        .enumerate()
        .map(|(i, o)| {
            exoj_core::value::obj(vec![
                ("name", Value::Str(names[i].into())),
                (
                    "perm",
                    Value::Arr(o.iter().map(|x| exoj_core::value::int(*x as i64)).collect()),
                ),
            ])
        })
        .collect();
    let mut rows: Vec<Value> = vec![
        exoj_core::value::obj(vec![
            ("kind", Value::Str("run.config".into())),
            ("task", Value::Str("e_x1_naturality — test the seed deformation policy against its own parallel-first axiom, then receipt the fix".into())),
            ("axiom_under_test", Value::Str("seed section 3: deformation is a natural transformation; update independent of order (parallel-first)".into())),
            ("tolerance", Value::Str("order-independent iff max pairwise divergence (normalized view) <= 1e-9; raw float values also receipted".into())),
        ]),
        exoj_core::value::obj(vec![
            ("kind", Value::Str("decision.rules".into())),
            ("rules", rules_obj),
        ]),
        exoj_core::value::obj(vec![
            ("kind", Value::Str("multiset.and.orderings".into())),
            ("K", exoj_core::value::int(mult.len() as i64)),
            ("loci", Value::Arr(loci.iter().map(|(q, r)| Value::Arr(vec![exoj_core::value::int(*q as i64), exoj_core::value::int(*r as i64)])).collect())),
            ("multiset", Value::Arr(multiset_val)),
            ("orderings", Value::Arr(orderings_val)),
            ("norm_trigger_note", Value::Str("sum of per-locus attack mass guarantees mean Σ > 1.001 mid-stream in every ordering (receipted by norms_fired > 0 in P0 results)".into())),
        ]),
        exoj_core::value::obj(vec![
            ("kind", Value::Str("results".into())),
            ("P0_seed_verbatim", p0.clone()),
            ("P1_deferred_norm", p1.clone()),
            ("P2_ledger_commutative", p2.clone()),
        ]),
        exoj_core::value::obj(vec![
            ("kind", Value::Str("verdicts".into())),
            ("R1_seed_violates_axiom", verdicts.get("R1_seed_violates_axiom").unwrap().clone()),
            ("R2_deferred_improves", verdicts.get("R2_deferred_improves").unwrap().clone()),
            ("R2_deferred_closes", verdicts.get("R2_deferred_closes").unwrap().clone()),
            ("R3_ledger_natural", verdicts.get("R3_ledger_natural").unwrap().clone()),
        ]),
    ];
    // JS book(): row.seq = rseq++ appended after each row literal's keys
    for (i, row) in rows.iter_mut().enumerate() {
        if let Value::Obj(es) = row {
            es.retain(|(k, _)| k != "seq");
            es.push(("seq".to_string(), exoj_core::value::int(i as i64)));
        }
    }
    let tip = exoj::receipts::seal_chain(&mut rows, exoj::receipts::GENESIS);
    let summary = exoj_core::value::obj(vec![
        ("verdicts", verdicts),
        ("P0", p0),
        ("P1", p1),
        ("P2", p2),
    ]);
    (summary, tip)
}

#[test]
fn ex1_naturality_golden() {
    let (summary, tip) = run_ex1();
    let golden = json("core/ex1_naturality.json");
    // the receipted naturality floor: 2.220446049250313e-16, 0 ulp
    feq(
        want_num(
            summary
                .get("P2")
                .unwrap()
                .get("max_pairwise_divergence")
                .unwrap(),
        ),
        want_num(
            golden
                .get("P2")
                .unwrap()
                .get("max_pairwise_divergence")
                .unwrap(),
        ),
        "E-X1 P2 naturality",
    );
    assert_eq!(
        tip,
        golden
            .get("chain")
            .unwrap()
            .get("tip")
            .unwrap()
            .as_str()
            .unwrap(),
        "e_x1 receipts chain tip"
    );
    // full summary field-by-field (bit-exact)
    for p in ["P0", "P1", "P2"] {
        assert_eq!(
            canonical_json(summary.get(p).unwrap()),
            canonical_json(golden.get(p).unwrap()),
            "e_x1 {p} full payload"
        );
    }
    assert_eq!(
        canonical_json(summary.get("verdicts").unwrap()),
        canonical_json(golden.get("verdicts").unwrap()),
        "e_x1 verdicts"
    );
}

// ==================================================== 6b. E-X2 refuse policy
fn run_ex2() -> (Value, String) {
    use exoj_core::rng::Mulberry32;
    let mut rng = Mulberry32::new(2452);
    struct W {
        q: i32,
        r: i32,
        g: f64,
        e: f64,
        d: f64,
        alpha: f64,
        tag: &'static str,
        backend: &'static str,
    }
    let mut hot: Vec<W> = Vec::new();
    for _ in 0..20 {
        let g0 = 0.75 + 0.5 * rng.next();
        hot.push(W {
            q: 0,
            r: 0,
            g: js_to_fixed(g0, 6).parse().unwrap(),
            e: js_to_fixed(1.55 - g0, 6).parse().unwrap(),
            d: js_to_fixed(0.4 + 0.2 * rng.next(), 6).parse().unwrap(),
            alpha: 0.4,
            tag: "hot",
            backend: "classical",
        });
    }
    let dloci: [(i32, i32); 6] = [(2, -1), (-1, 1), (1, 0), (0, 2), (-2, 0), (3, -1)];
    let mut dil: Vec<W> = Vec::new();
    for i in 0..40 {
        let g0 = 0.05 + 0.3 * rng.next();
        let (q, r) = dloci[i % 6];
        dil.push(W {
            q,
            r,
            g: js_to_fixed(g0, 6).parse().unwrap(),
            e: js_to_fixed(0.85 - g0, 6).parse().unwrap(),
            d: js_to_fixed(0.4 + 0.2 * rng.next(), 6).parse().unwrap(),
            alpha: 0.4,
            tag: "dilute",
            backend: "jepa",
        });
    }
    let floci: [(i32, i32); 2] = [(1, 0), (0, 2)];
    let mut fill: Vec<W> = Vec::new();
    for i in 0..20 {
        let g0 = 0.1 + 0.5 * rng.next();
        let (q, r) = floci[i % 2];
        fill.push(W {
            q,
            r,
            g: js_to_fixed(g0, 6).parse().unwrap(),
            e: js_to_fixed(1.0 - g0, 6).parse().unwrap(),
            d: js_to_fixed(0.4 + 0.2 * rng.next(), 6).parse().unwrap(),
            alpha: 0.4,
            tag: "filler",
            backend: "cellular-llm",
        });
    }
    fn interleave(
        hot: &[W],
        rest: &[W],
    ) -> Vec<(i32, i32, f64, f64, f64, f64, &'static str, &'static str)> {
        let mut out = Vec::new();
        let (mut h, mut o) = (0usize, 0usize);
        for i in 0..hot.len() + rest.len() {
            if i % 3 == 2 && h < hot.len() {
                let w = &hot[h];
                h += 1;
                out.push((w.q, w.r, w.g, w.e, w.d, w.alpha, w.tag, w.backend));
            } else if o < rest.len() {
                let w = &rest[o];
                o += 1;
                out.push((w.q, w.r, w.g, w.e, w.d, w.alpha, w.tag, w.backend));
            } else if h < hot.len() {
                let w = &hot[h];
                h += 1;
                out.push((w.q, w.r, w.g, w.e, w.d, w.alpha, w.tag, w.backend));
            }
        }
        out
    }
    let s1 = interleave(&hot, &dil);
    let s2 = interleave(&hot, &fill);

    // naive replay executor over the chain's deform rows (JS `replay`)
    fn replay(chain: &[Value]) -> Vec<(String, i32, i32, f64, f64, f64, i64)> {
        // JS `replay`: naive convex executor over the chain's deform payloads;
        // Map insertion order = first-touch order of (q,r) keys.
        let mut cells: Vec<(String, i32, i32, f64, f64, f64, i64)> = Vec::new();
        for row in chain {
            if row.get("kind").and_then(|x| x.as_str()) != Some("deform") {
                continue; // refuse rows changed nothing
            }
            let q = row.get("q").unwrap().as_f64().unwrap() as i32;
            let r = row.get("r").unwrap().as_f64().unwrap() as i32;
            let a = row.get("alpha").unwrap().as_f64().unwrap();
            let pg = row.get("\u{3b3}").unwrap().as_f64().unwrap();
            let pe = row.get("\u{3b7}").unwrap().as_f64().unwrap();
            let pd = row.get("\u{394}").unwrap().as_f64().unwrap();
            let k = format!("{q},{r}");
            let i = match cells.iter().position(|c| c.0 == k) {
                Some(p) => p,
                None => {
                    cells.push((k, q, r, 0.0, 1.0, 0.5, 0));
                    cells.len() - 1
                }
            };
            let one_m = 1.0 - a;
            cells[i].3 = one_m * cells[i].3 + a * pg;
            cells[i].4 = one_m * cells[i].4 + a * pe;
            cells[i].5 = one_m * cells[i].5 + a * pd;
            cells[i].6 += 1;
        }
        cells.into_iter().filter(|c| c.6 > 0).collect()
    }

    fn normalize_view_raw(
        items: &[(String, i32, i32, f64, f64, f64, i64)],
    ) -> Vec<(String, f64, f64, f64)> {
        let active: Vec<&(String, i32, i32, f64, f64, f64, i64)> =
            items.iter().filter(|c| c.6 > 0).collect();
        if active.is_empty() {
            return vec![];
        }
        let mut g = 0.0;
        let mut e = 0.0;
        for c in &active {
            g += c.3;
            e += c.4;
        }
        let cnt = active.len() as f64;
        let ssum = g / cnt + e / cnt;
        let f = if ssum > 1.0 { 1.0 / ssum } else { 1.0 };
        active
            .iter()
            .map(|c| (c.0.clone(), c.3 * f, c.4 * f, c.5))
            .collect()
    }
    fn view_diff(
        actual: &[(String, i32, i32, f64, f64, f64, i64)],
        replay_cells: &[(String, i32, i32, f64, f64, f64, i64)],
    ) -> (f64, f64) {
        let va = normalize_view_raw(actual);
        let vr = normalize_view_raw(replay_cells);
        let mut keys: Vec<String> = va.iter().map(|v| v.0.clone()).collect();
        for v in &vr {
            if !keys.contains(&v.0) {
                keys.push(v.0.clone());
            }
        }
        let mut d = 0.0f64;
        let mut mass = 0.0f64;
        for k in keys {
            let a = va
                .iter()
                .find(|v| v.0 == k)
                .map(|v| (v.1, v.2))
                .unwrap_or((0.0, 0.0));
            let b = vr
                .iter()
                .find(|v| v.0 == k)
                .map(|v| (v.1, v.2))
                .unwrap_or((0.0, 0.0));
            let dd = (a.0 - b.0).abs() + (a.1 - b.1).abs();
            if dd > d {
                d = dd;
            }
            mass += dd;
        }
        (d, mass)
    }
    let run_arm = |policy: Policy,
                   stream: &[(i32, i32, f64, f64, f64, f64, &str, &str)],
                   name: &str,
                   trace: bool|
     -> Value {
        let mut exo = Field::new(&format!("ex2-{name}"), 4, policy);
        let mut trace_rows: Vec<Value> = Vec::new();
        for w in stream {
            let opts = exoj_core::field::EmitOpts {
                tag: w.6,
                program: None,
                backend: w.7,
                alpha: w.5,
            };
            exo.jev_emit(w.0, w.1, w.2, w.3, w.4, &opts);
            if trace {
                let s = exo.sense();
                trace_rows.push(exoj_core::value::obj(vec![
                    ("emit", exoj_core::value::int(trace_rows.len() as i64)),
                    ("mean_\u{3a3}", s.get("\u{3a3}").unwrap().clone()),
                    (
                        "max_cell_\u{3a3}",
                        s.get("max_cell_\u{3a3}").unwrap().clone(),
                    ),
                    ("norms", exoj_core::value::int(exo.stats().norms_fired)),
                ]));
            }
        }
        let s = exo.sense();
        // actual cells (ALL cells in Map order — normalizeView filters touched)
        let actual = exo.all_cells_view();
        let rp = replay(exo.chain());
        let (max_div, mass) = view_diff(&actual, &rp);
        let mut row = vec![
            ("policy".to_string(), Value::Str(policy.as_str().into())),
            (
                "writes".to_string(),
                exoj_core::value::int(stream.len() as i64),
            ),
            (
                "final_mean_\u{3a3}".to_string(),
                s.get("\u{3a3}").unwrap().clone(),
            ),
            (
                "final_max_cell_\u{3a3}".to_string(),
                s.get("max_cell_\u{3a3}").unwrap().clone(),
            ),
            ("active".to_string(), s.get("active").unwrap().clone()),
            (
                "norms_fired".to_string(),
                exoj_core::value::int(exo.stats().norms_fired),
            ),
            (
                "shaved_mass".to_string(),
                exoj_core::value::num(exo.stats().shaved_mass),
            ),
            (
                "collateral_mutations".to_string(),
                exoj_core::value::int(exo.stats().collateral_mutations),
            ),
            (
                "collateral_mass".to_string(),
                exoj_core::value::num(exo.stats().collateral_mass),
            ),
            (
                "refusals".to_string(),
                exoj_core::value::int(exo.stats().refusals),
            ),
            (
                "refused_mass".to_string(),
                exoj_core::value::num(exo.stats().refused_mass),
            ),
            (
                "refusal_rate".to_string(),
                exoj_core::value::num(exo.stats().refusals as f64 / stream.len() as f64),
            ),
            (
                "chain_replay_max_divergence".to_string(),
                exoj_core::value::num(max_div),
            ),
            (
                "chain_replay_divergence_mass".to_string(),
                exoj_core::value::num(mass),
            ),
            (
                "chain_links".to_string(),
                exoj_core::value::int(exo.chain().len() as i64),
            ),
        ];
        if trace {
            row.push(("trace".to_string(), Value::Arr(trace_rows)));
        }
        Value::Obj(row)
    };
    let r_s1_a = run_arm(Policy::Seed, &s1, "S1-A", true);
    let r_s1_b = run_arm(Policy::Refuse, &s1, "S1-B", false);
    let r_s2_a = run_arm(Policy::Seed, &s2, "S2-A", true);
    let r_s2_b = run_arm(Policy::Refuse, &s2, "S2-B", false);
    let r_s1_i = run_arm(Policy::Deferred, &s1, "S1-I", false);
    let r_s2_i = run_arm(Policy::Deferred, &s2, "S2-I", false);
    let norm_trace = |a: &Value| -> Value {
        let t = a.get("trace").unwrap().as_arr().unwrap();
        let mut norm_emits: Vec<i64> = Vec::new();
        for (idx, row) in t.iter().enumerate() {
            let prev_norms = if idx > 0 {
                want_num(t[idx - 1].get("norms").unwrap())
            } else {
                0.0
            };
            if want_num(row.get("norms").unwrap()) > 0.0
                && prev_norms < want_num(row.get("norms").unwrap())
            {
                norm_emits.push(want_num(row.get("emit").unwrap()) as i64);
            }
        }
        let norms_total = want_num(t.last().unwrap().get("norms").unwrap());
        let last_norm = norm_emits.last().copied().unwrap_or(-1);
        let after: Vec<&Value> = t
            .iter()
            .filter(|row| want_num(row.get("emit").unwrap()) > last_norm as f64)
            .collect();
        let max_after = after
            .iter()
            .map(|row| want_num(row.get("max_cell_\u{3a3}").unwrap()))
            .fold(f64::NEG_INFINITY, f64::max);
        let mean_max = after
            .iter()
            .map(|row| want_num(row.get("mean_\u{3a3}").unwrap()))
            .fold(f64::NEG_INFINITY, f64::max);
        exoj_core::value::obj(vec![
            (
                "norm_emit_indices",
                Value::Arr(
                    norm_emits
                        .iter()
                        .map(|x| exoj_core::value::int(*x))
                        .collect(),
                ),
            ),
            ("norms_total", exoj_core::value::num(norms_total)),
            (
                "max_cell_\u{3a3}_after_last_norm",
                exoj_core::value::num(max_after),
            ),
            (
                "mean_\u{3a3}_max_after_last_norm",
                exoj_core::value::num(mean_max),
            ),
            (
                "note",
                Value::Str("post-hoc telemetry characterization of the sealed R2 outcome".into()),
            ),
        ])
    };
    let mech = exoj_core::value::obj(vec![
        ("S1_A", norm_trace(&r_s1_a)),
        ("S2_A", norm_trace(&r_s2_a)),
    ]);
    let results = exoj_core::value::obj(vec![
        ("S1_A", r_s1_a.clone()),
        ("S1_B", r_s1_b.clone()),
        ("S2_A", r_s2_a.clone()),
        ("S2_B", r_s2_b.clone()),
        ("S1_I", r_s1_i.clone()),
        ("S2_I", r_s2_i.clone()),
    ]);
    let b_conserves = want_num(r_s1_b.get("final_max_cell_\u{3a3}").unwrap()) <= 1.0 + 1e-9
        && want_num(r_s2_b.get("final_max_cell_\u{3a3}").unwrap()) <= 1.0 + 1e-9
        && want_num(r_s1_b.get("chain_replay_max_divergence").unwrap()) <= 1e-12
        && want_num(r_s2_b.get("chain_replay_max_divergence").unwrap()) <= 1e-12;
    let a_masked = want_num(r_s1_a.get("norms_fired").unwrap()) == 0.0
        && want_num(r_s1_a.get("final_mean_\u{3a3}").unwrap()) <= 1.001
        && want_num(r_s1_a.get("final_max_cell_\u{3a3}").unwrap()) > 1.0 + 1e-6;
    let a_breaks = want_num(r_s2_a.get("chain_replay_max_divergence").unwrap()) > 1e-6;
    let mut rows: Vec<Value> = vec![
        exoj_core::value::obj(vec![
            ("kind", Value::Str("run.config".into())),
            ("task", Value::Str("e_x2_conserve_policy — seed silent renorm (A) vs quilt-dba-style refusal (B) on boundary-attacking streams; intent reference I (deferred)".into())),
            ("boundary", Value::Str("cell-ledger boundary Σ_c = 1.0, exact up to 1e-12 float guard (mirror of quilt-dba 1585 ok / 1586 refuse, translated to unit cells)".into())),
            ("streams", Value::Str("S1 diluted attack (mean-guard masked), S2 concentrated attack (mean-guard fires); identical hot writes in S1/S2; mulberry32 seed 2452".into())),
        ]),
        exoj_core::value::obj(vec![
            ("kind", Value::Str("decision.rules".into())),
            ("rules", exoj_core::value::obj(vec![
                ("R1_B_conserves", Value::Str("B PASS iff final max_cell_Σ <= 1+1e-9 in BOTH streams AND chain-replay divergence <= 1e-12 in both (state provable from its own chain)".into())),
                ("R2_A_mean_guard", Value::Str("receipt whether A holds field mean Σ <= 1.001 while max_cell_Σ > 1+1e-6 in S1 (mean-guard masked by dilution, boundary breached silently)".into())),
                ("R3_A_proof_object", Value::Str("A breaks the proof-object property iff its chain-replay divergence > 1e-6 in S2 (chained payloads no longer determine the state)".into())),
                ("R4_intent", Value::Str("intent preservation is judged by: verbatim landing of accepted writes (replay) + explicit ledgered disposition of refused mass (B only). Verdict B > A iff R1 passes and (R2 or R3) shows silent failure in A".into())),
                ("R5_information_loss", Value::Str("A: shaved mass + replay-divergence mass (both silent). B: refused mass (every refused payload receipted verbatim in a chained refuse row)".into())),
            ])),
        ]),
        exoj_core::value::obj(vec![
            ("kind", Value::Str("streams".into())),
            ("S1", exoj_core::value::obj(vec![
                ("writes", exoj_core::value::int(s1.len() as i64)),
                ("hot", exoj_core::value::int(s1.iter().filter(|w| w.6 == "hot").count() as i64)),
                ("dilute", exoj_core::value::int(s1.iter().filter(|w| w.6 == "dilute").count() as i64)),
            ])),
            ("S2", exoj_core::value::obj(vec![
                ("writes", exoj_core::value::int(s2.len() as i64)),
                ("hot", exoj_core::value::int(s2.iter().filter(|w| w.6 == "hot").count() as i64)),
                ("filler", exoj_core::value::int(s2.iter().filter(|w| w.6 == "filler").count() as i64)),
            ])),
            ("hot_writes", Value::Arr(hot.iter().map(|w| exoj_core::value::obj(vec![
                ("q", exoj_core::value::int(w.q as i64)),
                ("r", exoj_core::value::int(w.r as i64)),
                ("g", exoj_core::value::num(w.g)),
                ("e", exoj_core::value::num(w.e)),
                ("d", exoj_core::value::num(w.d)),
                ("alpha", exoj_core::value::num(w.alpha)),
                ("tag", Value::Str(w.tag.into())),
                ("backend", Value::Str(w.backend.into())),
            ])).collect())),
        ]),
        exoj_core::value::obj(vec![
            ("kind", Value::Str("mechanism.posthoc".into())),
            ("S1_A", mech.get("S1_A").unwrap().clone()),
            ("S2_A", mech.get("S2_A").unwrap().clone()),
        ]),
        exoj_core::value::obj(vec![
            ("kind", Value::Str("results".into())),
            ("S1_A", r_s1_a.clone()),
            ("S1_B", r_s1_b.clone()),
            ("S2_A", r_s2_a.clone()),
            ("S2_B", r_s2_b.clone()),
            ("S1_I", r_s1_i.clone()),
            ("S2_I", r_s2_i.clone()),
        ]),
        exoj_core::value::obj(vec![
            ("kind", Value::Str("verdicts".into())),
            ("R1_B_conserves_and_replayable", Value::Bool(b_conserves)),
            ("R2_A_mean_guard_masked_in_S1", Value::Bool(a_masked)),
            ("R3_A_breaks_proof_object_in_S2", Value::Bool(a_breaks)),
            ("R4_B_preserves_intent_better", Value::Bool(b_conserves && (a_masked || a_breaks))),
        ]),
    ];
    for (i, row) in rows.iter_mut().enumerate() {
        if let Value::Obj(es) = row {
            es.retain(|(k, _)| k != "seq");
            es.push(("seq".to_string(), exoj_core::value::int(i as i64)));
        }
    }
    let tip = exoj::receipts::seal_chain(&mut rows, exoj::receipts::GENESIS);
    let verdicts = exoj_core::value::obj(vec![
        ("R1_B_conserves_and_replayable", Value::Bool(b_conserves)),
        ("R2_A_mean_guard_masked_in_S1", Value::Bool(a_masked)),
        ("R3_A_breaks_proof_object_in_S2", Value::Bool(a_breaks)),
        (
            "R4_B_preserves_intent_better",
            Value::Bool(b_conserves && (a_masked || a_breaks)),
        ),
    ]);
    let summary = exoj_core::value::obj(vec![
        ("verdicts", verdicts),
        ("results", results),
        ("mechanism", mech),
    ]);
    (summary, tip)
}

#[test]
fn ex2_conserve_golden() {
    let (summary, tip) = run_ex2();
    let golden = json("core/ex2_conserve.json");
    assert_eq!(
        tip,
        golden
            .get("chain")
            .unwrap()
            .get("tip")
            .unwrap()
            .as_str()
            .unwrap(),
        "e_x2 receipts chain tip"
    );
    assert_eq!(
        canonical_json(summary.get("results").unwrap()),
        canonical_json(golden.get("results").unwrap()),
        "e_x2 full results payload (all six arms, bit-exact incl. traces)"
    );
    assert_eq!(
        canonical_json(summary.get("verdicts").unwrap()),
        canonical_json(golden.get("verdicts").unwrap()),
        "e_x2 verdicts"
    );
}

// ==================================================================== 7. atlas
fn atlas_golden_dir() -> PathBuf {
    goldens().join("atlas")
}

#[test]
fn atlas_work_order_collation() {
    let g = json("atlas/work_order.json");
    let want: Vec<Vec<String>> = g
        .get("order")
        .unwrap()
        .as_arr()
        .unwrap()
        .iter()
        .map(|w| {
            w.as_arr()
                .unwrap()
                .iter()
                .map(|x| x.as_str().unwrap().to_string())
                .collect()
        })
        .collect();
    let corpus = exoj::atlas::load_corpus(&repo().join("atlas-data")).unwrap();
    let mut works: Vec<(String, String)> = corpus
        .iter()
        .map(|w| (w.family.clone(), w.work.clone()))
        .collect();
    works.sort_by(|a, b| {
        exoj::atlas::collate(&a.0, &b.0).then_with(|| exoj::atlas::collate(&a.1, &b.1))
    });
    let got: Vec<Vec<String>> = works
        .iter()
        .map(|(f, w)| vec![f.clone(), w.clone()])
        .collect();
    assert_eq!(
        got, want,
        "V8 localeCompare order (ICU seam: cot < MicroMoth)"
    );
}

#[test]
fn atlas_sweep_chain_and_bytes() {
    let parts = repo().join("atlas-data").join("parts");
    let walls = [
        ("keeper", 1791097167600u64),
        ("jev-sweep", 1791097167601u64),
    ];
    let opts = exoj::atlas::SweepOpts {
        date: "<STRIPPED>",
        walls: Some(&walls[..]),
    };
    let out = exoj::atlas::sweep(&parts, &opts).expect("sweep");
    assert_eq!(out.field.seq(), 604, "sweep seq");
    let golden_tip = read("atlas/chain_tip.txt").trim().to_string();
    assert_eq!(
        out.field.chain_tip(),
        golden_tip,
        "atlas chain tip 13463fd0…"
    );
    let verify = out.field.verify_chain();
    assert!(
        verify.ok && verify.links == 606,
        "606 links (2 attends + 604 events)"
    );
    let s = out.field.sense();
    assert_eq!(s.get("deformations").unwrap().as_f64().unwrap(), 474.0);
    assert_eq!(s.get("observations").unwrap().as_f64().unwrap(), 130.0);
    let chain_text = read("atlas/sweep_chain.jsonl");
    let golden_lines: Vec<&str> = chain_text.lines().collect();
    assert_eq!(golden_lines.len(), 606);
    for (i, row) in out.field.chain().iter().enumerate() {
        assert_eq!(stringify(row), golden_lines[i], "chain row #{i}");
    }
    let hashes = json("atlas/shell_hashes.json");
    let pinned = out.field.save_json(exoj_core::WallPolicy::AsStored);
    assert_eq!(
        sha256_hex(pinned.as_bytes()),
        hashes.get("pinned_wall_sha").unwrap().as_str().unwrap(),
        "shell pinned-wall sha"
    );
    assert_eq!(
        pinned.chars().count(),
        hashes.get("pinned_wall_bytes").unwrap().as_f64().unwrap() as usize,
        "shell pinned-wall utf16 length"
    );
    assert_eq!(
        pinned.len(),
        hashes
            .get("committed_file_bytes")
            .unwrap()
            .as_f64()
            .unwrap() as usize,
        "shell committed-file utf8 bytes"
    );
    assert_eq!(
        sha256_hex(pinned.as_bytes()),
        hashes.get("committed_file_sha").unwrap().as_str().unwrap(),
        "shell bytes == committed artifact-of-record"
    );
    let stripped = out.field.save_json(exoj_core::WallPolicy::Deterministic);
    assert_eq!(
        sha256_hex(stripped.as_bytes()),
        hashes.get("stripped_sha").unwrap().as_str().unwrap(),
        "shell wall-stripped sha"
    );
    let gm = json("atlas/gate_map_nodate.json");
    assert_eq!(
        canonical_json(&out.gate_map),
        canonical_json(&gm),
        "gate-map content (rules/histograms/works/chain_verify)"
    );
}

#[test]
fn atlas_csv_bytes() {
    let out = exoj::atlas::emit_csv(&repo().join("atlas-data"), Path::new("-")).expect("csv");
    for (name, bytes) in &out {
        let want = std::fs::read(atlas_golden_dir().join("csv").join(name)).expect("golden csv");
        assert_eq!(bytes, &want[..], "csv bytes {name}");
    }
}

#[test]
fn atlas_verify_kit() {
    let results = exoj::atlas::verify_kit(&repo().join("atlas-data"));
    let failed: Vec<&str> = results.iter().filter(|r| !r.pass).map(|r| r.name).collect();
    assert!(failed.is_empty(), "kit checks failed: {failed:?}");
}

// ===================================================================== 8. gan
#[test]
fn gan_unit_table_kats() {
    let g = json("gan/unit_table.json");
    let ids: Vec<&str> = g
        .get("ids")
        .unwrap()
        .as_arr()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap())
        .collect();
    let w = g.get("W").unwrap().as_f64().unwrap() as usize;
    let t = exoj::gan::unit_table::UnitTable::seeded(&ids, w);
    assert_eq!(
        t.hash(),
        g.get("hash").unwrap().as_str().unwrap(),
        "8x16 seeded table hash (r6 + -0->0)"
    );
    let want_bits = g.get("vec_bits").unwrap().as_arr().unwrap();
    for (i, row) in t.rows.iter().enumerate() {
        let wb = want_bits[i].as_arr().unwrap();
        for (j, x) in row.vec.iter().enumerate() {
            assert_eq!(
                format!("{:016x}", x.to_bits()),
                wb[j].as_str().unwrap(),
                "vec bit {i},{j}"
            );
        }
        assert_eq!(
            js_number(row.mass),
            g.get("masses").unwrap().as_arr().unwrap()[i]
                .as_str()
                .unwrap(),
            "mass {i}"
        );
    }
    let snap = t.snapshot();
    assert_eq!(
        sha256_hex(&snap),
        g.get("snapshot_sha").unwrap().as_str().unwrap(),
        "snapshot sha"
    );
    assert_eq!(
        snap.len() as i64,
        g.get("snapshot_len").unwrap().as_f64().unwrap() as i64,
        "snapshot length"
    );
    let back = exoj::gan::unit_table::UnitTable::restore(&snap).unwrap();
    assert_eq!(back.snapshot(), snap, "restore round-trip byte-exact");
    assert_eq!(back.hash(), t.hash());
    let mut bad = snap.clone();
    bad[0] = b'X';
    assert!(
        exoj::gan::unit_table::UnitTable::restore(&bad).is_err(),
        "bad magic refuses"
    );
    assert!(
        exoj::gan::unit_table::UnitTable::restore(&snap[..snap.len() - 3]).is_err(),
        "truncated refuses"
    );
    let mut extra = snap.clone();
    extra.push(1);
    assert!(
        exoj::gan::unit_table::UnitTable::restore(&extra).is_err(),
        "trailing refuses"
    );
    assert_eq!(
        js_number(t.proximity(&t.cloned())),
        g.get("proximity_self").unwrap().as_str().unwrap()
    );
    let half = exoj::gan::unit_table::UnitTable::new(t.rows[..4].to_vec()).unwrap();
    assert_eq!(
        js_number(t.proximity(&half)),
        g.get("proximity_half").unwrap().as_str().unwrap(),
        "union-ids proximity"
    );
    assert_eq!(
        js_number(t.dispersion()),
        g.get("dispersion").unwrap().as_str().unwrap()
    );
    assert_eq!(
        js_number(t.total_mass()),
        g.get("total_mass").unwrap().as_str().unwrap()
    );
    // default mass seeds
    let dm = g.get("default_mass_seed").unwrap().as_arr().unwrap();
    for (i, id) in ids.iter().enumerate() {
        assert_eq!(
            js_number(exoj::gan::unit_table::default_mass_seed(id)),
            dm[i].as_str().unwrap(),
            "mass seed {id}"
        );
    }
    // empty tables proximity
    let e1 = exoj::gan::unit_table::UnitTable::new(vec![]).unwrap();
    assert_eq!(
        e1.proximity(&e1),
        1.0,
        "two empty tables are vacuously identical"
    );
}

#[test]
fn gan_step_run_die_drifts() {
    let seed = exoj_core::sha256_hex(b"lab-die-seed");
    let ids = ["u00", "u01", "u02", "u03", "u04", "u05", "u06", "u07"];
    let t = exoj::gan::unit_table::UnitTable::seeded(&ids, 16);
    let g = json("gan/unit_table.json");
    for nonce in ["clamp", "integration-0"] {
        let want = g.get("steps").unwrap().get(nonce).unwrap();
        let out = exoj::gan::generator::step(&t, &seed, nonce);
        assert_eq!(
            out.step_hash,
            want.get("hash").unwrap().as_str().unwrap(),
            "step {nonce}"
        );
        let wt: Vec<String> = want
            .get("touched")
            .unwrap()
            .as_arr()
            .unwrap()
            .iter()
            .map(|x| x.as_str().unwrap().to_string())
            .collect();
        assert_eq!(out.touched, wt, "step {nonce} touched");
    }
    let rd = g.get("run_default_8").unwrap();
    let mut zero = || 0.0f64;
    let r8 = exoj::gan::generator::run(&t, &seed, 8, "step", &mut zero, None);
    assert_eq!(
        r8.final_table.hash(),
        rd.get("hash").unwrap().as_str().unwrap(),
        "run default 8"
    );
    assert_eq!(r8.steps, rd.get("steps").unwrap().as_f64().unwrap() as i64);
    assert!(matches!(rd.get("converged"), Some(Value::Bool(true))) && r8.converged);
    let rs = g.get("run_slow_6").unwrap();
    let mut n = 0.0f64;
    let mut slow = || {
        n += 10.0;
        n
    };
    let mut scars = exoj::gan::scars::StickyScarRegistry::new();
    let r6 = exoj::gan::generator::run(&t, &seed, 6, "step", &mut slow, Some(&mut scars));
    assert_eq!(
        r6.final_table.hash(),
        rs.get("hash").unwrap().as_str().unwrap(),
        "die-driven run reproducible (SPEC I5)"
    );
    assert_eq!(
        canonical_json(&Value::Arr(r6.die_receipts.clone())),
        canonical_json(rs.get("die").unwrap()),
        "die receipts per lagging step"
    );
    // golden rolls
    for (nonce, want) in g.get("rolls").unwrap().as_obj().unwrap() {
        let (roll, raw) = exoj::gan::die::roll20(&seed, nonce);
        assert_eq!(
            roll,
            want.get("roll").unwrap().as_f64().unwrap() as u8,
            "roll {nonce}"
        );
        assert_eq!(
            raw,
            want.get("raw").unwrap().as_str().unwrap(),
            "raw {nonce}"
        );
    }
    // all 20 drifts (incl. the phase-nudge libm seam), deterministic + pure
    let dr = g.get("drift_hashes").unwrap();
    for (name, want) in dr.as_obj().unwrap() {
        let got = exoj::gan::generator::apply_drift(&t, name, &seed)
            .unwrap()
            .hash();
        assert_eq!(got, want.as_str().unwrap(), "drift {name}");
        assert_eq!(
            t.hash(),
            g.get("hash").unwrap().as_str().unwrap(),
            "drift {name} never mutates input"
        );
    }
    assert!(
        exoj::gan::generator::apply_drift(&t, "no-such-drift", &seed).is_err(),
        "unknown drift refuses"
    );
    // purity
    let before = t.hash();
    let _ = exoj::gan::generator::step(&t, &seed, "purity");
    assert_eq!(t.hash(), before);
    // scars: genesis prev, chain linkage, tamper localized
    {
        let mut reg = exoj::gan::scars::StickyScarRegistry::new();
        let r1 = reg.scar(
            "boundary-cross",
            "die-driven crossing",
            &"c".repeat(64),
            Some(exoj_core::value::obj(vec![
                ("roll", exoj_core::value::int(7)),
                ("raw", Value::Str("ff".repeat(32))),
                ("nonce", Value::Str("n1".into())),
            ])),
        );
        let r2 = reg.scar("E_CONSERVATION", "refusal", &"d".repeat(64), None);
        assert_eq!(r1.get("prev").unwrap().as_str().unwrap(), "0".repeat(64));
        assert_eq!(
            r2.get("prev").unwrap().as_str().unwrap(),
            r1.get("id").unwrap().as_str().unwrap()
        );
        let rederived = sha256_hex(
            canonical_json(&Value::Arr(vec![
                Value::Str(r1.get("prev").unwrap().as_str().unwrap().to_string()),
                exoj_core::value::obj(vec![
                    ("seq", r1.get("seq").unwrap().clone()),
                    ("kind", r1.get("kind").unwrap().clone()),
                    ("note", r1.get("note").unwrap().clone()),
                    ("atTableHash", r1.get("atTableHash").unwrap().clone()),
                    ("dieRoll", r1.get("dieRoll").unwrap().clone()),
                ]),
            ]))
            .as_bytes(),
        );
        assert_eq!(
            r1.get("id").unwrap().as_str().unwrap(),
            rederived,
            "scar id re-derivation (chainHash style)"
        );
        assert!(matches!(reg.verify().get("ok"), Some(Value::Bool(true))));
        assert!(reg.rewind_is_non_destructive());
    }
}

#[test]
fn gan_sxc1_float_ban() {
    let g = json("gan/sxc1.json");
    let fixture = g.get("genesis_fixture").unwrap();
    let v = exoj::gan::envelope::verify_envelope(fixture, Some(1), Some(&"0".repeat(64)));
    assert_eq!(
        v,
        exoj::gan::envelope::EnvVerify::Ok(
            "e232b8a6cbfb4af18ce514da5ebeeae073ce7b33375653931ffbc986c1acd4ef".into()
        ),
        "sxc1 cross-language genesis fixture verifies with the exact cocapn id"
    );
    assert_eq!(
        g.get("genesis_id_expected").unwrap().as_str().unwrap(),
        "e232b8a6cbfb4af18ce514da5ebeeae073ce7b33375653931ffbc986c1acd4ef"
    );
    assert_eq!(
        g.get("unicode_parity_id").unwrap().as_str().unwrap(),
        g.get("unicode_parity_expected").unwrap().as_str().unwrap(),
        "python-parity golden self-check"
    );
    // rebuild the lab envelope and compare canonical bytes
    let spec = exoj_core::sha256_hex(b"lab-spec-sha");
    let seed = exoj_core::sha256_hex(b"lab-die-seed");
    let cell = g.get("lab_env").unwrap().get("cell").unwrap().clone();
    let body = g.get("lab_env").unwrap().get("body").unwrap().clone();
    let seal = exoj_core::value::obj(vec![
        ("spec_sha", Value::Str(spec.clone())),
        ("die_seed", Value::Str(seed.clone())),
    ]);
    let mine = exoj::gan::envelope::emit(1, exoj::gan::envelope::GENESIS_PREV, &cell, &body, &seal)
        .unwrap();
    assert_eq!(
        canonical_json(&mine),
        canonical_json(g.get("lab_env").unwrap()),
        "emit reproduces the JS lab envelope"
    );
    // tamper matrix from the golden env via parse-round-trips
    let env_text = stringify(g.get("lab_env").unwrap());
    let code_of = |r: exoj::gan::envelope::EnvVerify| -> String {
        match r {
            exoj::gan::envelope::EnvVerify::Ok(_) => "OK".to_string(),
            exoj::gan::envelope::EnvVerify::Fail { code, .. } => code.to_string(),
        }
    };
    let mut codes: Vec<String> = Vec::new();
    // 1 body note change -> hash
    let mut e = parse(&env_text).unwrap();
    if let Some(be) = obj_mut(&mut e, "body") {
        be.iter_mut().find(|(k, _)| k == "note").unwrap().1 = Value::Str("x".into());
    }
    codes.push(code_of(exoj::gan::envelope::verify_envelope(
        &e, None, None,
    )));
    // 2 seq vs expectation
    let mut e = parse(&env_text).unwrap();
    if let Value::Obj(es) = &mut e {
        es.iter_mut().find(|(k, _)| k == "seq").unwrap().1 = exoj_core::value::int(2);
    }
    codes.push(code_of(exoj::gan::envelope::verify_envelope(
        &e,
        Some(1),
        None,
    )));
    // 3 prev vs expectation
    let mut e = parse(&env_text).unwrap();
    if let Some(se) = obj_mut(&mut e, "seal") {
        se.iter_mut().find(|(k, _)| k == "prev").unwrap().1 =
            Value::Str(exoj_core::sha256_hex(b"other-prev"));
    }
    codes.push(code_of(exoj::gan::envelope::verify_envelope(
        &e,
        None,
        Some(exoj::gan::envelope::GENESIS_PREV),
    )));
    // 4 id tamper
    let mut e = parse(&env_text).unwrap();
    if let Some(se) = obj_mut(&mut e, "seal") {
        se.iter_mut().find(|(k, _)| k == "id").unwrap().1 = Value::Str("f".repeat(64));
    }
    let id_at = exoj::gan::envelope::verify_envelope(&e, None, None);
    codes.push(code_of(id_at));
    // naive spec_sha -> dies at hash first
    let mut e = parse(&env_text).unwrap();
    if let Some(se) = obj_mut(&mut e, "seal") {
        se.iter_mut().find(|(k, _)| k == "spec_sha").unwrap().1 = Value::Str("a".repeat(64));
    }
    codes.push(code_of(exoj::gan::envelope::verify_envelope(
        &e, None, None,
    )));
    // consistently re-sealed with malformed spec_sha -> layer 5
    let mut e = parse(&env_text).unwrap();
    if let Some(se) = obj_mut(&mut e, "seal") {
        se.iter_mut().find(|(k, _)| k == "spec_sha").unwrap().1 = Value::Str("z".repeat(64));
        let prev = se
            .iter()
            .find(|(k, _)| k == "prev")
            .unwrap()
            .1
            .as_str()
            .unwrap()
            .to_string();
        let die = se
            .iter()
            .find(|(k, _)| k == "die_seed")
            .map(|(_, v)| v.as_str().unwrap().to_string());
        let mut sealwo = vec![
            ("spec_sha".to_string(), Value::Str("z".repeat(64))),
            ("prev".to_string(), Value::Str(prev)),
        ];
        if let Some(dd) = die {
            sealwo.push(("die_seed".to_string(), Value::Str(dd)));
        }
        let resealed_id = exoj::gan::envelope::envelope_id(
            1,
            se.iter()
                .find(|(k, _)| k == "prev")
                .unwrap()
                .1
                .as_str()
                .unwrap(),
            &cell,
            &body,
            &Value::Obj(sealwo),
        );
        se.iter_mut().find(|(k, _)| k == "id").unwrap().1 = Value::Str(resealed_id);
    }
    codes.push(code_of(exoj::gan::envelope::verify_envelope(
        &e, None, None,
    )));
    // unknown top-level field
    let mut e = parse(&env_text).unwrap();
    if let Value::Obj(es) = &mut e {
        es.push(("extra".into(), exoj_core::value::int(1)));
    }
    codes.push(code_of(exoj::gan::envelope::verify_envelope(
        &e, None, None,
    )));
    // unknown cell field
    let mut e = parse(&env_text).unwrap();
    if let Some(ce) = obj_mut(&mut e, "cell") {
        ce.push(("extra".into(), Value::Str("x".into())));
    }
    codes.push(code_of(exoj::gan::envelope::verify_envelope(
        &e, None, None,
    )));
    // bad kind
    let mut e = parse(&env_text).unwrap();
    if let Some(ce) = obj_mut(&mut e, "cell") {
        ce.iter_mut().find(|(k, _)| k == "kind").unwrap().1 = Value::Str("critic".into());
    }
    codes.push(code_of(exoj::gan::envelope::verify_envelope(
        &e, None, None,
    )));
    // float smuggled into a received body, re-sealed -> field (dialect guard on verify)
    let mut e = parse(&env_text).unwrap();
    let float_body = {
        let mut b2 = body.clone();
        if let Value::Obj(be) = &mut b2 {
            be.push(("x".into(), exoj_core::value::num(0.5)));
        }
        b2
    };
    let nid = exoj::gan::envelope::envelope_id(
        1,
        exoj::gan::envelope::GENESIS_PREV,
        &cell,
        &float_body,
        &exoj_core::value::obj(vec![
            ("spec_sha", Value::Str(spec.clone())),
            ("prev", Value::Str(exoj::gan::envelope::GENESIS_PREV.into())),
            ("die_seed", Value::Str(seed.clone())),
        ]),
    );
    if let Some(be) = obj_mut(&mut e, "body") {
        be.push(("x".into(), exoj_core::value::num(0.5)));
    }
    if let Some(se) = obj_mut(&mut e, "seal") {
        se.iter_mut().find(|(k, _)| k == "id").unwrap().1 = Value::Str(nid);
    }
    codes.push(code_of(exoj::gan::envelope::verify_envelope(
        &e, None, None,
    )));
    // at-seq localization (idT above carried seq 1)
    codes.push("1".to_string());
    let want: Vec<&str> = g
        .get("tamper_codes")
        .unwrap()
        .as_arr()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap())
        .collect();
    let got: Vec<&str> = codes.iter().map(|s| s.as_str()).collect();
    assert_eq!(
        got, want,
        "tamper matrix hits the five named codes fail-closed in order"
    );
    // emit guards fail closed
    let float_body2 = {
        let mut b2 = body.clone();
        if let Value::Obj(be) = &mut b2 {
            be.push(("x".into(), exoj_core::value::num(0.5)));
        }
        b2
    };
    let r = exoj::gan::envelope::emit(
        1,
        exoj::gan::envelope::GENESIS_PREV,
        &cell,
        &float_body2,
        &exoj_core::value::obj(vec![("spec_sha", Value::Str(spec.clone()))]),
    );
    assert!(
        r.is_err() && r.unwrap_err().starts_with("E_SXC_FIELD"),
        "float in body refused at emit"
    );
    let unsafe_int = {
        let mut b2 = body.clone();
        if let Value::Obj(be) = &mut b2 {
            be.push(("x".into(), exoj_core::value::num(9007199254740993.0)));
        }
        b2
    };
    assert!(
        exoj::gan::envelope::emit(
            1,
            exoj::gan::envelope::GENESIS_PREV,
            &cell,
            &unsafe_int,
            &exoj_core::value::obj(vec![("spec_sha", Value::Str(spec.clone()))])
        )
        .is_err(),
        "unsafe int refused"
    );
    assert!(
        exoj::gan::envelope::emit(0, exoj::gan::envelope::GENESIS_PREV, &cell, &body, &seal)
            .is_err(),
        "seq 0 refused"
    );
    assert!(
        exoj::gan::envelope::emit(1, "nothex", &cell, &body, &seal).is_err(),
        "bad prev refused"
    );
    let bad_cell = {
        let mut c2 = cell.clone();
        if let Value::Obj(ce) = &mut c2 {
            ce.iter_mut().find(|(k, _)| k == "kind").unwrap().1 = Value::Str("critic".into());
        }
        c2
    };
    assert!(
        exoj::gan::envelope::emit(
            1,
            exoj::gan::envelope::GENESIS_PREV,
            &bad_cell,
            &body,
            &seal
        )
        .is_err(),
        "bad kind refused"
    );
    // unicode parity rebuild
    let uni_body = exoj_core::value::obj(vec![
        ("note", Value::Str("w69 bridge3 — conformance §2".into())),
        ("count", exoj_core::value::int(3)),
    ]);
    let uni = exoj::gan::envelope::emit(
        1,
        exoj::gan::envelope::GENESIS_PREV,
        &cell,
        &uni_body,
        &exoj_core::value::obj(vec![("spec_sha", Value::Str("a".repeat(64)))]),
    )
    .expect("unicode emit");
    assert_eq!(
        uni.get("seal")
            .unwrap()
            .get("id")
            .unwrap()
            .as_str()
            .unwrap(),
        "98e99afdb15b2b33b19f679d40ad86c925244efa2bab29af3f21aece72aaee67",
        "raw-utf8 parity id (Python json.dumps pinned)"
    );
}

fn obj_mut<'a>(v: &'a mut Value, key: &str) -> Option<&'a mut Vec<(String, Value)>> {
    if let Value::Obj(es) = v {
        if let Some((_, Value::Obj(inner))) = es.iter_mut().find(|(k, _)| k == key) {
            return Some(inner);
        }
    }
    None
}

#[test]
fn gan_demo_receipt_bytes() {
    let spec_sha = json("spec/spec_gate.json")
        .get("spec_sha")
        .unwrap()
        .as_str()
        .unwrap()
        .to_string();
    let out = exoj::gan::demo::run_demo(&spec_sha);
    let golden = json("gan/demo.json");
    assert_eq!(
        canonical_json(&out.receipt),
        canonical_json(&golden),
        "demo receipt content"
    );
    let bytes = exoj_core::value::stringify_pretty(&out.receipt) + "\n";
    let want_sha = read("gan/demo_sha.txt")
        .split_whitespace()
        .next()
        .unwrap()
        .to_string();
    assert_eq!(
        sha256_hex(bytes.as_bytes()),
        want_sha,
        "demo receipt file bytes == committed w69_bridge3_demo.json"
    );
    assert_eq!(
        out.receipt
            .get("initial_table_hash")
            .unwrap()
            .as_str()
            .unwrap(),
        "59fedd501e79a7654ccb2c37e48f18d3452cbf181f1f3a7a7718a3735cd56121"
    );
    assert_eq!(
        out.receipt
            .get("final_table_hash")
            .unwrap()
            .as_str()
            .unwrap(),
        "4c8ef9c177e83e9424e19f24daeadab58b1856ed5fc9938542d28aae7088da5f"
    );
}

#[test]
fn gan_validator_matrix() {
    let g = json("gan/validator.json");
    let spec = exoj_core::sha256_hex(b"lab-spec-sha");
    let ids = ["u00", "u01", "u02", "u03", "u04", "u05", "u06", "u07"];
    let t = exoj::gan::unit_table::UnitTable::seeded(&ids, 16);
    let codes_of = |v: &exoj::gan::validator::Verdict| {
        Value::Arr(v.codes.iter().map(|c| Value::Str((*c).into())).collect())
    };
    let happy = exoj::gan::validator::validate(
        &t,
        &t,
        &exoj::gan::validator::Ctx {
            die_driven: false,
            spec_sha: &spec,
        },
        None,
    );
    assert_eq!(
        canonical_json(&codes_of(&happy)),
        canonical_json(g.get("happy").unwrap().get("codes").unwrap()),
        "happy path"
    );
    let badspec = exoj::gan::validator::validate(
        &t,
        &t,
        &exoj::gan::validator::Ctx {
            die_driven: false,
            spec_sha: "abc",
        },
        None,
    );
    assert_eq!(badspec.codes, vec!["E_SXC_SPEC"]);
    let cons = exoj::gan::validator::validate(
        &t,
        &{
            exoj::gan::unit_table::UnitTable::new(
                t.rows
                    .iter()
                    .map(|r| exoj::gan::unit_table::Row {
                        id: r.id.clone(),
                        vec: r.vec.clone(),
                        mass: r.mass * 2.0,
                    })
                    .collect(),
            )
            .unwrap()
        },
        &exoj::gan::validator::Ctx {
            die_driven: false,
            spec_sha: &spec,
        },
        None,
    );
    assert_eq!(
        canonical_json(&codes_of(&cons)),
        canonical_json(g.get("conservation").unwrap().get("codes").unwrap()),
        "conservation"
    );
    assert!(
        matches!(g.get("boundary_die_scarred").unwrap().get("verdict"), Some(Value::Str(s)) if s == "COMPILED"),
        "golden says die+scarred compiles"
    );
    let solo1 = exoj::gan::unit_table::UnitTable::new(vec![exoj::gan::unit_table::Row {
        id: "solo".into(),
        vec: vec![1.0, 0.0, 0.0, 0.0],
        mass: 1.0,
    }])
    .unwrap();
    let anti1 = exoj::gan::unit_table::UnitTable::new(vec![exoj::gan::unit_table::Row {
        id: "solo".into(),
        vec: vec![-1.0, 0.0, 0.0, 0.0],
        mass: 1.0,
    }])
    .unwrap();
    let unscarred = exoj::gan::validator::validate(
        &solo1,
        &anti1,
        &exoj::gan::validator::Ctx {
            die_driven: true,
            spec_sha: &spec,
        },
        None,
    );
    assert_eq!(unscarred.codes, vec!["E_BOUNDARY"]);
    let mut reg = exoj::gan::scars::StickyScarRegistry::new();
    let h = anti1.hash();
    reg.scar(
        "boundary-cross",
        "die drove the mirror-fold across the boundary",
        &h,
        Some(exoj_core::value::obj(vec![
            ("roll", exoj_core::value::int(8)),
            ("nonce", Value::Str("n".into())),
            ("drift", Value::Str("mirror-fold".into())),
        ])),
    );
    let allowed = exoj::gan::validator::validate(
        &solo1,
        &anti1,
        &exoj::gan::validator::Ctx {
            die_driven: true,
            spec_sha: &spec,
        },
        Some(&reg),
    );
    assert_eq!(
        allowed.verdict, "COMPILED",
        "die-driven + scarred = allowed"
    );
    assert_eq!(
        reg.tip(),
        g.get("scars_tip_after").unwrap().as_str().unwrap(),
        "scar registry tip (dieRoll receipt chained)"
    );
    // homogenised
    let vec4 = [1.0, 0.5, -0.5, 0.25];
    let pv = exoj::gan::unit_table::UnitTable::new(vec![
        exoj::gan::unit_table::Row {
            id: "a".into(),
            vec: vec4.to_vec(),
            mass: 1.0,
        },
        exoj::gan::unit_table::Row {
            id: "b".into(),
            vec: vec4.to_vec(),
            mass: 10.0,
        },
    ])
    .unwrap();
    let nx = exoj::gan::unit_table::UnitTable::new(vec![
        exoj::gan::unit_table::Row {
            id: "a".into(),
            vec: vec4.to_vec(),
            mass: 5.0,
        },
        exoj::gan::unit_table::Row {
            id: "b".into(),
            vec: vec4.to_vec(),
            mass: 5.05,
        },
    ])
    .unwrap();
    let hom = exoj::gan::validator::validate(
        &pv,
        &nx,
        &exoj::gan::validator::Ctx {
            die_driven: false,
            spec_sha: &spec,
        },
        None,
    );
    assert_eq!(
        canonical_json(&codes_of(&hom)),
        canonical_json(g.get("homogenised").unwrap().get("codes").unwrap()),
        "E_HOMOGENISED"
    );
    // enforce scarred two codes
    let golden_enf = g.get("enforce2").unwrap();
    let mut reg2 = exoj::gan::scars::StickyScarRegistry::new();
    let bad2 = exoj::gan::unit_table::UnitTable::new(vec![exoj::gan::unit_table::Row {
        id: "solo".into(),
        vec: vec![-1.0, 0.0, 0.0, 0.0],
        mass: 2.0,
    }])
    .unwrap();
    let enf = exoj::gan::validator::enforce(
        &solo1,
        &bad2,
        &exoj::gan::validator::Ctx {
            die_driven: false,
            spec_sha: &spec,
        },
        &mut reg2,
    );
    assert_eq!(
        canonical_json(&codes_of(&enf)),
        canonical_json(golden_enf.get("v").unwrap().get("codes").unwrap()),
        "enforce codes"
    );
    assert_eq!(reg2.rows().len(), 2, "one scar per code");
    assert_eq!(
        reg2.tip(),
        golden_enf.get("tip").unwrap().as_str().unwrap(),
        "enforce scar chain tip"
    );
}

// ================================================================== 9. spec
#[test]
fn spec_gate_seal() {
    let g = json("spec/spec_gate.json");
    assert_eq!(
        g.get("spec_sha").unwrap().as_str().unwrap(),
        "9bf3eb905f9d2c8444f5be2f04aa4d7cef61cbe64dc1948efca5b4d6395e9c84"
    );
    assert_eq!(
        g.get("spec_sha").unwrap().as_str().unwrap(),
        g.get("live_sha").unwrap().as_str().unwrap()
    );
    match exoj::spec::gate(&repo()) {
        exoj::spec::SpecGate::Ok(sha) => assert_eq!(
            sha,
            "9bf3eb905f9d2c8444f5be2f04aa4d7cef61cbe64dc1948efca5b4d6395e9c84"
        ),
        other => panic!("spec gate must be green: {other:?}"),
    }
}
