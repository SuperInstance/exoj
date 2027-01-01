// gan — wave-69 unit table GAN, mirroring the JS module names (SPEC §2–§5).
// Zero Math.random anywhere: every "entropy" is content-derived (fnv1a32) or
// sha256-addressed (die / generator frac / fragment ids).

pub mod constants;
pub mod demo;
pub mod die;
pub mod envelope;
pub mod generator;
pub mod scars;
pub mod unit_table;
pub mod validator;
