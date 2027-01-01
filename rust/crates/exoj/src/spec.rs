// tools/spec_gate.mjs port — fail-closed SPEC seal: the live sha256 of
// spec/SPEC.md must equal spec/spec_sha.json under dialect spec-sha-v1.

use exoj_core::sha256_hex;
use std::fs;

#[derive(Debug, PartialEq, Eq)]
pub enum SpecGate {
    /// gate open: (recorded sha, live sha)
    Ok(String),
    MissingSpec,
    MissingSha,
    MalformedSha,
    BadDialect(String),
    Tampered {
        recorded: String,
        live: String,
    },
}

pub fn gate(root: &std::path::Path) -> SpecGate {
    let spec_path = root.join("spec").join("SPEC.md");
    let sha_path = root.join("spec").join("spec_sha.json");
    if !spec_path.exists() {
        return SpecGate::MissingSpec;
    }
    if !sha_path.exists() {
        return SpecGate::MissingSha;
    }
    let seal_text = match fs::read_to_string(&sha_path) {
        Ok(t) => t,
        Err(_) => return SpecGate::MalformedSha,
    };
    let seal = match exoj_core::value::parse(&seal_text) {
        Ok(v) => v,
        Err(_) => return SpecGate::MalformedSha,
    };
    let dialect = seal.get("dialect").and_then(|x| x.as_str()).unwrap_or("");
    if dialect != "spec-sha-v1" {
        return SpecGate::BadDialect(dialect.to_string());
    }
    let bytes = match fs::read(&spec_path) {
        Ok(b) => b,
        Err(_) => return SpecGate::MissingSpec,
    };
    let live = sha256_hex(&bytes);
    let recorded = seal
        .get("spec_sha")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    if recorded != live {
        return SpecGate::Tampered { recorded, live };
    }
    SpecGate::Ok(recorded)
}
