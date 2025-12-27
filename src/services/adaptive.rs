/// Adaptive learning service using Bayesian skill tracking and Thompson Sampling
///
/// Each skill is modeled as a Beta distribution:
/// - alpha = successes + 1 (prior of 1)
/// - beta = failures + 1 (prior of 1)
///
/// The mean of Beta(alpha, beta) represents the mastery probability.
/// Thompson Sampling is used to balance exploration (uncertain skills) vs exploitation (weak skills).

use rand::Rng;

/// Represents a player's skill state using Beta distribution parameters
#[derive(Debug, Clone)]
pub struct SkillState {
    pub skill_tag: String,
    pub alpha: f64,  // Successes + 1
    pub beta: f64,   // Failures + 1
    pub attempts: i32,
}

impl SkillState {
    pub fn new(skill_tag: &str) -> Self {
        Self {
            skill_tag: skill_tag.to_string(),
            alpha: 1.0,  // Prior: assume 50% mastery initially
            beta: 1.0,
            attempts: 0,
        }
    }

    /// Calculate the mean mastery score (0.0 to 1.0)
    /// This is the expected probability of success
    pub fn mastery_score(&self) -> f64 {
        self.alpha / (self.alpha + self.beta)
    }

    /// Calculate confidence in the mastery estimate
    /// Higher with more attempts
    pub fn confidence(&self) -> f64 {
        let n = self.alpha + self.beta - 2.0; // Total observations
        1.0 - (1.0 / (1.0 + n / 10.0))
    }

    /// Calculate uncertainty (variance of the Beta distribution)
    /// Higher uncertainty = more need for exploration
    pub fn uncertainty(&self) -> f64 {
        let a = self.alpha;
        let b = self.beta;
        (a * b) / ((a + b).powi(2) * (a + b + 1.0))
    }

    /// Update the skill state based on attempt result
    pub fn update(&mut self, success: bool) {
        if success {
            self.alpha += 1.0;
        } else {
            self.beta += 1.0;
        }
        self.attempts += 1;
    }

    /// Sample from the Beta distribution (Thompson Sampling)
    /// Returns a value between 0 and 1
    pub fn sample(&self) -> f64 {
        let mut rng = rand::rng();
        sample_beta(&mut rng, self.alpha, self.beta)
    }
}

/// Sample from a Beta distribution using the gamma distribution method
fn sample_beta<R: Rng>(rng: &mut R, alpha: f64, beta: f64) -> f64 {
    // Use the relationship between Gamma and Beta distributions
    // Beta(a,b) = Gamma(a) / (Gamma(a) + Gamma(b))
    let x = sample_gamma(rng, alpha);
    let y = sample_gamma(rng, beta);
    x / (x + y)
}

/// Sample from a Gamma distribution using Marsaglia and Tsang's method
fn sample_gamma<R: Rng>(rng: &mut R, shape: f64) -> f64 {
    if shape < 1.0 {
        // For shape < 1, use: Gamma(a) = Gamma(a+1) * U^(1/a)
        let u: f64 = rng.random();
        sample_gamma(rng, shape + 1.0) * u.powf(1.0 / shape)
    } else {
        // Marsaglia and Tsang's method for shape >= 1
        let d = shape - 1.0 / 3.0;
        let c = 1.0 / (9.0 * d).sqrt();

        loop {
            let x: f64 = rng.sample(rand_distr::StandardNormal);
            let v = (1.0 + c * x).powi(3);

            if v > 0.0 {
                let u: f64 = rng.random();
                let x2 = x * x;

                if u < 1.0 - 0.0331 * x2 * x2 {
                    return d * v;
                }

                if u.ln() < 0.5 * x2 + d * (1.0 - v + v.ln()) {
                    return d * v;
                }
            }
        }
    }
}

/// Puzzle info for selection
#[derive(Debug, Clone)]
pub struct PuzzleInfo {
    pub id: String,
    pub skill_tags: Vec<String>,
    pub difficulty: i32,
}

/// Select the next puzzle using Thompson Sampling
///
/// The algorithm:
/// 1. For each puzzle, find the player's skill state for its primary skill tag
/// 2. Sample from the skill's Beta distribution (Thompson Sampling)
/// 3. Calculate a learning potential score that favors:
///    - Skills with mastery around 50-70% (zone of proximal development)
///    - Skills with high uncertainty (exploration bonus)
/// 4. Select the puzzle with the highest learning potential
pub fn select_next_puzzle<'a>(
    player_skills: &[SkillState],
    puzzles: &'a [PuzzleInfo],
    exclude_ids: &[String],
) -> Option<&'a PuzzleInfo> {
    let default_skill = SkillState::new("default");

    let mut best_puzzle: Option<&PuzzleInfo> = None;
    let mut best_score = f64::MIN;

    for puzzle in puzzles {
        // Skip excluded puzzles
        if exclude_ids.contains(&puzzle.id) {
            continue;
        }

        // Find the skill state for this puzzle's primary tag
        let skill = puzzle
            .skill_tags
            .first()
            .and_then(|tag| player_skills.iter().find(|s| &s.skill_tag == tag))
            .unwrap_or(&default_skill);

        // Thompson Sampling: sample from the Beta distribution
        let sampled_mastery = skill.sample();

        // Learning potential is highest when mastery is around 60%
        // (zone of proximal development)
        let learning_potential = 1.0 - (sampled_mastery - 0.6).abs();

        // Exploration bonus for uncertain skills
        let exploration_bonus = skill.uncertainty() * 0.5;

        // Difficulty matching bonus
        // Prefer puzzles close to the player's skill level
        let difficulty_score = 1.0 - ((puzzle.difficulty as f64 - 1000.0) / 1000.0).abs() * 0.3;

        let score = learning_potential + exploration_bonus + difficulty_score;

        if score > best_score {
            best_score = score;
            best_puzzle = Some(puzzle);
        }
    }

    best_puzzle
}

/// Calculate XP earned for an attempt
/// Correct answers earn base XP minus hint penalty
pub fn calculate_xp(correct: bool, hints_used: i32, base_xp: i32) -> i32 {
    if !correct {
        return 5; // Small XP for participation
    }

    // 25% penalty per hint used, minimum 25% of base XP
    let hint_penalty = 0.25 * hints_used as f64;
    let multiplier = (1.0 - hint_penalty).max(0.25);
    (base_xp as f64 * multiplier) as i32
}

/// Skill tag definitions with display names
pub const SKILL_TAGS: &[(&str, &str)] = &[
    ("extraction", "Extraction"),
    ("constraint-following", "Constraint Following"),
    ("multi-step-reasoning", "Multi-step Reasoning"),
    ("prompt-engineering", "Prompt Engineering"),
];

/// Get display name for a skill tag
pub fn get_skill_display_name(tag: &str) -> &'static str {
    SKILL_TAGS
        .iter()
        .find(|(t, _)| *t == tag)
        .map(|(_, name)| *name)
        .unwrap_or("Unknown")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_skill_state_new() {
        let skill = SkillState::new("extraction");
        assert_eq!(skill.alpha, 1.0);
        assert_eq!(skill.beta, 1.0);
        assert!((skill.mastery_score() - 0.5).abs() < 0.001);
    }

    #[test]
    fn test_skill_update() {
        let mut skill = SkillState::new("extraction");
        skill.update(true);
        skill.update(true);
        skill.update(false);

        assert_eq!(skill.alpha, 3.0);
        assert_eq!(skill.beta, 2.0);
        assert_eq!(skill.attempts, 3);
        assert!((skill.mastery_score() - 0.6).abs() < 0.001);
    }

    #[test]
    fn test_skill_confidence() {
        let new_skill = SkillState::new("test");
        let mut experienced_skill = SkillState::new("test");

        for _ in 0..20 {
            experienced_skill.update(true);
        }

        assert!(experienced_skill.confidence() > new_skill.confidence());
    }

    #[test]
    fn test_xp_calculation() {
        assert_eq!(calculate_xp(true, 0, 100), 100);
        assert_eq!(calculate_xp(true, 1, 100), 75);
        assert_eq!(calculate_xp(true, 2, 100), 50);
        assert_eq!(calculate_xp(true, 3, 100), 25);
        assert_eq!(calculate_xp(true, 4, 100), 25); // Capped at 25%
        assert_eq!(calculate_xp(false, 0, 100), 5);
    }

    #[test]
    fn test_thompson_sampling() {
        let skill = SkillState::new("test");
        // Just verify sampling works and returns valid values
        for _ in 0..100 {
            let sample = skill.sample();
            assert!(sample >= 0.0 && sample <= 1.0);
        }
    }
}
