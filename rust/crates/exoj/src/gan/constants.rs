// gan/constants.mjs — pre-registered constants (SPEC §1). NOT knobs.

/// quilt-murmur e40_summary.json `a2 = 0.798023` — I2 semantic-deviation boundary.
pub const MOTH_PROXIMITY: f64 = 0.798;
/// quilt-murmur e40_summary.json `min = -0.493824` / `rho = 0.495421` — per-step
/// amplitude budget; per-component |delta| clamp is MOTH_AMPLITUDE * 0.1.
pub const MOTH_AMPLITUDE: f64 = 0.49;
/// Directive: sensor lag above 3 ms trips the die.
pub const SENSOR_LAG_MS: f64 = 3.0;
/// Directive: 12 consecutive unchanged stepHashes is a deadlock -> die fires.
pub const DEADLOCK_STEPS: i64 = 12;

/// The generator's per-component budget (JS `const AMP = MOTH_AMPLITUDE * 0.1`).
/// Computed exactly like the JS source (f64 multiply), not a literal.
pub fn amp() -> f64 {
    MOTH_AMPLITUDE * 0.1
}
