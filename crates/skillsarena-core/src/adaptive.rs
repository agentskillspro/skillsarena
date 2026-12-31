//! The adaptive coach: which challenge should this player practise next?
//!
//! Each competency is a Beta(α, β) belief about the player's mastery
//! (α = passes + 1, β = misses + 1). Thompson sampling draws a plausible
//! mastery for each candidate challenge's competencies and prefers challenges
//! near the edge of the player's ability (about 60% mastery), with a bonus for
//! competencies we know little about.

use rand::RngExt;
use serde::{Deserialize, Serialize};

/// A player's belief state for one competency.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CompetencyState {
    pub competency: String,
    pub alpha: f64,
    pub beta: f64,
    pub attempts: i64,
}

impl CompetencyState {
    pub fn new(competency: &str) -> Self {
        Self {
            competency: competency.into(),
            alpha: 1.0,
            beta: 1.0,
            attempts: 0,
        }
    }

    /// Expected mastery, 0–1.
    pub fn mastery(&self) -> f64 {
        self.alpha / (self.alpha + self.beta)
    }

    /// How sure we are, 0–1; grows with attempts.
    pub fn confidence(&self) -> f64 {
        let n = self.alpha + self.beta - 2.0;
        1.0 - 1.0 / (1.0 + n / 10.0)
    }

    /// Variance of the Beta distribution.
    pub fn uncertainty(&self) -> f64 {
        let (a, b) = (self.alpha, self.beta);
        (a * b) / ((a + b).powi(2) * (a + b + 1.0))
    }

    /// Record a result. `credit` is 0–1 (a run's correctness), so partial
    /// solutions count partially.
    pub fn update(&mut self, credit: f64) {
        let c = credit.clamp(0.0, 1.0);
        self.alpha += c;
        self.beta += 1.0 - c;
        self.attempts += 1;
    }

    pub fn sample<R: RngExt>(&self, rng: &mut R) -> f64 {
        sample_beta(rng, self.alpha, self.beta)
    }
}

fn sample_beta<R: RngExt>(rng: &mut R, alpha: f64, beta: f64) -> f64 {
    let x = sample_gamma(rng, alpha);
    let y = sample_gamma(rng, beta);
    if x + y == 0.0 { 0.5 } else { x / (x + y) }
}

/// Marsaglia–Tsang.
fn sample_gamma<R: RngExt>(rng: &mut R, shape: f64) -> f64 {
    if shape < 1.0 {
        let u: f64 = rng.random();
        return sample_gamma(rng, shape + 1.0) * u.powf(1.0 / shape);
    }
    let d = shape - 1.0 / 3.0;
    let c = 1.0 / (9.0 * d).sqrt();
    loop {
        let x: f64 = rng.sample(rand_distr::StandardNormal);
        let v = (1.0 + c * x).powi(3);
        if v <= 0.0 {
            continue;
        }
        let u: f64 = rng.random();
        let x2 = x * x;
        if u < 1.0 - 0.0331 * x2 * x2 || u.ln() < 0.5 * x2 + d * (1.0 - v + v.ln()) {
            return d * v;
        }
    }
}

/// What the coach needs to know about a candidate challenge.
#[derive(Debug, Clone)]
pub struct Candidate {
    pub id: String,
    pub competencies: Vec<String>,
    /// 1–5.
    pub difficulty: u8,
}

/// Pick the next challenge. `recent` ids are skipped (unless that leaves nothing).
pub fn next_challenge<'a, R: RngExt>(
    rng: &mut R,
    states: &[CompetencyState],
    candidates: &'a [Candidate],
    recent: &[String],
) -> Option<&'a Candidate> {
    let fresh: Vec<&Candidate> = candidates
        .iter()
        .filter(|c| !recent.contains(&c.id))
        .collect();
    let pool: Vec<&Candidate> = if fresh.is_empty() {
        candidates.iter().collect()
    } else {
        fresh
    };
    let default = CompetencyState::new("");
    let overall = if states.is_empty() {
        0.5
    } else {
        states.iter().map(|s| s.mastery()).sum::<f64>() / states.len() as f64
    };
    // Map mastery onto the 1–5 difficulty scale the player should be at.
    let target_difficulty = 1.0 + 4.0 * overall;

    pool.into_iter()
        .map(|c| {
            let comps: Vec<&CompetencyState> = c
                .competencies
                .iter()
                .map(|t| {
                    states
                        .iter()
                        .find(|s| &s.competency == t)
                        .unwrap_or(&default)
                })
                .collect();
            let comps = if comps.is_empty() {
                vec![&default]
            } else {
                comps
            };
            let sampled = comps.iter().map(|s| s.sample(rng)).sum::<f64>() / comps.len() as f64;
            let learning = 1.0 - (sampled - 0.6).abs();
            let explore =
                comps.iter().map(|s| s.uncertainty()).sum::<f64>() / comps.len() as f64 * 0.5;
            let fit = 1.0 - ((c.difficulty as f64 - target_difficulty).abs() / 4.0) * 0.3;
            (learning + explore + fit, c)
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, c)| c)
}

/// XP for a coach attempt: base scaled by correctness, minus 25% per hint
/// (never below a quarter), and a little for trying.
pub fn xp(correctness: f64, hints_used: u32, base: u32) -> u32 {
    if correctness <= 0.0 {
        return 5;
    }
    let hint_mult = (1.0 - 0.25 * hints_used as f64).max(0.25);
    ((base as f64) * correctness.clamp(0.0, 1.0) * hint_mult)
        .round()
        .max(5.0) as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    #[test]
    fn updates_move_mastery() {
        let mut s = CompetencyState::new("output-format");
        assert!((s.mastery() - 0.5).abs() < 1e-9);
        s.update(1.0);
        s.update(1.0);
        assert!(s.mastery() > 0.7);
        s.update(0.0);
        assert_eq!(s.attempts, 3);
        assert!(s.confidence() > 0.0);
    }

    #[test]
    fn samples_stay_in_range() {
        let mut rng = StdRng::seed_from_u64(7);
        let s = CompetencyState {
            competency: "x".into(),
            alpha: 0.5,
            beta: 3.0,
            attempts: 0,
        };
        for _ in 0..200 {
            let v = s.sample(&mut rng);
            assert!((0.0..=1.0).contains(&v));
        }
    }

    #[test]
    fn prefers_fresh_challenges() {
        let mut rng = StdRng::seed_from_u64(1);
        let cands = vec![
            Candidate {
                id: "a".into(),
                competencies: vec!["x".into()],
                difficulty: 3,
            },
            Candidate {
                id: "b".into(),
                competencies: vec!["x".into()],
                difficulty: 3,
            },
        ];
        for _ in 0..20 {
            assert_eq!(
                next_challenge(&mut rng, &[], &cands, &["a".into()])
                    .unwrap()
                    .id,
                "b"
            );
        }
        assert!(next_challenge(&mut rng, &[], &cands, &["a".into(), "b".into()]).is_some());
    }

    #[test]
    fn xp_scales() {
        assert_eq!(xp(0.0, 0, 100), 5);
        assert_eq!(xp(1.0, 0, 100), 100);
        assert_eq!(xp(1.0, 2, 100), 50);
        assert_eq!(xp(1.0, 9, 100), 25);
    }
}
