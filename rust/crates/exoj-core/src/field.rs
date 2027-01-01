// The ExoJ field — a bit-exact Rust port of exoj/core.mjs `ExoJ`, with the
// cell state laid out SoA (design §4.2) while preserving the Map insertion
// order (= lattice build order) that JS scans for `_norm`, `tick`, `sense`
// and the save shell. Every float operation mirrors the JS source order; JS
// is the oracle (`rust/goldens/core/*`).

use crate::canon::{chain_hash, r4, EXOJ_GENESIS};
use crate::hex::{lattice_count, lattice_keys};
use crate::value::{int, num, obj, s, Value};

pub const GENESIS: &str = EXOJ_GENESIS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Policy {
    Seed,
    Deferred,
    Ledger,
    Refuse,
}

impl Policy {
    pub fn from_js_name(name: &str) -> Option<Policy> {
        match name {
            "seed" => Some(Policy::Seed),
            "deferred" => Some(Policy::Deferred),
            "ledger" => Some(Policy::Ledger),
            "refuse" => Some(Policy::Refuse),
            _ => None,
        }
    }
    pub fn as_str(&self) -> &'static str {
        match self {
            Policy::Seed => "seed",
            Policy::Deferred => "deferred",
            Policy::Ledger => "ledger",
            Policy::Refuse => "refuse",
        }
    }
}

/// Options for `jev_emit` (core.mjs defaults: tag '', program null,
/// backend 'classical', alpha 0.4).
#[derive(Clone, Debug)]
pub struct EmitOpts<'a> {
    pub tag: &'a str,
    pub program: Option<&'a str>,
    pub backend: &'a str,
    pub alpha: f64,
}

impl<'a> Default for EmitOpts<'a> {
    fn default() -> Self {
        EmitOpts {
            tag: "",
            program: None,
            backend: "classical",
            alpha: 0.4,
        }
    }
}

/// Which wall-clock bytes `save_shell` writes for observers. JS `attend`
/// stamps Date.now(); conformance runs pass explicit golden walls via
/// `Field::attend(name, Some(ms))` and save `AsStored`, or omit the key
/// entirely (`Deterministic`, the design §6.1 ruling).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WallPolicy {
    AsStored,
    Deterministic,
}

#[derive(Clone, Debug)]
pub enum ProgramEntry {
    /// `cell.programs.push(program)` from jevEmit opts — a plain string tag.
    Str(String),
    Prog(Program),
}

#[derive(Clone, Debug)]
pub struct Program {
    pub id: String,
    pub kind: ProgKind,
    pub action: String,
}

#[derive(Clone, Debug)]
pub enum ProgKind {
    /// { id, kind: 'every', period, next, action } — `next` cursor advances.
    Every { period: f64, next: f64 },
    /// { id, kind: 'at', at, action, done } — fires once.
    At { at: f64, done: bool },
}

impl Program {
    fn to_value(&self) -> Value {
        match &self.kind {
            ProgKind::Every { period, next } => obj(vec![
                ("id", s(&self.id)),
                ("kind", s("every")),
                ("period", num(*period)),
                ("next", num(*next)),
                ("action", s(&self.action)),
            ]),
            ProgKind::At { at, done } => obj(vec![
                ("id", s(&self.id)),
                ("kind", s("at")),
                ("at", num(*at)),
                ("action", s(&self.action)),
                ("done", Value::Bool(*done)),
            ]),
        }
    }
    fn from_value(v: &Value) -> Option<Program> {
        let id = v.get("id")?.as_str()?.to_string();
        let kind = match v.get("kind")?.as_str()? {
            "every" => ProgKind::Every {
                period: v.get("period")?.as_f64()?,
                next: v.get("next").and_then(|x| x.as_f64()).unwrap_or(0.0),
            },
            "at" => ProgKind::At {
                at: v.get("at")?.as_f64()?,
                done: v
                    .get("done")
                    .and_then(|x| match x {
                        Value::Bool(b) => Some(*b),
                        _ => None,
                    })
                    .unwrap_or(false),
            },
            _ => return None,
        };
        let action = v
            .get("action")
            .and_then(|x| x.as_str())
            .unwrap_or("refresh")
            .to_string();
        Some(Program { id, kind, action })
    }
}

#[derive(Clone, Debug)]
pub struct Stats {
    pub norms_fired: i64,
    pub shaved_mass: f64,
    pub collateral_mutations: i64,
    pub collateral_mass: f64,
    pub refusals: i64,
    pub refused_mass: f64,
}

impl Stats {
    fn zero() -> Stats {
        Stats {
            norms_fired: 0,
            shaved_mass: 0.0,
            collateral_mutations: 0,
            collateral_mass: 0.0,
            refusals: 0,
            refused_mass: 0.0,
        }
    }
    fn to_value(&self) -> Value {
        obj(vec![
            ("norms_fired", int(self.norms_fired)),
            ("shaved_mass", num(self.shaved_mass)),
            ("collateral_mutations", int(self.collateral_mutations)),
            ("collateral_mass", num(self.collateral_mass)),
            ("refusals", int(self.refusals)),
            ("refused_mass", num(self.refused_mass)),
        ])
    }
}

#[derive(Clone, Debug)]
pub struct VerifyResult {
    pub ok: bool,
    pub links: i64,
    pub tip: String,
    pub at: Option<i64>,
    pub why: Option<String>,
}

/// Displayed amplitudes of a cell (Cell.amps() in core.mjs).
#[derive(Clone, Copy, Debug)]
pub struct Amps {
    pub gamma: f64,
    pub eta: f64,
    pub delta: f64,
}

pub struct Field {
    name: String,
    radius: i32,
    policy: Policy,
    // SoA cell state, indexed by lattice order
    keys: Vec<(i32, i32)>,
    lo: Vec<i32>,
    hi: Vec<i32>,
    prefix: Vec<usize>,
    gamma: Vec<f64>,
    eta: Vec<f64>,
    delta: Vec<f64>,
    delta_override: Vec<Option<f64>>,
    strength: Vec<f64>,
    prob_mass: Vec<f64>,
    g: Vec<f64>,
    e: Vec<f64>,
    d: Vec<f64>,
    a_sum: Vec<f64>,
    touched: Vec<i64>,
    n_writes: Vec<i64>,
    // first-8-hex fragment identities stored as their 4 digest bytes (u32 BE);
    // rendered back to hex on save/quilt (cold paths)
    frags: Vec<Vec<u32>>,
    programs: Vec<Vec<ProgramEntry>>,
    seq: i64,
    // chain indices of deform/observe rows (JS shares ONE object between
    // this.deformations and this.chain — indices reproduce that identity
    // without per-emit clones)
    deformations: Vec<usize>,
    observations: Vec<usize>,
    // observers: insertion-ordered map name -> { seq, wall }
    observers: Vec<(String, i64, Option<u64>)>,
    chain: Vec<Value>,
    tip: String,
    stats: Stats,
    // collateral bookkeeping (core.mjs _ctarget/_cpre), target cell index
    c_target: Option<usize>,
    c_pre: Vec<(usize, f64, f64)>,
}

impl Field {
    pub fn new(name: &str, radius: i32, policy: Policy) -> Field {
        let keys = lattice_keys(radius);
        let n = keys.len();
        debug_assert_eq!(n, lattice_count(radius.max(0)));
        // dense (q,r) -> index: for fixed q the kept r range is contiguous
        let mut lo = vec![0i32; (radius.max(0) * 2 + 1) as usize];
        let mut hi = vec![0i32; (radius.max(0) * 2 + 1) as usize];
        let mut prefix = vec![0usize; (radius.max(0) * 2 + 1) as usize];
        let mut acc = 0usize;
        for qi in 0..(radius.max(0) * 2 + 1) as usize {
            let q = qi as i32 - radius;
            lo[qi] = (-radius).max(-q - radius);
            hi[qi] = radius.min(-q + radius);
            prefix[qi] = acc;
            acc += (hi[qi] - lo[qi] + 1) as usize;
        }
        let _ = n;
        Field {
            name: name.to_string(),
            radius,
            policy,
            keys,
            lo,
            hi,
            prefix,
            gamma: vec![0.0; n],
            eta: vec![1.0; n],
            delta: vec![0.5; n],
            delta_override: vec![None; n],
            strength: vec![0.0; n],
            prob_mass: vec![1.0; n],
            g: vec![0.0; n],
            e: vec![0.0; n],
            d: vec![0.0; n],
            a_sum: vec![0.0; n],
            touched: vec![0; n],
            n_writes: vec![0; n],
            frags: vec![Vec::new(); n],
            programs: vec![Vec::new(); n],
            seq: 0,
            deformations: Vec::new(),
            observations: Vec::new(),
            observers: Vec::new(),
            chain: Vec::new(),
            tip: GENESIS.to_string(),
            stats: Stats::zero(),
            c_target: None,
            c_pre: Vec::new(),
        }
    }

    /// Lattice index of (q, r), None when off-lattice (JS Map.has check).
    pub fn index(&self, q: i32, r: i32) -> Option<usize> {
        let rr = self.radius;
        if rr < 0 || q < -rr || q > rr {
            return None;
        }
        let qi = (q + rr) as usize;
        if r < self.lo[qi] || r > self.hi[qi] {
            return None;
        }
        Some(self.prefix[qi] + (r - self.lo[qi]) as usize)
    }

    /// (q,r) folded like jevEmit: off-lattice folds to the origin.
    fn fold(&self, q: i32, r: i32) -> (i32, i32) {
        if self.index(q, r).is_some() {
            (q, r)
        } else {
            (0, 0)
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn radius(&self) -> i32 {
        self.radius
    }
    pub fn policy(&self) -> Policy {
        self.policy
    }
    pub fn seq(&self) -> i64 {
        self.seq
    }
    pub fn chain_tip(&self) -> &str {
        &self.tip
    }
    pub fn chain(&self) -> &[Value] {
        &self.chain
    }
    /// Deform/observe event rows (shared with the chain, JS object identity).
    pub fn deformations(&self) -> Vec<&Value> {
        self.deformations.iter().map(|&i| &self.chain[i]).collect()
    }
    pub fn observations(&self) -> Vec<&Value> {
        self.observations.iter().map(|&i| &self.chain[i]).collect()
    }
    pub fn stats(&self) -> &Stats {
        &self.stats
    }
    pub fn stats_value(&self) -> Value {
        self.stats.to_value()
    }
    pub fn cell_key(&self, i: usize) -> (i32, i32) {
        self.keys[i]
    }
    pub fn cell_count(&self) -> usize {
        self.keys.len()
    }
    pub fn cell_prob_mass(&self, i: usize) -> f64 {
        self.prob_mass[i]
    }
    pub fn cell_touched(&self, i: usize) -> i64 {
        self.touched[i]
    }
    /// All cells in Map (lattice) insertion order as (key, q, r, γ, η, Δ, touched)
    /// on the DISPLAYED amplitudes — the shape normalizeView consumes.
    pub fn all_cells_view(&self) -> Vec<(String, i32, i32, f64, f64, f64, i64)> {
        (0..self.keys.len())
            .map(|i| {
                let (q, r) = self.keys[i];
                let a = self.amps(i);
                (
                    format!("{q},{r}"),
                    q,
                    r,
                    a.gamma,
                    a.eta,
                    a.delta,
                    self.touched[i],
                )
            })
            .collect()
    }

    pub fn observer_names(&self) -> Vec<String> {
        self.observers.iter().map(|(n, _, _)| n.clone()).collect()
    }

    /// Displayed amplitudes of a cell (amps() — the only place 'ledger' aggregates).
    pub fn amps(&self, i: usize) -> Amps {
        let delta = match self.delta_override[i] {
            Some(v) => v,
            None => {
                if self.a_sum[i] > 0.0 {
                    self.d[i] / self.a_sum[i]
                } else {
                    self.delta[i]
                }
            }
        };
        if self.a_sum[i] > 0.0 {
            Amps {
                gamma: self.g[i] / self.a_sum[i],
                eta: self.e[i] / self.a_sum[i],
                delta,
            }
        } else {
            Amps {
                gamma: self.gamma[i],
                eta: self.eta[i],
                delta,
            }
        }
    }

    fn soft_write(&mut self, i: usize, g: f64, e: f64, d: f64, alpha: f64) {
        // core.mjs Cell.softWrite — exact op order: (1 - alpha) * this.gamma + alpha * g
        let one_m = 1.0 - alpha;
        self.gamma[i] = one_m * self.gamma[i] + alpha * g;
        self.eta[i] = one_m * self.eta[i] + alpha * e;
        self.delta[i] = one_m * self.delta[i] + alpha * d;
        self.strength[i] = self.strength[i].max(g);
        self.prob_mass[i] = (1.0f64).min(self.prob_mass[i] * 0.98 + 0.02);
        self.touched[i] += 1;
    }

    fn accumulate(&mut self, i: usize, g: f64, e: f64, d: f64, alpha: f64) {
        // core.mjs Cell.accumulate — commutative α-weighted accumulation
        self.g[i] += alpha * g;
        self.e[i] += alpha * e;
        self.d[i] += alpha * d;
        self.a_sum[i] += alpha;
        self.strength[i] = self.strength[i].max(g);
        self.prob_mass[i] = (1.0f64).min(self.prob_mass[i] * 0.98 + 0.02);
        self.touched[i] += 1;
        self.n_writes[i] += 1;
    }

    fn push(&mut self, mut row: Value) {
        let h = chain_hash(&row, &self.tip);
        self.tip = h;
        if let Value::Obj(entries) = &mut row {
            entries.push(("row_hash".to_string(), Value::Str(self.tip.clone())));
        }
        self.chain.push(row);
    }

    /// The seed's silent field-wide norm (verbatim semantics + float order).
    fn norm(&mut self) {
        let n = self.keys.len();
        let mut g = 0.0;
        let mut e = 0.0;
        let mut active = 0usize;
        for i in 0..n {
            if self.touched[i] > 0 {
                g += self.gamma[i];
                e += self.eta[i];
                active += 1;
            }
        }
        if active == 0 {
            return;
        }
        let cnt = active as f64;
        g /= cnt;
        e /= cnt;
        let ssum = g + e;
        if ssum > 1.001 {
            let before = (g + e) * cnt;
            for i in 0..n {
                if self.touched[i] > 0 {
                    self.gamma[i] /= ssum;
                    self.eta[i] /= ssum;
                }
            }
            let after = (g / ssum + e / ssum) * cnt;
            self.stats.norms_fired += 1;
            self.stats.shaved_mass += before - after;
        }
    }

    fn collateral_snapshot(&mut self, target: usize) {
        self.c_target = Some(target);
        self.c_pre.clear();
        let n = self.keys.len();
        for i in 0..n {
            if self.touched[i] > 0 && i != target {
                self.c_pre.push((i, self.gamma[i], self.eta[i]));
            }
        }
    }

    fn collateral_delta(&self) -> (i64, f64) {
        let mut cells = 0i64;
        let mut mass = 0.0f64;
        for &(i, g0, e0) in &self.c_pre {
            if self.gamma[i] != g0 || self.eta[i] != e0 {
                cells += 1;
                mass += (self.gamma[i] - g0).abs() + (self.eta[i] - e0).abs();
            }
        }
        (cells, mass)
    }

    /// JEV emit — a soft vectorized progression; never a definite token.
    /// Returns the chained row (with row_hash), matching the JS return.
    pub fn jev_emit(
        &mut self,
        q: i32,
        r: i32,
        gamma: f64,
        eta: f64,
        delta: f64,
        opts: &EmitOpts,
    ) -> &Value {
        let (q, r) = self.fold(q, r); // seed compat: off-lattice folds to origin
        let i = self.index(q, r).expect("origin always on the lattice");
        let a = self.amps(i);
        let pre_sigma = a.gamma + a.eta;

        if self.policy == Policy::Refuse {
            let one_m = 1.0 - opts.alpha;
            let post_g = one_m * self.gamma[i] + opts.alpha * gamma;
            let post_e = one_m * self.eta[i] + opts.alpha * eta;
            if post_g + post_e > 1.0 + 1e-12 {
                self.seq += 1;
                self.stats.refusals += 1;
                self.stats.refused_mass += gamma + eta;
                let row = obj(vec![
                    ("kind", s("refuse")),
                    ("seq", int(self.seq)),
                    ("q", int(q as i64)),
                    ("r", int(r as i64)),
                    ("\u{3b3}", num(gamma)),
                    ("\u{3b7}", num(eta)),
                    ("\u{394}", num(delta)),
                    ("alpha", num(opts.alpha)),
                    ("tag", s(opts.tag)),
                    ("backend", s(opts.backend)),
                    (
                        "program",
                        match opts.program {
                            Some(p) => s(p),
                            None => Value::Null,
                        },
                    ),
                    ("would_be_\u{3a3}", num(post_g + post_e)),
                    ("boundary", num(1.0)),
                    (
                        "note",
                        s("write refused at the boundary; ledger unchanged; refusal counted"),
                    ),
                ]);
                self.push(row);
                return self.chain.last().unwrap();
            }
        }

        match self.policy {
            Policy::Ledger => self.accumulate(i, gamma, eta, delta, opts.alpha),
            _ => self.soft_write(i, gamma, eta, delta, opts.alpha),
        }

        self.seq += 1;
        if self.touched[i] < 1 {
            self.touched[i] = 1; // Math.max(cell.touched, 1)
        }
        let frag_digest = crate::sha256::sha256(
            format!("{}|{}|{}|{}|{}", self.name, q, r, self.seq, opts.backend).as_bytes(),
        );
        let frag = u32::from_be_bytes([
            frag_digest[0],
            frag_digest[1],
            frag_digest[2],
            frag_digest[3],
        ]);
        if !self.frags[i].contains(&frag) {
            self.frags[i].push(frag);
        }
        if let Some(p) = opts.program {
            self.programs[i].push(ProgramEntry::Str(p.to_string()));
        }

        let ev = obj(vec![
            ("kind", s("deform")),
            ("seq", int(self.seq)),
            ("q", int(q as i64)),
            ("r", int(r as i64)),
            ("\u{3b3}", num(gamma)),
            ("\u{3b7}", num(eta)),
            ("\u{394}", num(delta)),
            ("alpha", num(opts.alpha)),
            ("tag", s(opts.tag)),
            ("backend", s(opts.backend)),
            (
                "program",
                match opts.program {
                    Some(p) => s(p),
                    None => Value::Null,
                },
            ),
            ("cell_\u{3a3}_pre", num(pre_sigma)),
        ]);
        // JS pushes the SAME object then _push adds row_hash: the recorded
        // deformation rows carry their row_hash (indices = shared identity)
        let deform_at = self.chain.len();
        self.push(ev);
        self.deformations.push(deform_at);
        if self.policy == Policy::Seed {
            // the reference renormalises AFTER EVERY emit, silently, field-wide
            self.collateral_snapshot(i);
            self.norm();
            let (cm, mm) = self.collateral_delta();
            self.stats.collateral_mutations += cm;
            self.stats.collateral_mass += mm;
        }
        self.chain.last().unwrap()
    }

    /// Observation: the ONLY collapse, explicit and recorded.
    pub fn observe(&mut self, q: i32, r: i32, definite: f64) -> &Value {
        let (q, r) = self.fold(q, r);
        let i = self.index(q, r).expect("origin always on the lattice");
        let old_prob = self.prob_mass[i];
        self.prob_mass[i] = 0.0;
        self.delta[i] = definite;
        self.delta_override[i] = Some(definite);
        self.seq += 1;
        let obs = obj(vec![
            ("kind", s("observe")),
            ("seq", int(self.seq)),
            ("q", int(q as i64)),
            ("r", int(r as i64)),
            ("definite_\u{394}", num(definite)),
            ("prev_prob", num(old_prob)),
        ]);
        let at = self.chain.len();
        self.push(obs);
        self.observations.push(at);
        self.chain.last().unwrap()
    }

    /// Register an observer (JS `attend`). `wall_ms`: Some to reproduce a saved
    /// JS shell's wall bytes; None for the deterministic conformance shell
    /// (wall key omitted — design §6.1 ruling).
    pub fn attend(&mut self, observer: &str, wall_ms: Option<u64>) -> Vec<String> {
        if !self.observers.iter().any(|(n, _, _)| n == observer) {
            self.observers
                .push((observer.to_string(), self.seq, wall_ms));
        } else {
            let slot = self
                .observers
                .iter_mut()
                .find(|(n, _, _)| n == observer)
                .unwrap();
            slot.1 = self.seq;
            slot.2 = wall_ms;
        }
        let row = obj(vec![
            ("kind", s("attend")),
            ("seq", int(self.seq)),
            ("observer", s(observer)),
            ("prev", Value::Str(self.tip.clone())),
        ]);
        self.push(row);
        self.observer_names()
    }

    /// Attach a temporal program (core.mjs attachProgram). `spec` is the raw
    /// JS spec object: { id, kind: 'every', period, start?, action? } or
    /// { id, kind: 'at', at, action? }.
    pub fn attach_program(&mut self, q: i32, r: i32, spec: &Value) -> &Value {
        let (q, r) = self.fold(q, r);
        let i = self.index(q, r).expect("origin always on the lattice");
        let id = spec
            .get("id")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let is_every = matches!(spec.get("kind").and_then(|x| x.as_str()), Some("every"));
        let action = match spec.get("action") {
            Some(Value::Str(a)) => a.clone(),
            _ => "refresh".to_string(),
        };
        let full = if is_every {
            let period = spec.get("period").and_then(|x| x.as_f64()).unwrap_or(0.0);
            let next = match spec.get("start") {
                Some(v) if !v.is_null() => v.as_f64().unwrap_or(period),
                _ => period,
            };
            Program {
                id,
                kind: ProgKind::Every { period, next },
                action,
            }
        } else {
            let at = spec.get("at").and_then(|x| x.as_f64()).unwrap_or(0.0);
            Program {
                id,
                kind: ProgKind::At { at, done: false },
                action,
            }
        };
        let snapshot = full.to_value();
        self.programs[i].push(ProgramEntry::Prog(Program {
            id: full.id.clone(),
            kind: full.kind.clone(),
            action: full.action.clone(),
        }));
        self.seq += 1;
        let row = obj(vec![
            ("kind", s("program_attach")),
            ("seq", int(self.seq)),
            ("q", int(q as i64)),
            ("r", int(r as i64)),
            ("program", s(&full.id)),
            ("spec", snapshot),
        ]);
        self.push(row);
        self.chain.last().unwrap()
    }

    /// Advance the logical clock: programs fire in cell (lattice) order,
    /// program push order, exactly like core.mjs tick().
    pub fn tick(&mut self, t: f64) -> Vec<Value> {
        let mut fired = Vec::new();
        let n = self.keys.len();
        for i in 0..n {
            if self.touched[i] == 0 {
                continue;
            }
            let cell_q = self.keys[i].0;
            let cell_r = self.keys[i].1;
            let count = self.programs[i].len();
            for pi in 0..count {
                if matches!(self.programs[i][pi], ProgramEntry::Str(_)) {
                    continue; // plain-string program tags never fire
                }
                // borrow-split: read cursor, then emit through &mut self
                let (id, next_fire) = match &self.programs[i][pi] {
                    ProgramEntry::Prog(Program {
                        id,
                        kind: ProgKind::Every { next, .. },
                        ..
                    }) => (id.clone(), Some(*next)),
                    ProgramEntry::Prog(Program {
                        id,
                        kind: ProgKind::At { at, done: false },
                        ..
                    }) => (id.clone(), Some(*at)),
                    _ => continue,
                };
                let mut cursor = next_fire.unwrap();
                let every = matches!(
                    self.programs[i][pi],
                    ProgramEntry::Prog(Program {
                        kind: ProgKind::Every { .. },
                        ..
                    })
                );
                if every {
                    while cursor <= t {
                        let a = self.amps(i);
                        let tagstr = format!("program:{id}");
                        let opts = EmitOpts {
                            tag: &tagstr,
                            program: None,
                            backend: "program",
                            alpha: 0.2,
                        };
                        self.jev_emit(cell_q, cell_r, a.gamma, a.eta, a.delta, &opts);
                        fired.push(obj(vec![
                            ("program", s(&id)),
                            ("q", int(cell_q as i64)),
                            ("r", int(cell_r as i64)),
                            ("t", num(cursor)),
                        ]));
                        let period = match &self.programs[i][pi] {
                            ProgramEntry::Prog(Program {
                                kind: ProgKind::Every { period, .. },
                                ..
                            }) => *period,
                            _ => break,
                        };
                        cursor += period;
                        if let ProgramEntry::Prog(Program {
                            kind: ProgKind::Every { next, .. },
                            ..
                        }) = &mut self.programs[i][pi]
                        {
                            *next = cursor;
                        }
                    }
                } else if cursor <= t {
                    let a = self.amps(i);
                    let tagstr = format!("program:{id}");
                    let opts = EmitOpts {
                        tag: &tagstr,
                        program: None,
                        backend: "program",
                        alpha: 0.2,
                    };
                    self.jev_emit(cell_q, cell_r, a.gamma, a.eta, a.delta, &opts);
                    fired.push(obj(vec![
                        ("program", s(&id)),
                        ("q", int(cell_q as i64)),
                        ("r", int(cell_r as i64)),
                        ("t", num(cursor)),
                    ]));
                    if let ProgramEntry::Prog(Program {
                        kind: ProgKind::At { done, .. },
                        ..
                    }) = &mut self.programs[i][pi]
                    {
                        *done = true;
                    }
                }
            }
        }
        fired
    }

    /// Pure sense read (sense()). Key order = core.mjs literal order.
    pub fn sense(&self) -> Value {
        let n = self.keys.len();
        let mut g = 0.0;
        let mut e = 0.0;
        let mut d = 0.0;
        let mut zone = 0i64;
        let mut po = 0.0;
        let mut max_cell_sigma = 0.0;
        let mut active = 0usize;
        for i in 0..n {
            if self.touched[i] == 0 {
                continue;
            }
            active += 1;
            let a = self.amps(i);
            g += a.gamma;
            e += a.eta;
            d += a.delta;
            if a.delta >= 0.4 && a.delta <= 0.6 {
                zone += 1;
            }
            po += self.prob_mass[i];
            let ssum = a.gamma + a.eta;
            if ssum > max_cell_sigma {
                max_cell_sigma = ssum;
            }
        }
        if active == 0 {
            return obj(vec![
                ("\u{3b3}", num(0.0)),
                ("\u{3b7}", num(1.0)),
                ("\u{394}", num(0.5)),
                ("\u{3a3}", num(1.0)),
                ("active", int(0)),
                ("zone", int(0)),
                ("prob_open", num(1.0)),
                ("observers", Value::Arr(vec![])),
                ("deformations", int(self.deformations.len() as i64)),
                ("observations", int(self.observations.len() as i64)),
                ("policy", s(self.policy.as_str())),
                ("chain_tip", Value::Str(self.tip.clone())),
            ]);
        }
        let cnt = active as f64;
        let mean_sigma = g / cnt + e / cnt;
        let f = if mean_sigma > 1.0 {
            1.0 / mean_sigma
        } else {
            1.0
        };
        obj(vec![
            ("\u{3b3}", num(g / cnt)),
            ("\u{3b7}", num(e / cnt)),
            ("\u{394}", num(d / cnt)),
            ("\u{3a3}", num(mean_sigma)),
            ("\u{3a3}_normed", num(mean_sigma * f)),
            ("max_cell_\u{3a3}", num(max_cell_sigma)),
            ("active", int(active as i64)),
            ("zone", num(zone as f64 / cnt)),
            ("prob_open", num(po / cnt)),
            ("deformations", int(self.deformations.len() as i64)),
            ("observations", int(self.observations.len() as i64)),
            (
                "observers",
                Value::Arr(self.observer_names().into_iter().map(|x| s(&x)).collect()),
            ),
            ("policy", s(self.policy.as_str())),
            ("chain_tip", Value::Str(self.tip.clone())),
            ("norms_fired", int(self.stats.norms_fired)),
            ("refusals", int(self.stats.refusals)),
        ])
    }

    /// normalizeView(cellList) — pure sense-time view over a cell list (the
    /// experiments import this; the field's own view scan lives in sense()).
    /// Returns (key, {γ,η,Δ}) in insertion order; key is "q,r".
    pub fn normalize_view(&self, cells: &[usize]) -> Vec<(String, Value)> {
        let active: Vec<usize> = cells
            .iter()
            .copied()
            .filter(|&i| self.touched[i] > 0)
            .collect();
        let mut out = Vec::new();
        if active.is_empty() {
            return out;
        }
        let mut g = 0.0;
        let mut e = 0.0;
        for &i in &active {
            let a = self.amps(i);
            g += a.gamma;
            e += a.eta;
        }
        let cnt = active.len() as f64;
        let ssum = g / cnt + e / cnt;
        let f = if ssum > 1.0 { 1.0 / ssum } else { 1.0 };
        for &i in &active {
            let a = self.amps(i);
            let (q, r) = self.keys[i];
            out.push((
                format!("{q},{r}"),
                obj(vec![
                    ("\u{3b3}", num(a.gamma * f)),
                    ("\u{3b7}", num(a.eta * f)),
                    ("\u{394}", num(a.delta)),
                ]),
            ));
        }
        out
    }

    /// All touched cell indices in lattice order.
    pub fn active_cells(&self) -> Vec<usize> {
        (0..self.keys.len())
            .filter(|&i| self.touched[i] > 0)
            .collect()
    }

    pub fn cell_state(&self, q: i32, r: i32) -> Option<CellView<'_>> {
        let i = self.index(q, r)?;
        Some(CellView { f: self, i })
    }

    pub fn quilt_snapshot(&self) -> Value {
        let mut rows = Vec::new();
        for i in 0..self.keys.len() {
            if self.touched[i] == 0 {
                continue;
            }
            let (q, r) = self.keys[i];
            let a = self.amps(i);
            let frags: Vec<Value> = self.frags[i]
                .iter()
                .rev()
                .take(4)
                .rev()
                .map(|f| Value::Str(format!("{f:08x}")))
                .collect();
            let progs: Vec<Value> = self.programs[i]
                .iter()
                .rev()
                .take(3)
                .rev()
                .map(|p| match p {
                    ProgramEntry::Str(t) => Value::Str(t.clone()),
                    ProgramEntry::Prog(pr) => pr.to_value(),
                })
                .collect();
            rows.push(obj(vec![
                ("q", int(q as i64)),
                ("r", int(r as i64)),
                ("\u{3b3}", num(r4(a.gamma))),
                ("\u{3b7}", num(r4(a.eta))),
                ("\u{394}", num(r4(a.delta))),
                ("str", num(r4(self.strength[i]))),
                ("prob", num(r4(self.prob_mass[i]))),
                ("frags", Value::Arr(frags)),
                ("programs", Value::Arr(progs)),
                ("touched", int(self.touched[i])),
            ]));
        }
        Value::Arr(rows)
    }

    /// The runnable shell of core.mjs save() — same key order, so
    /// stringify_pretty reproduces JSON.stringify(state, null, 2) bytes.
    pub fn save_shell(&self, wall: WallPolicy) -> Value {
        let mut cells_raw = Vec::new();
        for i in 0..self.keys.len() {
            if self.touched[i] == 0 {
                continue;
            }
            let (q, r) = self.keys[i];
            let progs: Vec<Value> = self.programs[i]
                .iter()
                .map(|p| match p {
                    ProgramEntry::Str(t) => Value::Str(t.clone()),
                    ProgramEntry::Prog(pr) => pr.to_value(),
                })
                .collect();
            cells_raw.push(obj(vec![
                ("q", int(q as i64)),
                ("r", int(r as i64)),
                ("gamma", num(self.gamma[i])),
                ("eta", num(self.eta[i])),
                ("delta", num(self.delta[i])),
                ("strength", num(self.strength[i])),
                (
                    "frags",
                    Value::Arr(
                        self.frags[i]
                            .iter()
                            .map(|f| Value::Str(format!("{f:08x}")))
                            .collect(),
                    ),
                ),
                ("programs", Value::Arr(progs)),
                ("touched", int(self.touched[i])),
                ("prob_mass", num(self.prob_mass[i])),
                (
                    "delta_override",
                    match self.delta_override[i] {
                        Some(v) => num(v),
                        None => Value::Null,
                    },
                ),
                ("G", num(self.g[i])),
                ("E", num(self.e[i])),
                ("D", num(self.d[i])),
                ("aSum", num(self.a_sum[i])),
                ("n", int(self.n_writes[i])),
            ]));
        }
        let observers: Vec<(String, Value)> = self
            .observers
            .iter()
            .map(|(name, seq, w)| {
                let mut entries = vec![("seq".to_string(), int(*seq))];
                if let WallPolicy::AsStored = wall {
                    entries.push(("wall".to_string(), num(w.unwrap_or(0) as f64)));
                }
                (name.clone(), Value::Obj(entries))
            })
            .collect();
        obj(vec![
            ("format", s("exoj-shell-v1")),
            ("name", Value::Str(self.name.clone())),
            ("radius", int(self.radius as i64)),
            ("policy", s(self.policy.as_str())),
            ("seq", int(self.seq)),
            ("sense", self.sense()),
            ("quilt", self.quilt_snapshot()),
            ("cells_raw", Value::Arr(cells_raw)),
            (
                "deformations",
                Value::Arr(
                    self.deformations
                        .iter()
                        .map(|&i| self.chain[i].clone())
                        .collect(),
                ),
            ),
            (
                "observations",
                Value::Arr(
                    self.observations
                        .iter()
                        .map(|&i| self.chain[i].clone())
                        .collect(),
                ),
            ),
            ("observers", Value::Obj(observers)),
            ("stats", self.stats.to_value()),
            ("chain", Value::Arr(self.chain.clone())),
            ("chain_tip", Value::Str(self.tip.clone())),
        ])
    }

    /// JSON bytes of the shell exactly as core.mjs writeFileSync writes them.
    pub fn save_json(&self, wall: WallPolicy) -> String {
        crate::value::stringify_pretty(&self.save_shell(wall))
    }

    pub fn verify_chain(&self) -> VerifyResult {
        let mut prev = GENESIS.to_string();
        for row in &self.chain {
            let rh = row
                .get("row_hash")
                .and_then(|x| x.as_str())
                .map(|x| x.to_string());
            let at = row.get("seq").and_then(|x| x.as_i64());
            let rh = match rh {
                Some(rh) => rh,
                None => {
                    return VerifyResult {
                        ok: false,
                        links: 0,
                        tip: String::new(),
                        at,
                        why: Some("missing row_hash".into()),
                    }
                }
            };
            let want = chain_hash(row, &prev);
            if want != rh {
                return VerifyResult {
                    ok: false,
                    links: 0,
                    tip: String::new(),
                    at,
                    why: Some("hash mismatch".into()),
                };
            }
            prev = rh;
        }
        VerifyResult {
            ok: true,
            links: self.chain.len() as i64,
            tip: self.tip.clone(),
            at: None,
            why: None,
        }
    }

    /// Load a shell written by JS save() (ExoJ.load). Strict on the essentials;
    /// cells_raw restores raw state, chain restores the tip.
    pub fn load_shell(state: &Value) -> Result<Field, String> {
        let name = state
            .get("name")
            .and_then(|x| x.as_str())
            .ok_or("shell: name")?;
        let radius = state
            .get("radius")
            .and_then(|x| x.as_i64())
            .ok_or("shell: radius")? as i32;
        let policy = Policy::from_js_name(
            state
                .get("policy")
                .and_then(|x| x.as_str())
                .ok_or("shell: policy")?,
        )
        .ok_or("shell: unknown policy")?;
        let mut field = Field::new(name, radius, policy);
        field.seq = state.get("seq").and_then(|x| x.as_i64()).unwrap_or(0);
        if let Some(rows) = state.get("cells_raw").and_then(|x| x.as_arr()) {
            for raw in rows {
                let q = raw
                    .get("q")
                    .and_then(|x| x.as_i64())
                    .ok_or("cells_raw: q")? as i32;
                let r = raw
                    .get("r")
                    .and_then(|x| x.as_i64())
                    .ok_or("cells_raw: r")? as i32;
                let i = field
                    .index(q, r)
                    .ok_or(format!("cells_raw: ({q},{r}) off the lattice"))?;
                field.gamma[i] = raw.get("gamma").and_then(|x| x.as_f64()).unwrap_or(0.0);
                field.eta[i] = raw.get("eta").and_then(|x| x.as_f64()).unwrap_or(1.0);
                field.delta[i] = raw.get("delta").and_then(|x| x.as_f64()).unwrap_or(0.5);
                field.strength[i] = raw.get("strength").and_then(|x| x.as_f64()).unwrap_or(0.0);
                field.touched[i] = raw.get("touched").and_then(|x| x.as_i64()).unwrap_or(0);
                field.prob_mass[i] = raw.get("prob_mass").and_then(|x| x.as_f64()).unwrap_or(1.0);
                field.delta_override[i] = match raw.get("delta_override") {
                    Some(v) if !v.is_null() => v.as_f64(),
                    _ => None,
                };
                field.g[i] = raw.get("G").and_then(|x| x.as_f64()).unwrap_or(0.0);
                field.e[i] = raw.get("E").and_then(|x| x.as_f64()).unwrap_or(0.0);
                field.d[i] = raw.get("D").and_then(|x| x.as_f64()).unwrap_or(0.0);
                field.a_sum[i] = raw.get("aSum").and_then(|x| x.as_f64()).unwrap_or(0.0);
                field.n_writes[i] = raw.get("n").and_then(|x| x.as_i64()).unwrap_or(0);
                if let Some(frags) = raw.get("frags").and_then(|x| x.as_arr()) {
                    field.frags[i] = frags
                        .iter()
                        .filter_map(|f| f.as_str().and_then(|s| u32::from_str_radix(s, 16).ok()))
                        .collect();
                }
                if let Some(progs) = raw.get("programs").and_then(|x| x.as_arr()) {
                    let mut v = Vec::new();
                    for p in progs {
                        match p {
                            Value::Str(t) => v.push(ProgramEntry::Str(t.clone())),
                            Value::Obj(_) => v.push(ProgramEntry::Prog(
                                Program::from_value(p).ok_or("programs: shape")?,
                            )),
                            _ => {}
                        }
                    }
                    field.programs[i] = v;
                }
            }
        }
        field.chain = state
            .get("chain")
            .and_then(|x| x.as_arr())
            .map(<[Value]>::to_vec)
            .unwrap_or_default();
        // map loaded deform/observe arrays back onto chain positions by row
        // identity (row_hash): save() stored the same shared JS objects
        let by_hash: std::collections::HashMap<String, usize> = field
            .chain
            .iter()
            .enumerate()
            .filter_map(|(idx, row)| {
                row.get("row_hash")
                    .and_then(|x| x.as_str())
                    .map(|h| (h.to_string(), idx))
            })
            .collect();
        let map_idx = |arr: Option<&Value>| -> Vec<usize> {
            arr.and_then(|x| x.as_arr())
                .map(|rows| {
                    rows.iter()
                        .filter_map(|row| {
                            row.get("row_hash")
                                .and_then(|x| x.as_str())
                                .and_then(|h| by_hash.get(h))
                                .copied()
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        field.deformations = map_idx(state.get("deformations"));
        field.observations = map_idx(state.get("observations"));
        if let Some(Value::Obj(entries)) = state.get("observers") {
            field.observers = entries
                .iter()
                .map(|(k, v)| {
                    let seq = v.get("seq").and_then(|x| x.as_i64()).unwrap_or(0);
                    let wall = v.get("wall").and_then(|x| x.as_f64()).map(|x| x as u64);
                    (k.clone(), seq, wall)
                })
                .collect();
        }
        if let Some(stats) = state.get("stats") {
            field.stats = Stats {
                norms_fired: stats
                    .get("norms_fired")
                    .and_then(|x| x.as_i64())
                    .unwrap_or(0),
                shaved_mass: stats
                    .get("shaved_mass")
                    .and_then(|x| x.as_f64())
                    .unwrap_or(0.0),
                collateral_mutations: stats
                    .get("collateral_mutations")
                    .and_then(|x| x.as_i64())
                    .unwrap_or(0),
                collateral_mass: stats
                    .get("collateral_mass")
                    .and_then(|x| x.as_f64())
                    .unwrap_or(0.0),
                refusals: stats.get("refusals").and_then(|x| x.as_i64()).unwrap_or(0),
                refused_mass: stats
                    .get("refused_mass")
                    .and_then(|x| x.as_f64())
                    .unwrap_or(0.0),
            };
        }
        field.tip = state
            .get("chain_tip")
            .and_then(|x| x.as_str())
            .unwrap_or(GENESIS)
            .to_string();
        Ok(field)
    }
}

/// Read view of one cell (test/inspection helper).
pub struct CellView<'a> {
    f: &'a Field,
    i: usize,
}

impl<'a> CellView<'a> {
    pub fn amps(&self) -> Amps {
        self.f.amps(self.i)
    }
    pub fn prob_mass(&self) -> f64 {
        self.f.prob_mass[self.i]
    }
    pub fn touched(&self) -> i64 {
        self.f.touched[self.i]
    }
    pub fn gamma(&self) -> f64 {
        self.f.gamma[self.i]
    }
    pub fn eta(&self) -> f64 {
        self.f.eta[self.i]
    }
    pub fn delta_raw(&self) -> f64 {
        self.f.delta[self.i]
    }
    pub fn strength(&self) -> f64 {
        self.f.strength[self.i]
    }
    pub fn frags(&self) -> Vec<String> {
        self.f.frags[self.i]
            .iter()
            .map(|f| format!("{f:08x}"))
            .collect()
    }
    pub fn n(&self) -> i64 {
        self.f.n_writes[self.i]
    }
    pub fn a_sum(&self) -> f64 {
        self.f.a_sum[self.i]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lattice_counts() {
        assert_eq!(Field::new("t", 4, Policy::Seed).keys.len(), 61);
        assert_eq!(Field::new("t", 6, Policy::Ledger).keys.len(), 127);
        assert_eq!(Field::new("t", 0, Policy::Seed).keys.len(), 1);
    }

    #[test]
    fn fold_off_lattice() {
        let f = Field::new("t", 2, Policy::Ledger);
        assert_eq!(f.fold(9, 9), (0, 0));
        assert_eq!(f.fold(1, 1), (1, 1));
        assert_eq!(f.fold(2, 2), (0, 0)); // hexDist 2? |2|+|4|+|2| = 8/2 = 4 > 2
    }

    #[test]
    fn genesis_tip() {
        let f = Field::new("t", 1, Policy::Seed);
        assert_eq!(f.chain_tip(), "EXOJ-GENESIS");
        assert!(f.verify_chain().ok);
    }
}
