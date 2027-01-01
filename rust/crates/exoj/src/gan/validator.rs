// gan/validator.mjs — Cell 02 (SPEC §3, §4): re-derives every metric and
// answers ONLY in the verdict vocabulary with named fail-closed codes.
// I4: any code => INDETERMINATE + compileRefused; enforce() appends one sticky
// scar per code (refusal counted and chained, never silent).

use super::constants::{MOTH_AMPLITUDE, MOTH_PROXIMITY};
use super::scars::StickyScarRegistry;
use super::unit_table::UnitTable;

pub const MASS_CREATED_TOLERANCE: f64 = 1.0001;

fn is_hex64(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_hexdigit() && !(b.is_ascii_uppercase()))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verdict {
    pub verdict: &'static str,
    pub codes: Vec<&'static str>,
    pub compile_refused: bool,
}

pub struct Ctx<'a> {
    pub die_driven: bool,
    pub spec_sha: &'a str,
}

pub fn validate(
    prev: &UnitTable,
    next: &UnitTable,
    ctx: &Ctx,
    scars: Option<&StickyScarRegistry>,
) -> Verdict {
    // (a) the spec gate comes first and short-circuits: fail-closed
    if !is_hex64(ctx.spec_sha) {
        return Verdict {
            verdict: "INDETERMINATE",
            codes: vec!["E_SXC_SPEC"],
            compile_refused: true,
        };
    }
    let mut codes: Vec<&'static str> = Vec::new();

    // (b) SPEC I1 conservation
    let masses_positive = next.rows.iter().all(|r| r.mass > 0.0);
    if !masses_positive || next.total_mass() > prev.total_mass() * MASS_CREATED_TOLERANCE {
        codes.push("E_CONSERVATION");
    }

    // (c) SPEC I2 boundary (die-driven crossings must be scarred)
    if prev.proximity(next) < MOTH_PROXIMITY {
        let mut scarred = false;
        if ctx.die_driven {
            if let Some(reg) = scars {
                let h = next.hash();
                scarred = reg
                    .rows()
                    .iter()
                    .any(|r| r.get("atTableHash").and_then(|x| x.as_str()) == Some(h.as_str()));
            }
        }
        if !scarred {
            codes.push("E_BOUNDARY");
        }
    }

    // (d) SPEC I3 non-homogeneity (no die exemption)
    if next.dispersion() < prev.dispersion() - MOTH_AMPLITUDE {
        codes.push("E_HOMOGENISED");
    }

    if codes.is_empty() {
        Verdict {
            verdict: "COMPILED",
            codes: vec![],
            compile_refused: false,
        }
    } else {
        Verdict {
            verdict: "INDETERMINATE",
            codes,
            compile_refused: true,
        }
    }
}

/// validate + scar: one sticky scar per code, keyed to the refused hash.
pub fn enforce(
    prev: &UnitTable,
    next: &UnitTable,
    ctx: &Ctx,
    scars: &mut StickyScarRegistry,
) -> Verdict {
    let verdict = validate(prev, next, ctx, Some(&*scars));
    if verdict.compile_refused {
        let h = next.hash();
        for code in verdict.codes.iter() {
            scars.scar(
                code,
                &format!("validator refused compilation ({code})"),
                &h,
                None,
            );
        }
    }
    verdict
}
