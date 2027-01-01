// atlas.mjs — THE ATLAS KIT (wave-66 method, executable): agent-free gate
// sweep over 29 works / 528 parts on ExoJ('atlas-gatesweep', 6, 'ledger'),
// the verify battery, and the csv emit. The clock and the observer walls are
// INJECTABLE here (JS stamps Date.now() into gate-map.date and
// observers[*].wall) — the chain itself is clock-free, so the sweep tip
// 13463fd0… reproduces for any injected date; conformance runs pass the
// pinned values from the committed artifact of record.

use crate::atlas_const::{LAYER_NAMES, PROTOCOL, RULES};
use exoj_core::canon::js_round;
use exoj_core::canon::EXOJ_GENESIS;
use exoj_core::value::{int, num, obj, Value};
use exoj_core::{Field, Policy, Value as V, WallPolicy};
use std::fs;
use std::path::Path;

pub use crate::atlas_const;

/// Work ordering: JS `a.family.localeCompare(b.family) || a.work.localeCompare(b.work)`
/// — V8 default (ICU) collation. For the corpus key set this is primary-level
/// case-insensitive with code-unit tiebreak; KAT-pinned against
/// rust/goldens/atlas/work_order.json (the single sensitive pair is
/// MicroMoth-quilt vs cot-quilt — plain UTF-16 sort would flip it).
pub fn collate(a: &str, b: &str) -> std::cmp::Ordering {
    let lower = |s: &str| -> Vec<u16> {
        s.encode_utf16()
            .map(|u| {
                if (b'A' as u16..=b'Z' as u16).contains(&u) {
                    u + 32
                } else {
                    u
                }
            })
            .collect()
    };
    let (ka, kb) = (lower(a), lower(b));
    match ka.cmp(&kb) {
        std::cmp::Ordering::Equal => exoj_core::canon::js_key_cmp(a, b),
        other => other,
    }
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(V::Null) => false,
        Some(V::Bool(b)) => *b,
        Some(V::Num(x)) => *x != 0.0 && !x.is_nan(),
        Some(V::Str(s)) => !s.is_empty(),
        Some(V::Arr(_)) | Some(V::Obj(_)) => true,
    }
}

/// JS String(v) for the primitives these files carry.
fn js_string(v: &Value) -> String {
    match v {
        V::Str(s) => s.clone(),
        V::Num(x) => exoj_core::js_number(*x),
        V::Bool(b) => b.to_string(),
        V::Null => "null".to_string(),
        V::Arr(_) | V::Obj(_) => exoj_core::value::stringify(v),
    }
}

/// JS String.prototype.trim() over the corpus's ASCII/unicode whitespace: the
/// data files contain ordinary spaces; we use the Rust whitespace predicate
/// (agreement verified by the byte-identical sweep golden).
fn js_trim(s: &str) -> &str {
    s.trim()
}

#[derive(Debug, Clone)]
pub struct WorkMeta {
    pub work: String,
    pub family: String,
    pub path: String,
    pub essence: String,
}

#[derive(Debug, Clone)]
pub struct Loaded {
    pub meta: WorkMeta,
    pub doc: Value,
}

pub fn load_corpus(data_dir: &Path) -> Result<Vec<WorkMeta>, String> {
    let text = fs::read_to_string(data_dir.join("corpus.json"))
        .map_err(|e| format!("corpus.json: {e}"))?;
    let corpus = exoj_core::parse(&text).map_err(|e| e.to_string())?;
    let works = corpus
        .get("works")
        .and_then(|w| w.as_arr())
        .ok_or("corpus.works")?
        .to_vec();
    Ok(works
        .iter()
        .map(|w| WorkMeta {
            work: w
                .get("work")
                .and_then(|x| x.as_str())
                .unwrap_or_default()
                .to_string(),
            family: w
                .get("family")
                .and_then(|x| x.as_str())
                .unwrap_or_default()
                .to_string(),
            path: w
                .get("path")
                .and_then(|x| x.as_str())
                .unwrap_or_default()
                .to_string(),
            essence: w
                .get("essence")
                .and_then(|x| x.as_str())
                .unwrap_or_default()
                .to_string(),
        })
        .collect())
}

pub fn load_parts(corpus: &[WorkMeta], data_dir: &Path) -> Result<Vec<Loaded>, String> {
    let mut out = Vec::new();
    for w in corpus {
        let f = data_dir
            .join("parts")
            .join(&w.family)
            .join(format!("{}.json", w.work));
        if !f.exists() {
            return Err(format!("missing decomposition: {}", f.display()));
        }
        let text = fs::read_to_string(&f).map_err(|e| e.to_string())?;
        let doc = exoj_core::parse(&text).map_err(|e| format!("{}: {e}", f.display()))?;
        out.push(Loaded {
            meta: w.clone(),
            doc,
        });
    }
    Ok(out)
}

#[derive(Default)]
pub struct SweepOpts<'a> {
    /// gate-map `date` (JS: new Date().toISOString() with ms stripped).
    pub date: &'a str,
    /// observer walls; None = deterministic shell (wall key omitted).
    pub walls: Option<&'a [(&'a str, u64)]>,
}

pub struct SweepOut {
    pub field: Field,
    pub gate_map: Value,
}

/// sweepDir — the jevs walk the layers. Pre-registered rules R1–R6.
pub fn sweep(parts_dir: &Path, opts: &SweepOpts) -> Result<SweepOut, String> {
    // partsDir may be the parts dir itself or its parent (corpus.json lives
    // in the parent) — mirror the JS split('/').pop() === 'parts' logic
    let parent = if parts_dir
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        == Some("parts".to_string())
    {
        parts_dir
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| parts_dir.to_path_buf())
    } else {
        parts_dir.to_path_buf()
    };
    let corpus = load_corpus(&parent)?;
    let mut loaded = load_parts(&corpus, &parent)?;
    loaded.sort_by(|a, b| {
        collate(&a.meta.family, &b.meta.family).then_with(|| collate(&a.meta.work, &b.meta.work))
    });

    let mut field = Field::new("atlas-gatesweep", 6, Policy::Ledger);
    let wall_for = |name: &str| -> Option<u64> {
        opts.walls
            .and_then(|ws| ws.iter().find(|(n, _)| *n == name).map(|(_, w)| *w))
    };
    field.attend("keeper", wall_for("keeper"));
    field.attend("jev-sweep", wall_for("jev-sweep"));
    let backend = "atlas-sweep";
    let mut gate_kind_hist: Vec<(String, i64)> = Vec::new();
    let mut layer_hist = [0i64; 5];
    let mut work_reports: Vec<Value> = Vec::new();
    let (mut tot_parts, mut tot_gated, mut tot_open, mut tot_soft, mut tot_hole) =
        (0i64, 0i64, 0i64, 0i64, 0i64);

    for (i, item) in loaded.iter().enumerate() {
        let w = &item.meta;
        let d = &item.doc;
        let q = (i as i64 % 7) as i32 - 3;
        let (mut v_open, mut v_soft, mut v_hole, mut v_seal) = (0i64, 0i64, 0i64, 0i64);
        let mut layer_seen = [false; 5];
        let parts: Vec<Value> = d
            .get("parts")
            .and_then(|p| p.as_arr())
            .map(<[exoj_core::Value]>::to_vec)
            .unwrap_or_default();
        tot_parts += parts.len() as i64;
        #[allow(clippy::needless_range_loop)] // layer_hist / layer_seen indexed by l
        for l in 0..5usize {
            let layer_parts: Vec<&Value> = parts
                .iter()
                .filter(|p| p.get("layer").and_then(|x| x.as_f64()) == Some(l as f64))
                .collect();
            if !layer_parts.is_empty() {
                layer_seen[l] = true;
            }
            for p in layer_parts {
                layer_hist[l] += 1;
                let kk = match p.get("gate_kind") {
                    Some(g) if truthy(Some(g)) => js_trim(&js_string(g)).to_string(),
                    _ => String::new(),
                };
                if !kk.is_empty() {
                    match gate_kind_hist.iter_mut().find(|(k, _)| *k == kk) {
                        Some(slot) => slot.1 += 1,
                        None => gate_kind_hist.push((kk.clone(), 1)),
                    }
                }
                let has_gate = match p.get("gate") {
                    Some(g) if truthy(Some(g)) => !js_trim(&js_string(g)).is_empty(),
                    _ => false,
                };
                if has_gate && !kk.is_empty() {
                    v_open += 1;
                    tot_gated += 1;
                    tot_open += 1;
                    let tag = format!(
                        "gate:{}",
                        p.get("part_id").map(js_string).unwrap_or_default()
                    );
                    field.jev_emit(
                        q,
                        l as i32 - 2,
                        0.75,
                        0.25,
                        0.50,
                        &exoj_core::field::EmitOpts {
                            tag: &tag,
                            program: None,
                            backend,
                            alpha: 0.4,
                        },
                    );
                    if kk == "seal" || kk == "conservation" {
                        v_seal += 1;
                        let tag = format!(
                            "seal:{}",
                            p.get("part_id").map(js_string).unwrap_or_default()
                        );
                        field.jev_emit(
                            q,
                            l as i32 - 2,
                            0.85,
                            0.15,
                            0.50,
                            &exoj_core::field::EmitOpts {
                                tag: &tag,
                                program: None,
                                backend,
                                alpha: 0.4,
                            },
                        );
                    }
                } else if has_gate {
                    v_soft += 1;
                    tot_gated += 1;
                    tot_soft += 1;
                    let tag = format!(
                        "soft:{}",
                        p.get("part_id").map(js_string).unwrap_or_default()
                    );
                    field.jev_emit(
                        q,
                        l as i32 - 2,
                        0.50,
                        0.50,
                        0.50,
                        &exoj_core::field::EmitOpts {
                            tag: &tag,
                            program: None,
                            backend,
                            alpha: 0.4,
                        },
                    );
                } else {
                    v_hole += 1;
                    tot_hole += 1;
                    field.observe(q, l as i32 - 2, 0.20);
                }
            }
        }
        let mut missing_layers: Vec<i64> = Vec::new();
        #[allow(clippy::needless_range_loop)]
        for l in 0..5usize {
            if !layer_seen[l] {
                missing_layers.push(l as i64);
                field.observe(q, l as i32 - 2, 0.20);
            }
        }
        if v_open + v_soft < 5 {
            let tag = format!("thin:{}", w.work);
            field.jev_emit(
                q,
                0,
                0.35,
                0.65,
                0.50,
                &exoj_core::field::EmitOpts {
                    tag: &tag,
                    program: None,
                    backend,
                    alpha: 0.4,
                },
            );
        }
        let s = field.sense();
        let failure_mode_parts = parts
            .iter()
            .filter(|p| truthy(p.get("failure_mode")))
            .count() as i64;
        let smoke = match d.get("smoke") {
            Some(sm) if truthy(Some(sm)) => sm
                .get("verdict")
                .cloned()
                .unwrap_or(V::Str("unknown".into())),
            _ => V::Str("unknown".into()),
        };
        work_reports.push(obj(vec![
            ("work", V::Str(w.work.clone())),
            ("family", V::Str(w.family.clone())),
            ("q", int(q as i64)),
            (
                "verdicts",
                obj(vec![
                    ("OPEN", int(v_open)),
                    ("SOFT", int(v_soft)),
                    ("HOLE", int(v_hole)),
                    ("seal_reinforce", int(v_seal)),
                ]),
            ),
            (
                "layer_coverage",
                V::Arr(
                    layer_seen
                        .iter()
                        .map(|b| int(if *b { 1 } else { 0 }))
                        .collect(),
                ),
            ),
            (
                "missing_layers",
                V::Arr(missing_layers.iter().map(|x| int(*x)).collect()),
            ),
            ("failure_mode_parts", int(failure_mode_parts)),
            ("smoke", smoke),
            (
                "sense_at_close",
                obj(vec![
                    (
                        "prob_open",
                        num(r4v(s
                            .get("prob_open")
                            .and_then(|x| x.as_f64())
                            .unwrap_or(0.0))),
                    ),
                    (
                        "zone",
                        num(r4v(s.get("zone").and_then(|x| x.as_f64()).unwrap_or(0.0))),
                    ),
                    ("active", s.get("active").cloned().unwrap_or(V::Null)),
                ]),
            ),
        ]));
    }

    let sense = field.sense();
    let verify = field.verify_chain();
    let gated_pct = js_round((100.0 * tot_gated as f64) / tot_parts as f64 * 10.0) / 10.0;
    let gate_map = obj(vec![
        ("format", V::Str("atlas-gatesweep-v1".into())),
        ("date", V::Str(opts.date.to_string())),
        (
            "rules_pre_registered",
            Value::Obj(
                RULES
                    .iter()
                    .map(|(k, v)| ((*k).to_string(), V::Str((*v).to_string())))
                    .collect(),
            ),
        ),
        (
            "field",
            obj(vec![
                ("name", V::Str("atlas-gatesweep".into())),
                ("policy", V::Str("ledger".into())),
                ("radius", int(6)),
                ("genesis", V::Str(EXOJ_GENESIS.to_string())),
            ]),
        ),
        (
            "totals",
            obj(vec![
                ("works", int(loaded.len() as i64)),
                ("parts", int(tot_parts)),
                ("gated", int(tot_gated)),
                ("OPEN", int(tot_open)),
                ("SOFT", int(tot_soft)),
                ("HOLE", int(tot_hole)),
                ("gated_pct", num(gated_pct)),
                (
                    "gate_kind_histogram",
                    Value::Obj(
                        gate_kind_hist
                            .iter()
                            .map(|(k, c)| (k.clone(), int(*c)))
                            .collect(),
                    ),
                ),
                (
                    "layer_histogram",
                    V::Arr(layer_hist.iter().map(|c| int(*c)).collect()),
                ),
                (
                    "deformations",
                    sense.get("deformations").cloned().unwrap_or(V::Null),
                ),
                (
                    "observations",
                    sense.get("observations").cloned().unwrap_or(V::Null),
                ),
                (
                    "prob_open",
                    num(r4v(sense
                        .get("prob_open")
                        .and_then(|x| x.as_f64())
                        .unwrap_or(0.0))),
                ),
                (
                    "zone",
                    num(r4v(sense
                        .get("zone")
                        .and_then(|x| x.as_f64())
                        .unwrap_or(0.0))),
                ),
                ("chain_tip", V::Str(field.chain_tip().to_string())),
                (
                    "chain_verify",
                    obj(vec![
                        ("ok", V::Bool(verify.ok)),
                        ("links", int(verify.links)),
                        ("tip", V::Str(verify.tip.clone())),
                    ]),
                ),
            ]),
        ),
        ("works", V::Arr(work_reports)),
    ]);
    Ok(SweepOut { field, gate_map })
}

fn r4v(x: f64) -> f64 {
    js_round(x * 1e4) / 1e4
}

/// Write the sweep artifacts like JS `sweepDir` (sweep_field.json +
/// gate-map.json). Deterministic given (data dir, date, walls).
pub fn sweep_write(parts_dir: &Path, out_dir: &Path, opts: &SweepOpts) -> Result<SweepOut, String> {
    let out = sweep(parts_dir, opts)?;
    fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    fs::write(
        out_dir.join("sweep_field.json"),
        out.field.save_json(match opts.walls {
            Some(_) => WallPolicy::AsStored,
            None => WallPolicy::Deterministic,
        }),
    )
    .map_err(|e| e.to_string())?;
    fs::write(
        out_dir.join("gate-map.json"),
        exoj_core::value::stringify_pretty(&out.gate_map) + "\n",
    )
    .map_err(|e| e.to_string())?;
    Ok(out)
}

// ---------------------------------------------------------------- csv emit

fn csv_escape(v: &Value) -> String {
    let s = match v {
        V::Null => String::new(),
        other => js_string(other),
    };
    if s.contains('"') || s.contains(',') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s
    }
}

fn write_csv(
    out_dir: &Path,
    name: &str,
    headers: &[&str],
    rows: &[Vec<Value>],
) -> Result<(usize, Vec<u8>), String> {
    let mut body = headers.join(",");
    for r in rows {
        body.push('\n');
        let cells: Vec<String> = r.iter().map(csv_escape).collect();
        body.push_str(&cells.join(","));
    }
    body.push('\n');
    if out_dir != Path::new("-") {
        fs::create_dir_all(out_dir).map_err(|e: std::io::Error| e.to_string())?;
        fs::write(out_dir.join(name), body.as_bytes()).map_err(|e| e.to_string())?;
    }
    Ok((rows.len(), body.into_bytes()))
}

fn joined(arr: Option<&Value>, sep: &str) -> String {
    match arr {
        Some(V::Arr(items)) => items
            .iter()
            .map(js_string)
            .collect::<Vec<String>>()
            .join(sep),
        _ => String::new(),
    }
}

fn opt_str(v: Option<&Value>) -> String {
    match v {
        None | Some(V::Null) => String::new(),
        Some(x) => js_string(x),
    }
}

/// emitCsv — corpus-file order (NOT the sweep order): corpus/parts/gates/ideas/cells.
pub fn emit_csv(data_dir: &Path, out_dir: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    let corpus = load_corpus(data_dir)?;
    let loaded = load_parts(&corpus, data_dir)?;
    let mut files = Vec::new();
    let mut rows: Vec<Vec<Value>> = Vec::new();
    for w in &corpus {
        rows.push(vec![
            V::Str(w.work.clone()),
            V::Str(w.family.clone()),
            V::Str(w.path.clone()),
            V::Str(w.essence.clone()),
        ]);
    }
    files.push((
        "corpus.csv".to_string(),
        write_csv(
            out_dir,
            "corpus.csv",
            &["work", "family", "path", "essence"],
            &rows,
        )?
        .1,
    ));
    let mut rows = Vec::new();
    for it in &loaded {
        let parts = it
            .doc
            .get("parts")
            .and_then(|p| p.as_arr())
            .map(<[exoj_core::Value]>::to_vec)
            .unwrap_or_default();
        for p in parts {
            let layer_name = match p.get("layer").and_then(|x| x.as_f64()) {
                Some(l) => match LAYER_NAMES.iter().find(|(k, _)| *k as f64 == l) {
                    Some((_, name)) => V::Str((*name).to_string()),
                    None => V::Num(l),
                },
                None => V::Str(opt_str(p.get("layer"))),
            };
            rows.push(vec![
                V::Str(it.meta.work.clone()),
                V::Str(it.meta.family.clone()),
                V::Str(opt_str(p.get("part_id"))),
                p.get("layer").cloned().unwrap_or(V::Null),
                layer_name,
                V::Str(opt_str(p.get("name"))),
                V::Str(opt_str(p.get("essence"))),
                V::Str(joined(p.get("inputs"), "; ")),
                V::Str(joined(p.get("outputs"), "; ")),
                V::Str(opt_str(p.get("gate"))),
                V::Str(opt_str(p.get("gate_kind"))),
                V::Str(opt_str(p.get("failure_mode"))),
                V::Str(if truthy(p.get("elementary")) {
                    "yes".into()
                } else {
                    "no".into()
                }),
                V::Str(opt_str(p.get("evidence"))),
            ]);
        }
    }
    files.push((
        "parts.csv".to_string(),
        write_csv(
            out_dir,
            "parts.csv",
            &[
                "work",
                "family",
                "part_id",
                "layer",
                "layer_name",
                "name",
                "essence",
                "inputs",
                "outputs",
                "gate",
                "gate_kind",
                "failure_mode",
                "elementary",
                "evidence",
            ],
            &rows,
        )?
        .1,
    ));
    let mut rows = Vec::new();
    for it in &loaded {
        let parts = it
            .doc
            .get("parts")
            .and_then(|p| p.as_arr())
            .map(<[exoj_core::Value]>::to_vec)
            .unwrap_or_default();
        for p in parts.iter().filter(|p| match p.get("gate") {
            Some(g) if truthy(Some(g)) => !js_trim(&js_string(g)).is_empty(),
            _ => false,
        }) {
            rows.push(vec![
                V::Str(it.meta.work.clone()),
                V::Str(opt_str(p.get("part_id"))),
                p.get("layer").cloned().unwrap_or(V::Null),
                V::Str(opt_str(p.get("gate_kind"))),
                V::Str(opt_str(p.get("gate"))),
            ]);
        }
    }
    files.push((
        "gates.csv".to_string(),
        write_csv(
            out_dir,
            "gates.csv",
            &["work", "part_id", "layer", "gate_kind", "gate"],
            &rows,
        )?
        .1,
    ));
    let mut rows = Vec::new();
    for it in &loaded {
        let ideas = it
            .doc
            .get("ideas")
            .and_then(|p| p.as_arr())
            .map(<[exoj_core::Value]>::to_vec)
            .unwrap_or_default();
        for i in ideas {
            rows.push(vec![
                V::Str(it.meta.work.clone()),
                V::Str(opt_str(i.get("id"))),
                V::Str(opt_str(i.get("name"))),
                V::Str(opt_str(i.get("statement"))),
                V::Str(joined(i.get("parts"), "; ")),
            ]);
        }
    }
    files.push((
        "ideas.csv".to_string(),
        write_csv(
            out_dir,
            "ideas.csv",
            &["work", "idea_id", "name", "statement", "parts"],
            &rows,
        )?
        .1,
    ));
    let mut rows = Vec::new();
    for it in &loaded {
        let cells = it
            .doc
            .get("sheet")
            .and_then(|s| s.get("cells"))
            .and_then(|c| c.as_arr())
            .map(<[exoj_core::Value]>::to_vec)
            .unwrap_or_default();
        for c in cells {
            rows.push(vec![
                V::Str(it.meta.work.clone()),
                V::Str(opt_str(c.get("id"))),
                V::Str(opt_str(c.get("kind"))),
                V::Str(opt_str(c.get("expr"))),
                V::Str(joined(c.get("deps"), "; ")),
                V::Str(opt_str(c.get("maps_to_part"))),
            ]);
        }
    }
    files.push((
        "cells.csv".to_string(),
        write_csv(
            out_dir,
            "cells.csv",
            &["work", "cell_id", "kind", "expr", "deps", "maps_to_part"],
            &rows,
        )?
        .1,
    ));
    Ok(files)
}

// ---------------------------------------------------------------- verify kit

#[derive(Debug)]
pub struct KitCheck {
    pub name: &'static str,
    pub pass: bool,
    pub detail: String,
}

/// verifyKit — re-verify the artifact of record committed in the repo.
pub fn verify_kit(data_dir: &Path) -> Vec<KitCheck> {
    let mut results: Vec<KitCheck> = Vec::new();
    let mut ok = |name: &'static str, pass: bool, detail: String| {
        results.push(KitCheck { name, pass, detail });
    };
    let corpus = match load_corpus(data_dir) {
        Ok(c) => c,
        Err(e) => {
            ok("corpus", false, e);
            return results;
        }
    };
    let fams: Vec<String> = {
        let text = fs::read_to_string(data_dir.join("corpus.json")).unwrap_or_default();
        match exoj_core::parse(&text) {
            Ok(cv) => cv
                .get("families")
                .and_then(|f| f.as_obj())
                .map(|o| o.iter().map(|(k, _)| k.clone()).collect())
                .unwrap_or_default(),
            Err(_) => Vec::new(),
        }
    };
    ok(
        "corpus",
        corpus.len() == 29,
        format!("{} works, {} families", corpus.len(), fams.len()),
    );
    let loaded = match load_parts(&corpus, data_dir) {
        Ok(l) => l,
        Err(e) => {
            ok("decompositions", false, e);
            return results;
        }
    };
    let (mut parts_n, mut gated, mut ideas, mut cells, mut bad_refs) =
        (0i64, 0i64, 0i64, 0i64, 0i64);
    for it in &loaded {
        let d = &it.doc;
        let ps: Vec<Value> = d
            .get("parts")
            .and_then(|p| p.as_arr())
            .map(<[exoj_core::Value]>::to_vec)
            .unwrap_or_default();
        parts_n += ps.len() as i64;
        ideas += d
            .get("ideas")
            .and_then(|p| p.as_arr())
            .map(|a| a.len())
            .unwrap_or(0) as i64;
        let sheet_cells: Vec<Value> = d
            .get("sheet")
            .and_then(|s| s.get("cells"))
            .and_then(|c| c.as_arr())
            .map(<[exoj_core::Value]>::to_vec)
            .unwrap_or_default();
        cells += sheet_cells.len() as i64;
        let ids: Vec<String> = ps
            .iter()
            .filter_map(|p| {
                p.get("part_id")
                    .and_then(|x| x.as_str())
                    .map(str::to_string)
            })
            .collect();
        for p in &ps {
            if match p.get("gate") {
                Some(g) if truthy(Some(g)) => !js_trim(&js_string(g)).is_empty(),
                _ => false,
            } {
                gated += 1;
            }
        }
        let idea_rows: Vec<Value> = d
            .get("ideas")
            .and_then(|p| p.as_arr())
            .map(<[exoj_core::Value]>::to_vec)
            .unwrap_or_default();
        for i in &idea_rows {
            if let Some(V::Arr(items)) = i.get("parts") {
                for pid in items {
                    if !ids.contains(&js_string(pid)) {
                        bad_refs += 1;
                    }
                }
            }
        }
        for c in &sheet_cells {
            if let Some(mp) = c.get("maps_to_part") {
                if truthy(Some(mp)) && !ids.contains(&js_string(mp)) {
                    bad_refs += 1;
                }
            }
        }
    }
    ok(
        "decompositions",
        loaded.len() == 29,
        format!("{parts_n} parts, {ideas} ideas, {cells} cells"),
    );
    ok(
        "referential integrity",
        bad_refs == 0,
        format!("{bad_refs} broken refs"),
    );
    if let (Ok(text), Ok(art_text)) = (
        fs::read_to_string(data_dir.join("gate-map.json")),
        exoj_core::parse(&fs::read_to_string(data_dir.join("gate-map.json")).unwrap_or_default()),
    ) {
        let _ = text;
        let aor_parts = art_text
            .get("totals")
            .and_then(|t| t.get("parts"))
            .and_then(|x| x.as_i64())
            .unwrap_or(-1);
        let aor_gated = art_text
            .get("totals")
            .and_then(|t| t.get("gated"))
            .and_then(|x| x.as_i64())
            .unwrap_or(-1);
        ok(
            "artifact-of-record totals",
            aor_parts == parts_n && aor_gated == gated,
            format!("aor parts={aor_parts} gated={aor_gated} vs recomputed {parts_n}/{gated}"),
        );
    } else {
        ok(
            "artifact-of-record totals",
            false,
            "gate-map.json unreadable".into(),
        );
    }
    if let Ok(shell_text) = fs::read_to_string(data_dir.join("sweep_field.json")) {
        match exoj_core::parse(&shell_text) {
            Ok(shell) => match Field::load_shell(&shell) {
                Ok(field) => {
                    let v = field.verify_chain();
                    ok(
                        "sweep field chain",
                        v.ok,
                        format!(
                            "links={} tip={}…",
                            v.links,
                            v.tip.chars().take(16).collect::<String>()
                        ),
                    );
                }
                Err(e) => ok("sweep field chain", false, e),
            },
            Err(e) => ok("sweep field chain", false, e.to_string()),
        }
    } else {
        ok(
            "sweep field chain",
            false,
            "sweep_field.json missing".into(),
        );
    }
    let rec_dir = data_dir.join("receipts");
    let mut rec_rows = 0i64;
    let mut rec_parse = true;
    let mut files = 0i64;
    if let Ok(entries) = fs::read_dir(&rec_dir) {
        let mut names: Vec<String> = entries
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        files = names.len() as i64;
        for f in names {
            if let Ok(text) = fs::read_to_string(rec_dir.join(&f)) {
                for line in text.split('\n') {
                    if line.trim().is_empty() {
                        continue;
                    }
                    match exoj_core::parse(line) {
                        Ok(_) => rec_rows += 1,
                        Err(_) => rec_parse = false,
                    }
                }
            }
        }
    }
    ok(
        "receipt ledgers parse",
        rec_parse,
        format!("{rec_rows} rows across {files} files"),
    );
    results
}

pub fn protocol_text() -> &'static str {
    PROTOCOL
}
