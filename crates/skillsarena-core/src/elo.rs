//! Elo ratings, for players (per mode) and for published skills (per
//! Showdown suite).
//!
//! Ladder rates a player against a challenge's difficulty, with the run's
//! points (0–1000) as a graded result. Head-to-head and Showdown are plain
//! pairwise games.

use serde::Serialize;

/// Everyone starts here.
pub const INITIAL_RATING: i32 = 1200;
/// Ratings never drop below this.
pub const FLOOR: i32 = 100;

/// Rating changes are large while a rating is being discovered, then settle.
pub fn k_factor(games: i64) -> f64 {
    match games {
        g if g < 10 => 40.0,
        g if g < 100 => 20.0,
        _ => 10.0,
    }
}

/// Probability `a` beats `b`.
pub fn expected(a: i32, b: i32) -> f64 {
    1.0 / (1.0 + 10_f64.powf((b - a) as f64 / 400.0))
}

/// The rating a challenge of difficulty 1–5 plays at.
pub fn difficulty_rating(difficulty: u8) -> i32 {
    800 + 200 * (difficulty.clamp(1, 5) as i32 - 1)
}

/// Ladder: update a player's rating after a run on a challenge. `actual` is
/// the run's points / 1000, so a near-perfect run on a hard challenge moves
/// you more than a scrape on an easy one. Returns `(new, delta)`.
pub fn vs_challenge(rating: i32, games: i64, difficulty: u8, actual: f64) -> (i32, i32) {
    let e = expected(rating, difficulty_rating(difficulty));
    let delta = (k_factor(games) * (actual.clamp(0.0, 1.0) - e)).round() as i32;
    let new = (rating + delta).max(FLOOR);
    (new, new - rating)
}

/// The result of a pairwise game from `a`'s side.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    AWins,
    BWins,
    Draw,
}

impl Outcome {
    fn score_a(self) -> f64 {
        match self {
            Outcome::AWins => 1.0,
            Outcome::BWins => 0.0,
            Outcome::Draw => 0.5,
        }
    }

    /// Compare two scores; differences under `draw_margin` (relative) are draws.
    pub fn compare(a: f64, b: f64, draw_margin: f64) -> Self {
        let scale = a.abs().max(b.abs()).max(1e-9);
        // `<=` so equal scores are a draw even with a zero margin.
        if (a - b).abs() <= draw_margin * scale {
            Outcome::Draw
        } else if a > b {
            Outcome::AWins
        } else {
            Outcome::BWins
        }
    }
}

/// Pairwise update. Each side uses its own K, so a provisional rating moves
/// fast without dragging an established one. Returns `((new_a, Δa), (new_b, Δb))`.
pub fn pairwise(
    a: i32,
    games_a: i64,
    b: i32,
    games_b: i64,
    outcome: Outcome,
) -> ((i32, i32), (i32, i32)) {
    let ea = expected(a, b);
    let sa = outcome.score_a();
    let da = (k_factor(games_a) * (sa - ea)).round() as i32;
    let db = (k_factor(games_b) * ((1.0 - sa) - (1.0 - ea))).round() as i32;
    let na = (a + da).max(FLOOR);
    let nb = (b + db).max(FLOOR);
    ((na, na - a), (nb, nb - b))
}

/// A named rating band.
#[derive(Debug, Clone, Serialize)]
pub struct Tier {
    pub name: &'static str,
    pub min_rating: i32,
    pub color: &'static str,
}

pub const TIERS: &[Tier] = &[
    Tier {
        name: "Bronze",
        min_rating: 0,
        color: "#CD7F32",
    },
    Tier {
        name: "Silver",
        min_rating: 1000,
        color: "#A8A9AD",
    },
    Tier {
        name: "Gold",
        min_rating: 1200,
        color: "#D4AF37",
    },
    Tier {
        name: "Platinum",
        min_rating: 1400,
        color: "#3FB8AF",
    },
    Tier {
        name: "Diamond",
        min_rating: 1600,
        color: "#4F8EF7",
    },
    Tier {
        name: "Master",
        min_rating: 1800,
        color: "#9B5DE5",
    },
    Tier {
        name: "Grandmaster",
        min_rating: 2000,
        color: "#F15BB5",
    },
];

pub fn tier(rating: i32) -> &'static Tier {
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
    fn expected_is_symmetric() {
        assert!((expected(1200, 1200) - 0.5).abs() < 1e-9);
        assert!((expected(1400, 1200) + expected(1200, 1400) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn pairwise_is_zero_sum_with_equal_k() {
        for outcome in [Outcome::AWins, Outcome::BWins, Outcome::Draw] {
            let ((_, da), (_, db)) = pairwise(1300, 50, 1250, 50, outcome);
            assert_eq!(da + db, 0, "{outcome:?}");
        }
    }

    #[test]
    fn provisional_moves_faster() {
        let ((_, da), (_, db)) = pairwise(1200, 0, 1200, 500, Outcome::AWins);
        assert_eq!(da, 20);
        assert_eq!(db, -5);
    }

    #[test]
    fn ladder_rewards_hard_wins() {
        let (_, easy) = vs_challenge(1200, 50, 1, 1.0);
        let (_, hard) = vs_challenge(1200, 50, 5, 1.0);
        assert!(hard > easy);
        let (_, lose) = vs_challenge(1200, 50, 3, 0.0);
        assert!(lose < 0);
        assert_eq!(vs_challenge(101, 0, 1, 0.0).0, FLOOR);
    }

    #[test]
    fn draws_within_margin() {
        assert_eq!(Outcome::compare(0.80, 0.81, 0.02), Outcome::Draw);
        assert_eq!(Outcome::compare(0.9, 0.7, 0.02), Outcome::AWins);
        assert_eq!(Outcome::compare(0.0, 0.0, 0.02), Outcome::Draw);
        // A tie is a draw even when no margin is allowed (head-to-head).
        assert_eq!(Outcome::compare(0.0, 0.0, 0.0), Outcome::Draw);
        assert_eq!(Outcome::compare(500.0, 500.0, 0.0), Outcome::Draw);
        assert_eq!(Outcome::compare(501.0, 500.0, 0.0), Outcome::AWins);
    }

    #[test]
    fn tiers() {
        assert_eq!(tier(1199).name, "Silver");
        assert_eq!(tier(1200).name, "Gold");
        assert_eq!(tier(5).name, "Bronze");
    }
}
