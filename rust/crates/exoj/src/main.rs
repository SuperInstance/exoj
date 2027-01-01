// exoj — CLI mirroring the JS executables: atlas kit (verify/sweep/csv/
// protocol), gan demo, spec gate, and the Thor bench harness.
//   (JS root smoke.mjs is a 3-check historical stub; it stays JS-only.)

use exoj::atlas;
use exoj::gan;
use exoj::spec::{self, SpecGate};
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    // crates/exoj/src/main.rs -> repo root is 4 levels up from this file;
    // at runtime prefer the CWD when it already looks like the repo root.
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    if cwd.join("core.mjs").exists() {
        return cwd;
    }
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("..")
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(|s| s.as_str()).unwrap_or("");
    let root = repo_root();
    let data = root.join("atlas-data");
    match cmd {
        "atlas-verify" => {
            let results = atlas::verify_kit(&data);
            let mut failed = false;
            for r in &results {
                println!(
                    "{} {}{}",
                    if r.pass { "PASS" } else { "FAIL" },
                    r.name,
                    if r.detail.is_empty() {
                        String::new()
                    } else {
                        format!(" — {}", r.detail)
                    }
                );
                failed |= !r.pass;
            }
            std::process::exit(if failed { 1 } else { 0 });
        }
        "atlas-sweep" => {
            let parts_dir = args
                .get(1)
                .map(PathBuf::from)
                .unwrap_or_else(|| data.join("parts"));
            let out_dir = args
                .get(2)
                .map(PathBuf::from)
                .unwrap_or_else(|| root.join("atlas-out-rs").join("sweep"));
            // date injection: CLI default uses a fixed label (no wall clock in
            // sealed material by policy; pass EXOJ_SWEEP_DATE to reproduce a
            // specific artifact)
            let date = std::env::var("EXOJ_SWEEP_DATE")
                .unwrap_or_else(|_| "1970-01-01T00:00:00Z".to_string());
            let walls = [
                ("keeper", 1791097167600u64),
                ("jev-sweep", 1791097167601u64),
            ];
            let opts = atlas::SweepOpts {
                date: &date,
                walls: Some(&walls[..]),
            };
            match atlas::sweep_write(&parts_dir, &out_dir, &opts) {
                Ok(out) => {
                    let verify = out.field.verify_chain();
                    let t = out.gate_map;
                    let totals = t.get("totals").cloned().unwrap_or(exoj_core::Value::Null);
                    println!(
                        "sweep: works={} parts={} gated={} ({}%) holes={} chain={}(links={}) tip={}…",
                        totals.get("works").and_then(|x| x.as_i64()).unwrap_or(0),
                        totals.get("parts").and_then(|x| x.as_i64()).unwrap_or(0),
                        totals.get("gated").and_then(|x| x.as_i64()).unwrap_or(0),
                        exoj_core::js_number(totals.get("gated_pct").and_then(|x| x.as_f64()).unwrap_or(0.0)),
                        totals.get("HOLE").and_then(|x| x.as_i64()).unwrap_or(0),
                        verify.ok,
                        verify.links,
                        &out.field.chain_tip()[..16]
                    );
                    println!("wrote {}/gate-map.json", out_dir.display());
                }
                Err(e) => {
                    eprintln!("sweep failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        "atlas-csv" => {
            let out_dir = args
                .get(1)
                .map(PathBuf::from)
                .unwrap_or_else(|| root.join("atlas-out-rs").join("csv"));
            match atlas::emit_csv(&data, &out_dir) {
                Ok(files) => {
                    for (name, bytes) in &files {
                        println!("wrote {}/{name} ({} bytes)", out_dir.display(), bytes.len());
                    }
                }
                Err(e) => {
                    eprintln!("csv failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        "atlas-protocol" => println!("{}", atlas::protocol_text()),
        "gan-demo" => {
            let spec_sha = std::fs::read_to_string(root.join("spec").join("spec_sha.json"))
                .ok()
                .and_then(|t| exoj_core::parse(&t).ok())
                .and_then(|v| {
                    v.get("spec_sha")
                        .and_then(|x| x.as_str())
                        .map(str::to_string)
                })
                .expect("spec_sha.json");
            let out = gan::demo::run_demo(&spec_sha);
            let text = exoj_core::value::stringify_pretty(&out.receipt) + "\n";
            let path = args
                .get(1)
                .map(PathBuf::from)
                .unwrap_or_else(|| root.join("atlas-out-rs").join("w69_bridge3_demo.json"));
            std::fs::create_dir_all(path.parent().unwrap()).ok();
            std::fs::write(&path, text).ok();
            println!("spec_sha      {spec_sha}");
            println!(
                "final table   {}…",
                out.receipt
                    .get("final_table_hash")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .chars()
                    .take(16)
                    .collect::<String>()
            );
            println!("receipt       {}", path.display());
        }
        "spec-gate" => match spec::gate(&root) {
            SpecGate::Ok(sha) => println!("SPEC_GATE OK {}…", &sha[..16]),
            other => {
                eprintln!("SPEC_GATE: {other:?}");
                std::process::exit(1);
            }
        },
        "bench" => {
            exoj::bench::run(&args);
        }
        _ => {
            println!("usage: exoj atlas-verify | atlas-sweep [partsDir] [outDir] | atlas-csv [outDir] | atlas-protocol | gan-demo [out.json] | spec-gate | bench");
            std::process::exit(if cmd.is_empty() { 0 } else { 1 });
        }
    }
}
