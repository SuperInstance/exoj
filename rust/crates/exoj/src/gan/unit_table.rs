// gan/unitTable.mjs — the Unit Table (SPEC §2): dense, non-homogeneous vector
// table; snapshot()/restore() byte-exact; hash() content-addressed over the
// r6-rounded canonical form (-0 -> 0 map included); proximity() is mean cosine
// over the UNION of ids (missing rows score 0). Consumers never mutate inputs:
// transformations clone first, mirroring the JS contract.

use exoj_core::canon::r6z;
use exoj_core::rng::fnv1a32;
use exoj_core::value::{obj, Value};
use exoj_core::{canonical_json, sha256_hex_str};

const MAGIC: &[u8; 5] = b"UTBL1";

#[derive(Clone, Debug)]
pub struct Row {
    pub id: String,
    pub vec: Vec<f64>,
    pub mass: f64,
}

#[derive(Clone, Debug)]
pub struct UnitTable {
    pub rows: Vec<Row>,
    pub w: usize,
}

/// defaultMassSeed — positive, heterogeneous by construction, range [1, 5.99].
pub fn default_mass_seed(id: &str) -> f64 {
    1.0 + (fnv1a32(&format!("mass:{id}")) % 500) as f64 / 100.0
}

fn cosine(va: &[f64], vb: &[f64]) -> f64 {
    let mut dot = 0.0;
    let mut na = 0.0;
    let mut nb = 0.0;
    for j in 0..va.len() {
        dot += va[j] * vb[j];
        na += va[j] * va[j];
        nb += vb[j] * vb[j];
    }
    if na == 0.0 || nb == 0.0 {
        return 0.0;
    }
    let c = dot / (na * nb).sqrt();
    // JS ternary clamp kept: NaN must pass through (Rust clamp panics on NaN)
    #[allow(clippy::manual_clamp)]
    if c > 1.0 {
        1.0
    } else if c < -1.0 {
        -1.0
    } else {
        c
    }
}

impl UnitTable {
    /// new(rows) — defensive copies + the JS constructor's fail-closed checks.
    pub fn new(rows: Vec<Row>) -> Result<UnitTable, String> {
        for r in &rows {
            if !r.mass.is_finite() || r.mass <= 0.0 {
                return Err(format!(
                    "UnitTable: row {} mass must be a positive finite number (got {})",
                    r.id,
                    exoj_core::js_number(r.mass)
                ));
            }
        }
        let w = rows.first().map(|r| r.vec.len()).unwrap_or(0);
        for r in &rows {
            if r.vec.len() != w {
                return Err("UnitTable: all rows must share vector width W".into());
            }
        }
        Ok(UnitTable { rows, w })
    }

    /// UnitTable.seeded({rows, W=16, massSeed=defaultMassSeed}).
    pub fn seeded(ids: &[&str], width: usize) -> UnitTable {
        UnitTable::seeded_with(ids, width, &default_mass_seed)
    }

    pub fn seeded_with(ids: &[&str], width: usize, mass_fn: &dyn Fn(&str) -> f64) -> UnitTable {
        let built: Vec<Row> = ids
            .iter()
            .map(|id| {
                let vec: Vec<f64> = (0..width)
                    .map(|j| (fnv1a32(&format!("{id}|v|{j}")) as f64 / 4294967296.0) * 2.0 - 1.0)
                    .collect();
                Row {
                    id: (*id).to_string(),
                    vec,
                    mass: mass_fn(id),
                }
            })
            .collect();
        // constructor validation cannot fail for content-derived positives
        UnitTable::new(built).expect("seeded table must be valid")
    }

    pub fn length(&self) -> usize {
        self.rows.len()
    }

    /// snapshot(): UTBL1 | W u32BE | n u32BE | per row: idLen u32BE, id utf8,
    /// mass f64BE, W x f64BE — byte layout of the JS Buffer writer.
    pub fn snapshot(&self) -> Vec<u8> {
        let mut buf: Vec<u8> = Vec::new();
        buf.extend_from_slice(MAGIC);
        buf.extend_from_slice(&(self.w as u32).to_be_bytes());
        buf.extend_from_slice(&(self.rows.len() as u32).to_be_bytes());
        for r in &self.rows {
            let id = r.id.as_bytes();
            buf.extend_from_slice(&(id.len() as u32).to_be_bytes());
            buf.extend_from_slice(id);
            buf.extend_from_slice(&r.mass.to_be_bytes());
            for v in &r.vec {
                buf.extend_from_slice(&v.to_be_bytes());
            }
        }
        buf
    }

    /// restore(): fail-closed inverse (bad magic / truncated / trailing garbage).
    pub fn restore(buf: &[u8]) -> Result<UnitTable, String> {
        if buf.len() < MAGIC.len() + 8 || &buf[..MAGIC.len()] != MAGIC {
            return Err("UnitTable.restore: bad snapshot magic".into());
        }
        let rd_u32 = |o: usize| -> Option<u32> {
            if o + 4 > buf.len() {
                None
            } else {
                Some(u32::from_be_bytes([
                    buf[o],
                    buf[o + 1],
                    buf[o + 2],
                    buf[o + 3],
                ]))
            }
        };
        let rd_f64 = |o: usize| -> Option<f64> {
            if o + 8 > buf.len() {
                None
            } else {
                let mut a = [0u8; 8];
                a.copy_from_slice(&buf[o..o + 8]);
                Some(f64::from_be_bytes(a))
            }
        };
        let mut o = MAGIC.len();
        let w = rd_u32(o).ok_or("UnitTable.restore: truncated snapshot (W)")? as usize;
        o += 4;
        let n = rd_u32(o).ok_or("UnitTable.restore: truncated snapshot (n)")? as usize;
        o += 4;
        let mut rows = Vec::new();
        for _ in 0..n {
            if o + 4 > buf.len() {
                return Err("UnitTable.restore: truncated snapshot (id length)".into());
            }
            let id_len = rd_u32(o).unwrap() as usize;
            o += 4;
            if o + id_len + 8 + 8 * w > buf.len() {
                return Err("UnitTable.restore: truncated snapshot (row)".into());
            }
            let id = String::from_utf8(buf[o..o + id_len].to_vec())
                .map_err(|_| "UnitTable.restore: id not utf-8".to_string())?;
            o += id_len;
            let mass = rd_f64(o).unwrap();
            o += 8;
            let mut vec = Vec::with_capacity(w);
            for _ in 0..w {
                vec.push(rd_f64(o).unwrap());
                o += 8;
            }
            rows.push(Row { id, vec, mass });
        }
        if o != buf.len() {
            return Err("UnitTable.restore: trailing bytes after snapshot payload".into());
        }
        UnitTable::new(rows)
    }

    /// hash(): sha256 over the r6-rounded canonical form (-0 normalized to 0);
    /// row order is significant.
    pub fn hash(&self) -> String {
        let v = obj(vec![(
            "rows",
            Value::Arr(
                self.rows
                    .iter()
                    .map(|r| {
                        obj(vec![
                            ("id", Value::Str(r.id.clone())),
                            (
                                "vecRounded6",
                                Value::Arr(
                                    r.vec
                                        .iter()
                                        .map(|x| exoj_core::value::num(r6z(*x)))
                                        .collect(),
                                ),
                            ),
                            ("massRounded6", exoj_core::value::num(r6z(r.mass))),
                        ])
                    })
                    .collect(),
            ),
        )]);
        sha256_hex_str(&canonical_json(&v))
    }

    /// proximity(other): mean cosine over matched ids, UNION denominator
    /// (ids missing in either table score 0). Two empty tables -> 1.0.
    pub fn proximity(&self, other: &UnitTable) -> f64 {
        // JS: Map iteration order over a.keys then b.keys new keys; Set union
        let mut ids: Vec<&String> = self.rows.iter().map(|r| &r.id).collect();
        for r in &other.rows {
            if !ids.contains(&&r.id) {
                ids.push(&r.id);
            }
        }
        if ids.is_empty() {
            return 1.0;
        }
        let denom = ids.len() as f64;
        let mut sum = 0.0;
        for id in ids {
            let va = self.rows.iter().find(|r| &r.id == id);
            let vb = other.rows.iter().find(|r| &r.id == id);
            if let (Some(a), Some(b)) = (va, vb) {
                sum += cosine(&a.vec, &b.vec);
            } // rows missing in either table count as similarity 0
        }
        sum / denom
    }

    /// dispersion(): max/min row mass (0 for empty).
    pub fn dispersion(&self) -> f64 {
        if self.rows.is_empty() {
            return 0.0;
        }
        let mut max = f64::NEG_INFINITY;
        let mut min = f64::INFINITY;
        for r in &self.rows {
            if r.mass > max {
                max = r.mass;
            }
            if r.mass < min {
                min = r.mass;
            }
        }
        max / min
    }

    pub fn total_mass(&self) -> f64 {
        let mut s = 0.0;
        for r in &self.rows {
            s += r.mass;
        }
        s
    }

    pub fn row_by_id(&self, id: &str) -> Option<&Row> {
        self.rows.iter().find(|r| r.id == id)
    }

    pub fn ids(&self) -> Vec<String> {
        self.rows.iter().map(|r| r.id.clone()).collect()
    }

    pub fn cloned(&self) -> UnitTable {
        UnitTable {
            rows: self
                .rows
                .iter()
                .map(|r| Row {
                    id: r.id.clone(),
                    vec: r.vec.clone(),
                    mass: r.mass,
                })
                .collect(),
            w: self.w,
        }
    }
}
