// gan/envelope.mjs — sxc1 cell-exchange envelopes (SPEC §5, I7).
// Dialect restriction (cross-language hash parity with the cocapn mirror):
// body/cell carry strings, integers, booleans, null, arrays, objects ONLY —
// NO FLOATS (safe integers only): JS JSON.stringify and Python json.dumps
// format floats differently, so one float would break cross-repo hashes.
// Strings emit RAW (non-ASCII included): JSON.stringify ≡ json.dumps(
// ensure_ascii=False) byte-for-byte. Verify order is fail-closed and
// pre-registered: FIELD -> SEQ -> PREV -> HASH -> SPEC.

use exoj_core::canon::js_is_safe_integer;
use exoj_core::value::{int, obj, Value};
use exoj_core::{canonical_json, js_number, sha256_hex};

pub const GENESIS_PREV: &str = "0000000000000000000000000000000000000000000000000000000000000000";

fn is_hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn is_plain_object(v: &Value) -> bool {
    matches!(v, Value::Obj(_))
}

fn sorted_keys_join(o: &Value) -> String {
    if let Value::Obj(entries) = o {
        let mut keys: Vec<&String> = entries.iter().map(|(k, _)| k).collect();
        keys.sort_by(|a, b| exoj_core::canon::js_key_cmp(a, b));
        keys.iter()
            .map(|k| k.as_str())
            .collect::<Vec<&str>>()
            .join(",")
    } else {
        String::new()
    }
}

/// guardDialect: collect sxc1 grammar violations (floats/unsafe ints).
fn guard_dialect(value: &Value, path: &str, errs: &mut Vec<String>) {
    match value {
        Value::Null => {}
        Value::Str(_) | Value::Bool(_) => {}
        Value::Num(x) => {
            if !js_is_safe_integer(*x) {
                errs.push(format!(
                    "{path}: float/unsafe number (floats are forbidden in sxc1)"
                ));
            }
        }
        Value::Arr(items) => {
            for (i, it) in items.iter().enumerate() {
                guard_dialect(it, &format!("{path}[{i}]"), errs);
            }
        }
        Value::Obj(entries) => {
            for (k, v) in entries {
                guard_dialect(v, &format!("{path}.{k}"), errs);
            }
        }
    }
}

fn check_cell_shape(cell: &Value, errs: &mut Vec<String>) {
    if !is_plain_object(cell) {
        errs.push("cell: must be an object".into());
        return;
    }
    if sorted_keys_join(cell) != "id,kind,repo,topology" {
        errs.push("cell: must have exactly id/kind/repo/topology".into());
    }
    for k in ["id", "kind", "repo", "topology"] {
        if !matches!(cell.get(k), Some(Value::Str(_))) {
            errs.push(format!("cell.{k}: must be a string"));
        }
    }
    if let Some(kind) = cell.get("kind") {
        if !matches!(kind.as_str(), Some("generator") | Some("validator")) {
            errs.push(format!(
                "cell.kind: {} is not generator|validator",
                exoj_core::value::stringify(kind)
            ));
        }
    }
}

/// emit(seq, prev, cell, body, seal{spec_sha, die_seed?}) -> sealed envelope
/// Value, or Err("E_SXC_FIELD: ...") fail-closed at the producer.
pub fn emit(
    seq: i64,
    prev: &str,
    cell: &Value,
    body: &Value,
    seal: &Value,
) -> Result<Value, String> {
    let mut errs: Vec<String> = Vec::new();
    if seq < 1 {
        errs.push("seq: must be a positive integer".into());
    }
    if !is_hex64(prev) {
        errs.push("prev: must be 64-hex".into());
    }
    check_cell_shape(cell, &mut errs);
    if !is_plain_object(body) {
        errs.push("body: must be an object".into());
    }
    if !is_plain_object(seal) {
        errs.push("seal: must be an object".into());
    } else {
        match seal.get("spec_sha") {
            Some(Value::Str(s)) if is_hex64(s) => {}
            _ => errs.push("seal.spec_sha: must be 64-hex".into()),
        }
        if let Some(d) = seal.get("die_seed") {
            if !matches!(d, Value::Str(s) if is_hex64(s)) {
                errs.push("seal.die_seed: must be 64-hex when present".into());
            }
        }
    }
    if is_plain_object(cell) {
        guard_dialect(cell, "cell", &mut errs);
    }
    if is_plain_object(body) {
        guard_dialect(body, "body", &mut errs);
    }
    if !errs.is_empty() {
        return Err(format!("E_SXC_FIELD: {}", errs.join("; ")));
    }
    let spec_sha = seal
        .get("spec_sha")
        .and_then(|x| x.as_str())
        .unwrap_or_default()
        .to_string();
    let die_seed = seal
        .get("die_seed")
        .and_then(|x| x.as_str())
        .map(str::to_string);
    let seal_without_id = build_seal(&spec_sha, prev, die_seed.as_deref());
    let id = envelope_id(seq, prev, cell, body, &seal_without_id);
    let mut sealed = seal_without_id;
    if let Value::Obj(entries) = &mut sealed {
        entries.push(("id".to_string(), Value::Str(id)));
    }
    Ok(obj(vec![
        ("v", Value::Str("sxc1".into())),
        ("seq", int(seq)),
        ("cell", cell.clone()),
        ("body", body.clone()),
        ("seal", sealed),
    ]))
}

fn build_seal(spec_sha: &str, prev: &str, die_seed: Option<&str>) -> Value {
    let mut entries = vec![
        ("spec_sha".to_string(), Value::Str(spec_sha.to_string())),
        ("prev".to_string(), Value::Str(prev.to_string())),
    ];
    if let Some(d) = die_seed {
        entries.push(("die_seed".to_string(), Value::Str(d.to_string())));
    }
    Value::Obj(entries)
}

/// The pre-registered id derivation:
/// sha256Hex("sxc1:" + seq + ":" + prev + ":" + canonicalJSON({cell, body, seal})).
pub fn envelope_id(seq: i64, prev: &str, cell: &Value, body: &Value, seal: &Value) -> String {
    let canon = canonical_json(&obj(vec![
        ("cell", cell.clone()),
        ("body", body.clone()),
        ("seal", seal.clone()),
    ]));
    sha256_hex(format!("sxc1:{}:{}:{}", js_number(seq as f64), prev, canon).as_bytes())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EnvVerify {
    Ok(String),
    Fail { code: &'static str, at: Option<i64> },
}

/// Fail-closed receiver in the pre-registered order (FIELD/SEQ/PREV/HASH/SPEC).
pub fn verify_envelope(
    env: &Value,
    expected_seq: Option<i64>,
    expected_prev: Option<&str>,
) -> EnvVerify {
    let fail = |code: &'static str| {
        let at = if is_plain_object(env) {
            env.get("seq").and_then(|x| {
                if x.is_safe_integer() {
                    x.as_i64()
                } else {
                    None
                }
            })
        } else {
            None
        };
        EnvVerify::Fail { code, at }
    };
    // 1. field lattice
    if !is_plain_object(env) {
        return fail("E_SXC_FIELD");
    }
    if sorted_keys_join(env) != "body,cell,seal,seq,v" {
        return fail("E_SXC_FIELD");
    }
    if env.get("v").and_then(|x| x.as_str()) != Some("sxc1") {
        return fail("E_SXC_FIELD");
    }
    let body = env.get("body").cloned().unwrap_or(Value::Null);
    let seal = env.get("seal").cloned().unwrap_or(Value::Null);
    let cell = env.get("cell").cloned().unwrap_or(Value::Null);
    if !is_plain_object(&body) || !is_plain_object(&seal) {
        return fail("E_SXC_FIELD");
    }
    let mut cell_errs = Vec::new();
    check_cell_shape(&cell, &mut cell_errs);
    if !cell_errs.is_empty() {
        return fail("E_SXC_FIELD");
    }
    if let Value::Obj(entries) = &seal {
        for (k, _) in entries {
            if !["spec_sha", "die_seed", "prev", "id"].contains(&k.as_str()) {
                return fail("E_SXC_FIELD");
            }
        }
    }
    for k in ["spec_sha", "prev", "id"] {
        if seal.get(k).is_none() {
            return fail("E_SXC_FIELD");
        }
    }
    if let Some(d) = seal.get("die_seed") {
        if !matches!(d, Value::Str(s) if is_hex64(s)) {
            return fail("E_SXC_FIELD");
        }
    }
    let mut dialect_errs = Vec::new();
    guard_dialect(&cell, "cell", &mut dialect_errs);
    guard_dialect(&body, "body", &mut dialect_errs);
    if !dialect_errs.is_empty() {
        return fail("E_SXC_FIELD");
    }
    // 2. seq
    let seq = match env.get("seq") {
        Some(v)
            if v.is_safe_integer()
                && matches!(v.as_f64(), Some(x) if x.fract() == 0.0 && x >= 1.0) =>
        {
            v.as_i64()
        }
        _ => None,
    };
    let seq = match seq {
        Some(s) => s,
        None => return fail("E_SXC_SEQ"),
    };
    if let Some(exp) = expected_seq {
        if seq != exp {
            return fail("E_SXC_SEQ");
        }
    }
    // 3. prev
    let prev = match seal.get("prev") {
        Some(Value::Str(p)) if is_hex64(p) => p.clone(),
        _ => return fail("E_SXC_PREV"),
    };
    if let Some(exp) = expected_prev {
        if prev != exp {
            return fail("E_SXC_PREV");
        }
    }
    // 4. recomputed id
    let spec_sha = seal
        .get("spec_sha")
        .and_then(|x| x.as_str())
        .unwrap_or_default()
        .to_string();
    let die_seed = seal
        .get("die_seed")
        .and_then(|x| x.as_str())
        .map(str::to_string);
    let seal_without_id = build_seal(&spec_sha, &prev, die_seed.as_deref());
    let want = envelope_id(seq, &prev, &cell, &body, &seal_without_id);
    if seal.get("id").and_then(|x| x.as_str()) != Some(want.as_str()) {
        return fail("E_SXC_HASH");
    }
    // 5. spec_sha shape
    match seal.get("spec_sha") {
        Some(Value::Str(s)) if is_hex64(s) => {}
        _ => return fail("E_SXC_SPEC"),
    }
    EnvVerify::Ok(want)
}
