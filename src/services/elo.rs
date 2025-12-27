/// Elo-based rating system for Token Gauntlet mode
///
/// The rating system adapts the traditional Elo formula:
/// - Players have ratings (starting at 1200)
/// - Puzzles have difficulty ratings
/// - Rating change depends on expected vs actual performance
/// - Efficiency bonuses reward solving with fewer tokens

/// K-factor determines how much ratings can change per game
/// Higher K for new players = faster rating discovery
/// Lower K for experienced players = more stable ratings
pub fn calculate_k_factor(games_played: i32) -> f64 {
    if games_played < 30 {
        40.0
    } else if games_played < 100 {
        20.0
    } else {
        10.0
    }
}

/// Calculate expected score based on rating difference
/// Uses the standard Elo formula: E = 1 / (1 + 10^((opponent - player) / 400))
pub fn expected_score(player_rating: i32, puzzle_difficulty: i32) -> f64 {
    1.0 / (1.0 + 10_f64.powf((puzzle_difficulty - player_rating) as f64 / 400.0))
}

/// Calculate efficiency factor based on token usage
/// Returns a multiplier from 1.0 (base) to 1.5 (excellent efficiency)
pub fn efficiency_factor(input_tokens: u32, output_tokens: u32) -> f64 {
    let total_tokens = input_tokens + output_tokens;

    if total_tokens < 50 {
        1.5 // Exceptional efficiency
    } else if total_tokens < 100 {
        1.3 // Very good
    } else if total_tokens < 200 {
        1.15 // Good
    } else if total_tokens < 400 {
        1.0 // Average
    } else {
        0.85 // Poor efficiency reduces gains
    }
}

/// Calculate the new rating after a puzzle attempt
///
/// # Arguments
/// * `old_rating` - Player's current rating
/// * `puzzle_difficulty` - Difficulty rating of the puzzle
/// * `is_correct` - Whether the player solved the puzzle
/// * `input_tokens` - Tokens used in the prompt
/// * `output_tokens` - Tokens in the response
/// * `games_played` - Total games played by this player
///
/// # Returns
/// A tuple of (new_rating, rating_change)
pub fn calculate_rating_change(
    old_rating: i32,
    puzzle_difficulty: i32,
    is_correct: bool,
    input_tokens: u32,
    output_tokens: u32,
    games_played: i32,
) -> (i32, i32) {
    let k = calculate_k_factor(games_played);
    let expected = expected_score(old_rating, puzzle_difficulty);

    // Actual score: 1.0 for correct, 0.0 for incorrect
    let base_actual: f64 = if is_correct { 1.0 } else { 0.0 };

    // Apply efficiency factor only for correct answers
    let actual = if is_correct {
        let eff = efficiency_factor(input_tokens, output_tokens);
        (base_actual * eff).min(1.5) // Cap at 1.5 to prevent extreme swings
    } else {
        base_actual
    };

    // Elo formula: new_rating = old_rating + K * (actual - expected)
    let change = (k * (actual - expected)).round() as i32;
    let new_rating = (old_rating + change).max(100); // Minimum rating of 100

    (new_rating, change)
}

/// Select an appropriate puzzle difficulty for a player
/// Adds some variance to prevent predictable matches
pub fn select_puzzle_difficulty(player_rating: i32, variance: i32) -> (i32, i32) {
    // Target range: player rating ± variance
    let min_difficulty = (player_rating - variance).max(100);
    let max_difficulty = player_rating + variance;
    (min_difficulty, max_difficulty)
}

/// Tier/rank information based on rating
#[derive(Debug, Clone)]
pub struct Tier {
    pub name: &'static str,
    pub min_rating: i32,
    pub color: &'static str,
}

pub const TIERS: &[Tier] = &[
    Tier { name: "Bronze I", min_rating: 0, color: "#CD7F32" },
    Tier { name: "Bronze II", min_rating: 100, color: "#CD7F32" },
    Tier { name: "Silver I", min_rating: 200, color: "#C0C0C0" },
    Tier { name: "Silver II", min_rating: 400, color: "#C0C0C0" },
    Tier { name: "Gold I", min_rating: 600, color: "#FFD700" },
    Tier { name: "Gold II", min_rating: 800, color: "#FFD700" },
    Tier { name: "Platinum", min_rating: 1000, color: "#00CED1" },
    Tier { name: "Diamond", min_rating: 1500, color: "#1E90FF" },
    Tier { name: "Master", min_rating: 2000, color: "#9932CC" },
    Tier { name: "Mythic", min_rating: 2500, color: "#FF4500" },
];

pub fn get_tier(rating: i32) -> &'static Tier {
    TIERS
        .iter()
        .rev()
        .find(|t| rating >= t.min_rating)
        .unwrap_or(&TIERS[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_k_factor() {
        assert_eq!(calculate_k_factor(10), 40.0);
        assert_eq!(calculate_k_factor(50), 20.0);
        assert_eq!(calculate_k_factor(150), 10.0);
    }

    #[test]
    fn test_expected_score_equal_ratings() {
        // Equal ratings should give 50% expected score
        let expected = expected_score(1200, 1200);
        assert!((expected - 0.5).abs() < 0.001);
    }

    #[test]
    fn test_expected_score_higher_player() {
        // Higher rated player vs lower rated puzzle
        let expected = expected_score(1400, 1200);
        assert!(expected > 0.7);
    }

    #[test]
    fn test_expected_score_lower_player() {
        // Lower rated player vs higher rated puzzle
        let expected = expected_score(1000, 1200);
        assert!(expected < 0.3);
    }

    #[test]
    fn test_rating_change_correct_answer() {
        // New player solving average difficulty puzzle
        let (new_rating, change) = calculate_rating_change(1200, 1200, true, 100, 100, 10);
        assert!(change > 0);
        assert!(new_rating > 1200);
    }

    #[test]
    fn test_rating_change_incorrect_answer() {
        // Player failing a puzzle loses rating
        let (new_rating, change) = calculate_rating_change(1200, 1200, false, 100, 100, 10);
        assert!(change < 0);
        assert!(new_rating < 1200);
    }

    #[test]
    fn test_efficiency_bonus() {
        // Efficient solution should gain more rating
        let (_, efficient_change) = calculate_rating_change(1200, 1200, true, 30, 30, 10);
        let (_, normal_change) = calculate_rating_change(1200, 1200, true, 300, 300, 10);
        assert!(efficient_change > normal_change);
    }

    #[test]
    fn test_get_tier() {
        assert_eq!(get_tier(50).name, "Bronze I");
        assert_eq!(get_tier(1200).name, "Platinum");
        assert_eq!(get_tier(2500).name, "Mythic");
        assert_eq!(get_tier(3000).name, "Mythic");
    }

    #[test]
    fn test_minimum_rating() {
        // Rating should never go below 100
        let (new_rating, _) = calculate_rating_change(100, 2000, false, 100, 100, 10);
        assert!(new_rating >= 100);
    }
}
