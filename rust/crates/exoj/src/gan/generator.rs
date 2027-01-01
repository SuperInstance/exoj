// gan/generator.mjs — Cell 01 of the unit-table GAN (SPEC §2, §4): the moth.
// Nudges the lightest row (+ a hash-chosen subset of neighbours) toward a
// scaled-down copy of the densest direction inside the pre-registered
// amplitude budget, then rescales touched masses with the densest touched row
// absorbing the residual (I1: mass is MOVED, never created). HARD CONTRACT:
// step/run/apply_drift never mutate the input table.

use super::constants::{DEADLOCK_STEPS, MOTH_AMPLITUDE, MOTH_PROXIMITY, SENSOR_LAG_MS};
use super::die::{roll20, DRIFTS};
use super::scars::StickyScarRegistry;
use super::unit_table::{Row, UnitTable};
use exoj_core::sha256_hex;
use exoj_core::value::{int, obj, Value};

fn amp() -> f64 {
    MOTH_AMPLITUDE * 0.1
}

/// Deterministic fraction in [0,1): parseInt(sha256(seed:nonce:tag:parts)
/// [0..8], 16) / 2^32 — the JS `frac`.
pub fn frac(seed: &str, nonce: &str, tag: &str, parts: &[String]) -> f64 {
    let joined = parts.join(":");
    let h = sha256_hex(format!("{seed}:{nonce}:{tag}:{joined}").as_bytes());
    let v = u32::from_str_radix(&h[..8], 16).expect("hex");
    v as f64 / 4294967296.0
}

fn mean_vec(rows: &[Row], w: usize) -> Vec<f64> {
    let mut m = vec![0.0f64; w];
    if rows.is_empty() {
        return m;
    }
    for r in rows {
        for (mj, vj) in m.iter_mut().zip(r.vec.iter()) {
            *mj += *vj;
        }
    }
    for mj in m.iter_mut() {
        *mj /= rows.len() as f64;
    }
    m
}

/// argmin/densest with ties breaking to the FIRST row in table order.
fn argmin_densest(rows: &[Row]) -> (usize, usize) {
    let mut ai = 0usize;
    let mut di = 0usize;
    for i in 1..rows.len() {
        if rows[i].mass < rows[ai].mass {
            ai = i;
        }
        if rows[i].mass > rows[di].mass {
            di = i;
        }
    }
    (ai, di)
}

pub struct StepOut {
    pub table: UnitTable,
    pub touched: Vec<String>,
    pub step_hash: String,
}

/// One generator step (JS `step`).
pub fn step(table: &UnitTable, seed: &str, nonce: &str) -> StepOut {
    let rows = &table.rows;
    let mut next = table.cloned();
    if rows.is_empty() {
        let h = next.hash();
        return StepOut {
            table: next,
            touched: vec![],
            step_hash: h,
        };
    }
    let (ai, di) = argmin_densest(rows);
    let densest = &rows[di];
    let mut n2 = 0.0;
    for j in 0..densest.vec.len() {
        n2 += densest.vec[j] * densest.vec[j];
    }
    let dn = n2.sqrt();
    let dir: Vec<f64> = if dn > 0.0 {
        densest.vec.iter().map(|x| x / dn).collect()
    } else {
        vec![0.0; table.w]
    };

    // neighbours = adjacent indices, hash-chosen membership
    let mut cand: Vec<usize> = Vec::new();
    if ai >= 1 {
        cand.push(ai - 1);
    }
    if ai + 1 < rows.len() {
        cand.push(ai + 1);
    }
    let nbr_idx: Vec<usize> = cand
        .into_iter()
        .filter(|&i| {
            frac(
                seed,
                nonce,
                "nbr",
                &[rows[ai].id.clone(), rows[i].id.clone()],
            ) < 0.5
        })
        .collect();
    let touched_idx: Vec<usize> = std::iter::once(ai).chain(nbr_idx).collect();

    // fractal nudge toward a scaled-down copy of the densest direction
    let a = amp();
    for &i in &touched_idx {
        let scale = if i == ai { 1.0 } else { 0.5 };
        #[allow(clippy::needless_range_loop)] // JS indexes vec and dir by j
        for j in 0..next.rows[i].vec.len() {
            let mut d = a
                * scale
                * dir[j]
                * (0.5 + 0.5 * frac(seed, nonce, "vec", &[rows[i].id.clone(), j.to_string()]));
            if d > a {
                d = a;
            } else if d < -a {
                d = -a;
            }
            let vj = next.rows[i].vec[j];
            next.rows[i].vec[j] = vj + d;
        }
    }

    // mass rescale; the densest touched row absorbs the residual (I1)
    let draws: Vec<f64> = touched_idx
        .iter()
        .map(|&i| a * (2.0 * frac(seed, nonce, "mass", &[rows[i].id.clone()]) - 1.0))
        .collect();
    let mut dens_t = touched_idx[0];
    for &i in &touched_idx {
        if rows[i].mass > rows[dens_t].mass {
            dens_t = i;
        }
    }
    let mut residual = 0.0;
    for (p, &i) in touched_idx.iter().enumerate() {
        if i != dens_t {
            residual += rows[i].mass * draws[p];
        }
    }
    let mut d_dens = -residual / rows[dens_t].mass;
    let mut shrink = 1.0;
    if d_dens.abs() > a {
        shrink = a / d_dens.abs();
        d_dens = if d_dens > 0.0 { a } else { -a };
    }
    for (p, &i) in touched_idx.iter().enumerate() {
        let d = if i == dens_t {
            d_dens
        } else {
            draws[p] * shrink
        };
        next.rows[i].mass = rows[i].mass * (1.0 + d);
    }

    let step_hash = next.hash();
    StepOut {
        table: next,
        touched: touched_idx.iter().map(|&i| rows[i].id.clone()).collect(),
        step_hash,
    }
}

/// applyDrift(table, name) — the 20 pre-registered structural pivots. Unknown
/// names refuse fail-closed (never ignored).
pub fn apply_drift(table: &UnitTable, drift_name: &str, _seed: &str) -> Result<UnitTable, String> {
    let rows = &table.rows;
    let w = table.w;
    let mut next = table.cloned();
    if rows.is_empty() {
        return Ok(next);
    }
    let out = &mut next.rows;
    let (ai, di) = argmin_densest(rows);
    let mean = mean_vec(rows, w);
    match drift_name {
        "argmin-reparent" => {
            let (a, b): (Vec<f64>, Vec<f64>) = (rows[ai].vec.clone(), rows[di].vec.clone());
            for j in 0..w {
                out[ai].vec[j] = (a[j] + b[j]) / 2.0;
            }
        }
        "mass-flood" => {
            out[di].mass = rows[di].mass * 1.1;
        }
        "row-split" => {
            let src = &rows[di];
            let existing: Vec<String> = rows.iter().map(|r| r.id.clone()).collect();
            let mut k = 0i64;
            let mut cand = format!("{}~split", src.id);
            while existing.contains(&cand) {
                k += 1;
                cand = format!("{}~split{}", src.id, k);
            }
            let (id0, vec0, mass0) = (src.id.clone(), src.vec.clone(), src.mass);
            let r0 = Row {
                id: id0.clone(),
                vec: vec0.clone(),
                mass: mass0 / 2.0,
            };
            let r1 = Row {
                id: cand,
                vec: vec0,
                mass: mass0 / 2.0,
            };
            out.splice(di..di + 1, [r0, r1]);
        }
        "row-merge" => {
            if rows.len() >= 2 {
                let mut order: Vec<usize> = (0..rows.len()).collect();
                order.sort_by(|&a, &b| {
                    let d = rows[a].mass - rows[b].mass;
                    if d < 0.0 {
                        std::cmp::Ordering::Less
                    } else if d > 0.0 {
                        std::cmp::Ordering::Greater
                    } else {
                        a.cmp(&b)
                    }
                });
                let x = order[0];
                let y = order[1];
                let lo = x.min(y);
                let hi = x.max(y);
                let merged = Row {
                    id: format!("{}+{}", rows[x].id, rows[y].id),
                    vec: (0..w)
                        .map(|j| (rows[x].vec[j] + rows[y].vec[j]) / 2.0)
                        .collect(),
                    mass: rows[x].mass + rows[y].mass,
                };
                out.remove(hi);
                out.splice(lo..lo + 1, [merged]);
            }
        }
        "band-rotate" => {
            let last = out.pop().expect("non-empty");
            out.insert(0, last);
        }
        "floor-lift" => {
            out[ai].mass = rows[ai].mass * 1.5;
        }
        "entropy-dam" => {
            for (j, mv) in mean.iter().enumerate() {
                out[di].vec[j] = 0.5 * rows[di].vec[j] + 0.5 * *mv;
            }
        }
        "mirror-fold" => {
            for i in 0..rows.len() {
                let src = rows[i].vec.clone();
                let mut j = 1;
                while j < w {
                    out[i].vec[j] = -src[j];
                    j += 2;
                }
            }
        }
        "spring-cut" => {
            if rows.len() >= 2 {
                let mut best: i64 = -1;
                let mut best_c = f64::NEG_INFINITY;
                for i in 0..rows.len() {
                    if i == di {
                        continue;
                    }
                    let mut dot = 0.0;
                    let mut na = 0.0;
                    let mut nb = 0.0;
                    for j in 0..w {
                        dot += rows[i].vec[j] * rows[di].vec[j];
                        na += rows[i].vec[j] * rows[i].vec[j];
                        nb += rows[di].vec[j] * rows[di].vec[j];
                    }
                    let c = if na > 0.0 && nb > 0.0 {
                        dot / (na * nb).sqrt()
                    } else {
                        f64::NEG_INFINITY
                    };
                    if c > best_c {
                        best_c = c;
                        best = i as i64;
                    }
                }
                if best >= 0 {
                    let b = best as usize;
                    for j in 0..w {
                        out[b].vec[j] = rows[b].vec[j] * 0.5;
                    }
                }
            }
        }
        "phase-nudge" => {
            // JS: rows[i].vec[j] + 0.01 * Math.sin(j + i). libm seam: Rust
            // f64::sin vs V8 fdlibm — the differential gate KATs all 20 drift
            // hashes; a phase-nudge mismatch would be a DIVERGENCE.md item.
            for i in 0..rows.len() {
                for j in 0..w {
                    out[i].vec[j] = rows[i].vec[j] + 0.01 * ((j + i) as f64).sin();
                }
            }
        }
        "border-widen" => {
            for i in 0..rows.len() {
                out[i].vec[0] = rows[i].vec[0] * 1.2;
                if w > 1 {
                    let l = w - 1;
                    out[i].vec[l] = rows[i].vec[l] * 1.2;
                }
            }
        }
        "core-hollow" => {
            for (j, mv) in mean.iter().enumerate() {
                out[di].vec[j] = rows[di].vec[j] - *mv;
            }
        }
        "lattice-shear" => {
            for i in 0..rows.len() {
                for j in 0..w {
                    out[i].vec[j] = rows[i].vec[j] + 0.05 * rows[i].vec[(j + 1) % w];
                }
            }
        }
        "weight-fast" => {
            out[ai].mass = rows[ai].mass * 2.0;
        }
        "weight-slow" => {
            out[ai].mass = rows[ai].mass * 0.5;
        }
        "shallow-till" => {
            for i in 0..rows.len() {
                for j in 0..w {
                    out[i].vec[j] = rows[i].vec[j] + 0.01;
                }
            }
        }
        "deep-till" => {
            for i in 0..rows.len() {
                for j in 0..w {
                    out[i].vec[j] = rows[i].vec[j] + 0.05 * (if j % 2 == 0 { 1.0 } else { -1.0 });
                }
            }
        }
        "reverse-mass" => {
            for i in 0..rows.len() {
                out[i].mass = rows[i].mass * 0.9;
            }
        }
        "prune-tail" => {
            let last = rows.len() - 1;
            out[last].mass = rows[last].mass * 0.5;
        }
        "head-graft" => {
            let (a, b): (Vec<f64>, Vec<f64>) = (rows[ai].vec.clone(), rows[0].vec.clone());
            for j in 0..w {
                out[ai].vec[j] = (a[j] + b[j]) / 2.0;
            }
        }
        other => {
            return Err(format!(
                "apply_drift: unknown drift {} — the drift table is pre-registered (20 entries)",
                exoj_core::value::stringify(&Value::Str(other.to_string()))
            ));
        }
    }
    Ok(next)
}

pub struct RunOut {
    pub final_table: UnitTable,
    pub steps: i64,
    pub die_receipts: Vec<Value>,
    pub converged: bool,
}

/// Cell 01 run loop (JS `run`): fires the die on sensor lag above
/// SENSOR_LAG_MS (measured with the injectable clock) and on DEADLOCK_STEPS
/// consecutive unchanged stepHashes. Every die roll is receipted; when a
/// registry is provided, die-driven I2 crossings are scarred (never silent).
/// Receipt rows carry {reason, nonce, roll, raw, drift, lagMs?} in JS order.
pub fn run(
    table: &UnitTable,
    seed: &str,
    max_steps: i64,
    nonce_prefix: &str,
    clock: &mut dyn FnMut() -> f64,
    mut scars: Option<&mut StickyScarRegistry>,
) -> RunOut {
    let mut t = table.cloned();
    let mut last_hash = t.hash();
    let mut stall = 0i64;
    let mut die_receipts: Vec<Value> = Vec::new();
    let mut steps = 0i64;
    for i in 0..max_steps {
        let nonce = format!("{nonce_prefix}-{i}");
        let t0 = clock();
        let stepped = step(&t, seed, &nonce);
        let lag_ms = (clock() - t0).max(0.0);
        let mut next = stepped.table;
        if lag_ms > SENSOR_LAG_MS {
            let (roll, raw) = roll20(seed, &format!("lag:{nonce}"));
            let drift = DRIFTS[(roll - 1) as usize];
            let pre = next.cloned();
            next = apply_drift(&next, drift.0, seed).expect("pre-registered drift");
            die_receipts.push(obj(vec![
                ("reason", Value::Str("lag".into())),
                ("nonce", Value::Str(nonce.clone())),
                ("roll", int(roll as i64)),
                ("raw", Value::Str(raw.clone())),
                ("drift", Value::Str(drift.0.into())),
                ("lagMs", Value::Num(lag_ms)),
            ]));
            if let Some(reg) = scars.as_deref_mut() {
                if pre.proximity(&next) < MOTH_PROXIMITY {
                    let h = next.hash();
                    reg.scar(
                        "boundary-cross",
                        &format!("die drift {} crossed the I2 boundary (sensor lag)", drift.0),
                        &h,
                        Some(die_roll_receipt(roll, &raw, &nonce, drift.0)),
                    );
                }
            }
        }
        steps += 1;
        let h = next.hash();
        if h == last_hash {
            stall += 1;
        } else {
            stall = 0;
        }
        last_hash = h;
        t = next;
        if stall >= DEADLOCK_STEPS {
            let (roll, raw) = roll20(seed, &format!("deadlock:{nonce}"));
            let drift = DRIFTS[(roll - 1) as usize];
            let pre = t.cloned();
            t = apply_drift(&t, drift.0, seed).expect("pre-registered drift");
            die_receipts.push(obj(vec![
                ("reason", Value::Str("deadlock".into())),
                ("nonce", Value::Str(nonce.clone())),
                ("roll", int(roll as i64)),
                ("raw", Value::Str(raw.clone())),
                ("drift", Value::Str(drift.0.into())),
            ]));
            if let Some(reg) = scars.as_deref_mut() {
                if pre.proximity(&t) < MOTH_PROXIMITY {
                    let h = t.hash();
                    reg.scar(
                        "boundary-cross",
                        &format!("die drift {} crossed the I2 boundary (deadlock)", drift.0),
                        &h,
                        Some(die_roll_receipt(roll, &raw, &nonce, drift.0)),
                    );
                }
            }
            stall = 0;
            last_hash = t.hash();
            steps += 1;
        }
    }
    let converged = die_receipts.is_empty();
    RunOut {
        final_table: t,
        steps,
        die_receipts,
        converged,
    }
}

fn die_roll_receipt(roll: u8, raw: &str, nonce: &str, drift: &str) -> Value {
    obj(vec![
        ("roll", int(roll as i64)),
        ("raw", Value::Str(raw.to_string())),
        ("nonce", Value::Str(nonce.to_string())),
        ("drift", Value::Str(drift.to_string())),
    ])
}

/// JS default clock: deterministic zero lag (`function zeroClock(){return 0}`).
pub fn zero_clock() -> f64 {
    0.0
}
