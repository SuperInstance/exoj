// gan/demo.mjs — Wave-69 Bridge 3 artifact receipt. Seeds a 12x16 unit table,
// walks 5 moth steps under a fixed seed, validates EVERY step with Cell 02
// (enforce — refusals scarred, refused output never enters the pipeline),
// fires one explicit die-driven drift, seals the result into an sxc1 envelope,
// and emits the byte-identical receipt of experiments/outputs/
// w69_bridge3_demo.json. Proximity is displayed via toFixed(6) rounding only —
// outside all sealed material.

use super::constants::MOTH_PROXIMITY;
use super::die::{drift_for, roll20, DRIFTS};
use super::envelope::{emit, verify_envelope, EnvVerify, GENESIS_PREV};
use super::generator::{apply_drift, step};
use super::scars::StickyScarRegistry;
use super::unit_table::UnitTable;
use super::validator::{enforce, Ctx};
use exoj_core::canon::js_to_fixed;
use exoj_core::sha256_hex;
use exoj_core::value::{int, obj, Value};

pub struct DemoOut {
    pub receipt: Value,
}

pub fn run_demo(spec_sha: &str) -> DemoOut {
    let seed = sha256_hex(b"w69-bridge3-demo-seed");
    let rows: Vec<String> = (0..12).map(|i| format!("u{:02}", i)).collect();
    let row_refs: Vec<&str> = rows.iter().map(|s| s.as_str()).collect();
    let mut table = UnitTable::seeded(&row_refs, 16);
    let initial_table_hash = table.hash();
    let mut scars = StickyScarRegistry::new();
    let mut die_receipts: Vec<Value> = Vec::new();
    let mut step_records: Vec<Value> = Vec::new();

    for i in 0..5 {
        let nonce = format!("demo-{i}");
        let out = step(&table, &seed, &nonce);
        let ctx = Ctx {
            die_driven: false,
            spec_sha,
        };
        let verdict = enforce(&table, &out.table, &ctx, &mut scars);
        let prox = table.proximity(&out.table);
        step_records.push(obj(vec![
            ("nonce", Value::Str(nonce)),
            ("proximity", Value::Str(js_to_fixed(prox, 6))),
            ("touched", int(out.touched.len() as i64)),
            ("step_hash", Value::Str(out.step_hash)),
            ("verdict", Value::Str(verdict.verdict.into())),
            (
                "codes",
                Value::Arr(
                    verdict
                        .codes
                        .iter()
                        .map(|c| Value::Str((*c).into()))
                        .collect(),
                ),
            ),
            ("entered_pipeline", Value::Bool(!verdict.compile_refused)),
        ]));
        if !verdict.compile_refused {
            table = out.table;
        }
    }

    // the die, fired explicitly: one deterministic d20 -> named drift
    let (roll, raw) = roll20(&seed, "demo-die");
    let drift = DRIFTS[(roll - 1) as usize].0;
    let _ = drift_for(&seed, "demo-die"); // same table entry (self-check path)
    let pre_drift = table.cloned();
    let drifted = apply_drift(&table, drift, &seed).expect("pre-registered drift");
    let prox_drift = pre_drift.proximity(&drifted);
    let crossed = prox_drift < MOTH_PROXIMITY;
    let ctx = Ctx {
        die_driven: true,
        spec_sha,
    };
    let die_verdict = enforce(&pre_drift, &drifted, &ctx, &mut scars);
    if !die_verdict.compile_refused && crossed {
        let h = drifted.hash();
        scars.scar(
            "boundary-cross",
            &format!("die drift {drift} crossed the I2 boundary"),
            &h,
            Some(obj(vec![
                ("roll", int(roll as i64)),
                ("raw", Value::Str(raw.clone())),
                ("nonce", Value::Str("demo-die".into())),
                ("drift", Value::Str(drift.into())),
            ])),
        );
    }
    die_receipts.push(obj(vec![
        ("nonce", Value::Str("demo-die".into())),
        ("roll", int(roll as i64)),
        ("raw", Value::Str(raw)),
        ("drift", Value::Str(drift.into())),
        ("crossed_boundary", Value::Bool(crossed)),
        ("proximity", Value::Str(js_to_fixed(prox_drift, 6))),
        ("verdict", Value::Str(die_verdict.verdict.into())),
        (
            "codes",
            Value::Arr(
                die_verdict
                    .codes
                    .iter()
                    .map(|c| Value::Str((*c).into()))
                    .collect(),
            ),
        ),
        (
            "entered_pipeline",
            Value::Bool(!die_verdict.compile_refused),
        ),
    ]));
    if !die_verdict.compile_refused {
        table = drifted;
    }

    let chain = scars.verify();
    let chain_ok = matches!(chain.get("ok"), Some(Value::Bool(true)));
    let final_verdict = step_records
        .last()
        .and_then(|r| r.get("verdict"))
        .cloned()
        .unwrap_or(Value::Null);
    let final_table_hash = table.hash();

    let envelope = emit(
        1,
        GENESIS_PREV,
        &obj(vec![
            ("id", Value::Str("exoj-cell01-generator".into())),
            ("kind", Value::Str("generator".into())),
            ("repo", Value::Str("@superinstance/exoj".into())),
            ("topology", Value::Str("unit-table".into())),
        ]),
        &obj(vec![
            ("demo", Value::Str("w69-bridge3".into())),
            ("step_count", int(step_records.len() as i64)),
            ("die_rolls", int(die_receipts.len() as i64)),
            ("final_table_hash", Value::Str(final_table_hash.clone())),
            ("final_verdict", final_verdict.clone()),
            ("boundary_crossed", Value::Bool(crossed)),
            ("scar_count", int(scars.size() as i64)),
        ]),
        &obj(vec![
            ("spec_sha", Value::Str(spec_sha.to_string())),
            ("die_seed", Value::Str(seed.clone())),
        ]),
    )
    .expect("demo envelope must seal");
    let envelope_check = verify_envelope(&envelope, Some(1), Some(GENESIS_PREV));
    let envelope_verified = matches!(envelope_check, EnvVerify::Ok(_));

    let receipt = obj(vec![
        ("spec_sha", Value::Str(spec_sha.to_string())),
        ("die_seed", Value::Str(seed)),
        ("initial_table_hash", Value::Str(initial_table_hash)),
        ("final_table_hash", Value::Str(final_table_hash)),
        ("steps", Value::Arr(step_records)),
        ("die_receipts", Value::Arr(die_receipts)),
        ("final_verdict", final_verdict),
        (
            "scars",
            obj(vec![
                ("count", int(scars.size() as i64)),
                ("tip", Value::Str(scars.tip().to_string())),
                ("verified", Value::Bool(chain_ok)),
                (
                    "kinds",
                    Value::Arr(
                        scars
                            .rows()
                            .iter()
                            .filter_map(|r| r.get("kind"))
                            .cloned()
                            .collect(),
                    ),
                ),
            ]),
        ),
        ("envelope", envelope),
        ("envelope_verified", Value::Bool(envelope_verified)),
    ]);
    DemoOut { receipt }
}
