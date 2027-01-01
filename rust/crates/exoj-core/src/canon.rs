// Canonical JSON in the exact exoj/core.mjs dialect + the ECMAScript number
// seam. Provenance: js_number is a copy-with-KATs of the jcs-float 0.1.0
// serializer strategy (SuperInstance, MIT, RFC 8785 Number::toString) adapted
// to reuse Rust's shortest-roundtrip float formatter; KATs pinned against
// Node 22 JSON.stringify in rust/goldens/canon/. canonicalJSON replicates
// core.mjs / receipts.mjs verbatim (recursive key sort, undefined skip —
// undefined is unrepresentable in our Value model and skipped at the row
// builder instead), sha256 via the vendored FIPS 180-4 module.

use crate::sha256::sha256_hex;
use crate::value::{write_json_string, Value};
use std::cmp::Ordering;
use std::fmt::Write as _;

/// The chain genesis strings of the family (identity-carrying).
pub const EXOJ_GENESIS: &str = "EXOJ-GENESIS";
pub const RECEIPTS_GENESIS: &str = "EXOJ-RECEIPTS-GENESIS";

/// JS `Object.keys().sort()` order: UTF-16 code-unit comparison. UTF-8 byte
/// order agrees for BMP text (all keys these programs hash), but differs from
/// UTF-16 unit order for non-BMP keys — so compare on the exact units.
pub fn js_key_cmp(a: &str, b: &str) -> Ordering {
    let ac = a.encode_utf16();
    let bc = b.encode_utf16();
    for (x, y) in ac.zip(bc) {
        match x.cmp(&y) {
            Ordering::Equal => continue,
            other => return other,
        }
    }
    // prefix: shorter is less
    a.encode_utf16().count().cmp(&b.encode_utf16().count())
}

/// ECMAScript `Number::toString` / `String(x)` for finite doubles.
/// NaN/±Infinity return "NaN"/"Infinity"/"-Infinity" here; `canonical_json`
/// maps them to "null" exactly like JSON.stringify.
pub fn js_number(x: f64) -> String {
    if x == 0.0 {
        return "0".to_string(); // covers -0: String(-0) === "0"
    }
    if x.is_nan() {
        return "NaN".to_string();
    }
    if x.is_infinite() {
        return if x > 0.0 {
            "Infinity".to_string()
        } else {
            "-Infinity".to_string()
        };
    }
    let neg = x < 0.0;
    let e_fmt = format!("{:e}", x.abs()); // shortest roundtrip, e.g. "1.5e-7"
    let (mant, exp_s) = e_fmt
        .split_once('e')
        .expect("rust {:e} always has an exponent");
    let exp: i32 = exp_s.parse().expect("rust {:e} exponent is an integer");
    let digits: String = mant.chars().filter(|c| *c != '.').collect();
    // k = number of significant digits, n = position of the decimal point
    let k = digits.len() as i32;
    let n = exp + 1;
    let mut out = String::new();
    if neg {
        out.push('-');
    }
    if n <= 0 {
        out.push_str("0.");
        for _ in 0..(-n) {
            out.push('0');
        }
        out.push_str(&digits);
    } else if n >= k {
        out.push_str(&digits);
        for _ in 0..(n - k) {
            out.push('0');
        }
    } else {
        out.push_str(&digits[..n as usize]);
        out.push('.');
        out.push_str(&digits[n as usize..]);
    }
    if !(n > -6 && n <= 21) {
        // exponential form: recreate (spec: not (−6 < n ≤ 21))
        out.clear();
        if neg {
            out.push('-');
        }
        out.push_str(&digits[..1]);
        if k > 1 {
            out.push('.');
            out.push_str(&digits[1..]);
        }
        out.push('e');
        let e10 = n - 1;
        if e10 >= 0 {
            let _ = out.write_fmt(format_args!("+{e10}"));
        } else {
            let _ = out.write_fmt(format_args!("{e10}"));
        }
    }
    out
}

/// JS `Math.round`: half toward +Infinity (Math.round(-1.5) === -1). Rust's
/// f64::round is half AWAY from zero — never use it for this dialect.
pub fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

/// core.mjs r4 — quilt snapshot rounding (1e4, js_round dialect).
pub fn r4(x: f64) -> f64 {
    js_round(x * 1e4) / 1e4
}

/// garden/unitTable r6 without the -0 map (use `r6z` for the unit-table hash
/// dialect which normalizes -0 -> 0).
pub fn r6(x: f64) -> f64 {
    js_round(x * 1e6) / 1e6
}

/// gan/unitTable.mjs hash dialect: r6 with (-0 -> 0) (`v === 0 ? 0 : v`).
pub fn r6z(x: f64) -> f64 {
    let v = r6(x);
    if v == 0.0 {
        0.0
    } else {
        v
    }
}

/// JS `Number.isSafeInteger`.
pub fn js_is_safe_integer(x: f64) -> bool {
    x.is_finite() && x.fract() == 0.0 && x.abs() <= 9007199254740991.0 // 2^53 - 1
}

/// Exact `Number.prototype.toFixed(digits)` semantics on the binary value
/// (round-to-nearest, ties away from +Infinity — "pick the larger n"), for
/// |x| < 2^52 (all values these programs format). Outside that range falls
/// back to a nearest-rounded f64 path (never hit in goldens; documented).
pub fn js_to_fixed(x: f64, digits: usize) -> String {
    if x.is_nan() {
        return "NaN".to_string();
    }
    if x.is_infinite() {
        return js_number(x);
    }
    if x < 0.0 {
        return format!("-{}", js_to_fixed(-x, digits));
    }
    // (de)compose the exact value x = m * 2^e with m, e integers
    if x >= 4503599627370496.0 {
        // >= 2^52: every representable value is integral; nearest tie cannot
        // occur below 2^53 + tolerance — emit integer form (unused by oracles).
        let mut out = js_number(x);
        if out.contains('e') || out.contains('E') {
            out = format!("{}", x);
        }
        if digits > 0 {
            out.push('.');
            for _ in 0..digits {
                out.push('0');
            }
        }
        return out;
    }
    let (m, e) = frexp_int(x); // x = m * 2^e exactly, m: u128, e: i32
    let scale = 10u128.pow(digits as u32);
    let n: u128 = if e >= 0 {
        m * scale * (1u128 << e)
    } else {
        let div = 1u128 << (-e);
        let v = m * scale;
        let q = v / div;
        let r = v % div;
        if 2 * r >= div {
            q + 1
        } else {
            q
        }
    };
    format_fixed(n, digits)
}

/// x in (0, 2^52) as m * 2^e with integer m (frexp decomposition).
fn frexp_int(x: f64) -> (u128, i32) {
    let bits = x.to_bits();
    let exp_raw = ((bits >> 52) & 0x7FF) as i32;
    let mant = (bits & ((1u64 << 52) - 1)) as u128;
    if exp_raw == 0 {
        // subnormal: value = mant * 2^-1074
        (mant, -1074)
    } else {
        ((mant | (1u128 << 52)), exp_raw - 1075)
    }
}

fn format_fixed(mut n: u128, digits: usize) -> String {
    let scale = 10u128.pow(digits as u32);
    let int_part = n / scale;
    n %= scale;
    let mut out = int_part.to_string();
    if digits > 0 {
        out.push('.');
        let frac = n.to_string();
        for _ in 0..(digits - frac.len()) {
            out.push('0');
        }
        out.push_str(&frac);
    }
    out
}

/// `canonicalJSON` — the recursive JS dialect of core.mjs/receipts.mjs:
/// primitives via JSON.stringify (non-finite numbers -> "null"), arrays
/// mapped, objects key-sorted with undefined skip (unrepresentable in Value),
/// no whitespace.
pub fn canonical_json(v: &Value) -> String {
    let mut out = String::new();
    write_canon(&mut out, v);
    out
}

fn write_canon(out: &mut String, v: &Value) {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Num(x) => {
            if x.is_finite() {
                out.push_str(&js_number(*x));
            } else {
                out.push_str("null"); // JSON.stringify(NaN) === "null"
            }
        }
        Value::Str(s) => write_json_string(out, s),
        Value::Arr(items) => {
            out.push('[');
            for (i, it) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_canon(out, it);
            }
            out.push(']');
        }
        Value::Obj(entries) => {
            let mut keys: Vec<&String> = entries.iter().map(|(k, _)| k).collect();
            keys.sort_by(|a, b| js_key_cmp(a, b));
            out.push('{');
            for (i, key) in keys.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_json_string(out, key);
                out.push(':');
                let val = entries
                    .iter()
                    .rev()
                    .find(|(k, _)| k == *key)
                    .map(|(_, v)| v)
                    .unwrap();
                write_canon(out, val);
            }
            out.push('}');
        }
    }
}

/// core.mjs chainHash(row, prevHash) = sha256(canonicalJSON([prev, rest]))
/// where rest is the row minus its `row_hash` key.
pub fn chain_hash(row: &Value, prev_hash: &str) -> String {
    // sha256(canonicalJSON([prevHash, rest])) with rest = row minus row_hash.
    // Buffered: one String, no intermediate Value clone (hot path: every emit).
    let mut buf = String::with_capacity(512);
    buf.push('[');
    crate::value::write_json_string(&mut buf, prev_hash);
    buf.push(',');
    write_canon_skip_key(&mut buf, row, "row_hash");
    buf.push(']');
    sha256_hex(buf.as_bytes())
}

/// canonical_json writer that omits one top-level key (chainHash's row_hash
/// skip). Identical bytes to canonical_json(&row.without_key(key)).
fn write_canon_skip_key(out: &mut String, v: &Value, skip_top: &str) {
    match v {
        Value::Obj(entries) => {
            let mut keys: Vec<&String> = entries
                .iter()
                .map(|(k, _)| k)
                .filter(|k| k.as_str() != skip_top)
                .collect();
            keys.sort_by(|a, b| js_key_cmp(a, b));
            out.push('{');
            for (i, key) in keys.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                crate::value::write_json_string(out, key);
                out.push(':');
                let val = entries
                    .iter()
                    .rev()
                    .find(|(k, _)| k == *key)
                    .map(|(_, v)| v)
                    .unwrap();
                write_canon(out, val);
            }
            out.push('}');
        }
        other => write_canon(out, other),
    }
}

/// sha256Hex(s) — the family digest over UTF-8 bytes (node crypto default).
pub fn sha256_hex_str(s: &str) -> String {
    sha256_hex(s.as_bytes())
}
