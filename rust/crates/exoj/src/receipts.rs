// exoj/receipts.mjs port — the lane's local receipt idiom: sha256 over
// canonical JSON with the SAME content addressing the core chain uses,
// genesis `EXOJ-RECEIPTS-GENESIS`, plus the fleet mulberry32 driver.
// `row_hash(row, prev)` = sha256(canonicalJSON([prev, rest])) — identical to
// core.mjs chainHash; only the genesis string differs.

use exoj_core::canon::RECEIPTS_GENESIS;
use exoj_core::chain_hash;
use exoj_core::value::Value;

pub const GENESIS: &str = RECEIPTS_GENESIS;

pub fn row_hash(row: &Value, prev_hash: &str) -> String {
    chain_hash(row, prev_hash)
}

/// sealChain(rows): append row_hash in place, return the tip.
pub fn seal_chain(rows: &mut [Value], genesis: &str) -> String {
    let mut prev = genesis.to_string();
    for r in rows.iter_mut() {
        prev = row_hash(r, &prev);
        if let Value::Obj(entries) = r {
            entries.retain(|(k, _)| k != "row_hash");
            entries.push(("row_hash".to_string(), Value::Str(prev.clone())));
        }
    }
    prev
}

#[derive(Debug, Clone)]
pub struct VerifyRes {
    pub ok: bool,
    pub links: i64,
    pub at: Option<i64>,
    pub why: Option<String>,
}

/// verifyChain(rows): strips row_hash before re-deriving, like the JS.
pub fn verify_chain(rows: &[Value], genesis: &str) -> VerifyRes {
    let mut prev = genesis.to_string();
    for (idx, r) in rows.iter().enumerate() {
        let _ = idx;
        let rh = r
            .get("row_hash")
            .and_then(|x| x.as_str())
            .map(str::to_string);
        let at = r.get("seq").and_then(|x| x.as_i64());
        let rh = match rh {
            Some(h) => h,
            None => {
                return VerifyRes {
                    ok: false,
                    links: 0,
                    at,
                    why: Some("missing row_hash".into()),
                }
            }
        };
        let want = row_hash(r, &prev);
        if want != rh {
            return VerifyRes {
                ok: false,
                links: 0,
                at,
                why: Some("hash mismatch".into()),
            };
        }
        prev = rh;
    }
    VerifyRes {
        ok: true,
        links: rows.len() as i64,
        at: None,
        why: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use exoj_core::value::obj;
    #[test]
    fn genesis_differs_from_core() {
        assert_eq!(GENESIS, "EXOJ-RECEIPTS-GENESIS");
        let mut rows = vec![obj(vec![
            ("seq", exoj_core::value::int(0)),
            ("kind", exoj_core::value::s("x")),
        ])];
        let tip = seal_chain(&mut rows, GENESIS);
        let v = verify_chain(&rows, GENESIS);
        assert!(v.ok && v.links == 1);
        assert!(tip.len() == 64);
    }
}
