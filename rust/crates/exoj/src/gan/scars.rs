// gan/scars.mjs — the sticky-scar registry (SPEC §2, I4, I6): append-only,
// content-addressed, sha256-chained from genesis 64 x '0'. Rewinding a table
// never touches history (I6); tampering any field breaks verify() fail-closed.

use exoj_core::value::{int, obj, Value};
use exoj_core::{canonical_json, sha256_hex};

pub const GENESIS64: &str = "0000000000000000000000000000000000000000000000000000000000000000";

pub struct StickyScarRegistry {
    rows: Vec<Value>,
    tip: String,
}

/// payloadOf(row) — explicit build so verify() re-derives byte-identical forms.
fn payload_of(row: &Value) -> Value {
    let mut entries = vec![
        (
            "seq".to_string(),
            row.get("seq").cloned().unwrap_or(Value::Null),
        ),
        (
            "kind".to_string(),
            row.get("kind").cloned().unwrap_or(Value::Null),
        ),
        (
            "note".to_string(),
            row.get("note").cloned().unwrap_or(Value::Null),
        ),
        (
            "atTableHash".to_string(),
            row.get("atTableHash").cloned().unwrap_or(Value::Null),
        ),
    ];
    if let Some(d) = row.get("dieRoll") {
        if !matches!(d, Value::Null) {
            entries.push(("dieRoll".to_string(), d.clone()));
        }
    }
    Value::Obj(entries)
}

impl Default for StickyScarRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl StickyScarRegistry {
    pub fn new() -> StickyScarRegistry {
        StickyScarRegistry {
            rows: Vec::new(),
            tip: GENESIS64.to_string(),
        }
    }

    /// scar(kind, note, atTableHash, dieRoll?) -> the sealed row.
    pub fn scar(
        &mut self,
        kind: &str,
        note: &str,
        at_table_hash: &str,
        die_roll: Option<Value>,
    ) -> Value {
        let mut row = obj(vec![
            ("seq", int(self.rows.len() as i64 + 1)),
            ("kind", Value::Str(kind.to_string())),
            ("note", Value::Str(note.to_string())),
            ("atTableHash", Value::Str(at_table_hash.to_string())),
            ("prev", Value::Str(self.tip.clone())),
        ]);
        if let Some(d) = die_roll {
            if let Value::Obj(entries) = &mut row {
                entries.push(("dieRoll".to_string(), d));
            }
        }
        let payload = payload_of(&row);
        let id = sha256_hex(
            canonical_json(&Value::Arr(vec![Value::Str(self.tip.clone()), payload])).as_bytes(),
        );
        if let Value::Obj(entries) = &mut row {
            entries.push(("id".to_string(), Value::Str(id.clone())));
        }
        self.tip = id;
        self.rows.push(row.clone());
        row
    }

    pub fn rows(&self) -> &[Value] {
        &self.rows
    }
    pub fn size(&self) -> usize {
        self.rows.len()
    }
    pub fn tip(&self) -> &str {
        &self.tip
    }
    pub fn scar_at(&self, table_hash: &str) -> Vec<&Value> {
        self.rows
            .iter()
            .filter(|r| r.get("atTableHash").and_then(|x| x.as_str()) == Some(table_hash))
            .collect()
    }

    /// verify(): re-derive the whole chain from genesis, localize any break.
    pub fn verify(&self) -> Value {
        let mut prev = GENESIS64.to_string();
        for row in &self.rows {
            let ok_chain = row.get("prev").and_then(|x| x.as_str()) == Some(prev.as_str())
                && row.get("id").and_then(|x| x.as_str())
                    == Some(
                        sha256_hex(
                            canonical_json(&Value::Arr(vec![
                                Value::Str(prev.clone()),
                                payload_of(row),
                            ]))
                            .as_bytes(),
                        )
                        .as_str(),
                    );
            if !ok_chain {
                return obj(vec![
                    ("ok", Value::Bool(false)),
                    ("at", row.get("seq").cloned().unwrap_or(Value::Null)),
                ]);
            }
            prev = row
                .get("id")
                .and_then(|x| x.as_str())
                .unwrap_or_default()
                .to_string();
        }
        obj(vec![
            ("ok", Value::Bool(true)),
            ("tip", Value::Str(prev)),
            ("count", int(self.rows.len() as i64)),
        ])
    }

    /// SPEC I6 documentation-as-code.
    pub fn rewind_is_non_destructive(&self) -> bool {
        true
    }
}
