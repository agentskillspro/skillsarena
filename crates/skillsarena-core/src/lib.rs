//! # skillsarena-core
//!
//! The engine behind skillsarena: the `CHALLENGE.md` format, the graders that
//! check what a skill produced, scoring, Elo ratings, the adaptive coach and
//! skill bundles. No network and no async runtime, so the CLI, the server and
//! tests all share exactly the same rules.
//!
//! ```no_run
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let pack = skillsarena_core::challenge::load_pack_dir("acme", "packs/acme".as_ref())?;
//! for c in &pack.challenges {
//!     let report = skillsarena_core::challenge::validate(c);
//!     println!("{}: {} problem(s)", c.global_id(), report.errors.len());
//! }
//! # Ok(())
//! # }
//! ```

#![forbid(unsafe_code)]

pub mod adaptive;
pub mod bundle;
pub mod challenge;
pub mod elo;
pub mod grader;
pub mod name;
pub mod scoring;
pub mod skill;

pub use challenge::{Challenge, ChallengeSpec, Pack};
pub use grader::{Artifacts, GraderOutcome, GraderStatus};
pub use scoring::{RunOutcome, RunStatus, ScoreBreakdown};
pub use skill::SkillCheck;

/// Hex SHA-256 of some bytes; used for bundle and challenge content hashes.
pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(bytes))
}
