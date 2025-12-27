use serde::{Deserialize, Serialize};
use sqlx::Row;

use crate::db::Database;
use crate::error::AppError;
use crate::services::elo;

/// Time period for leaderboard filtering
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LeaderboardPeriod {
    Today,
    Week,
    Month,
    #[serde(rename = "all")]
    AllTime,
}

impl Default for LeaderboardPeriod {
    fn default() -> Self {
        Self::AllTime
    }
}

impl LeaderboardPeriod {
    /// Get the start date for this period (UTC)
    pub fn start_date(&self) -> Option<String> {
        use chrono::{Duration, Utc};
        match self {
            Self::Today => Some(Utc::now().format("%Y-%m-%d").to_string()),
            Self::Week => Some((Utc::now() - Duration::days(7)).format("%Y-%m-%d").to_string()),
            Self::Month => Some((Utc::now() - Duration::days(30)).format("%Y-%m-%d").to_string()),
            Self::AllTime => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerRating {
    pub id: String,
    pub player_id: String,
    pub mode: String,
    pub rating: i32,
    pub games_played: i32,
    pub wins: i32,
    pub peak_rating: i32,
    pub updated_at: String,
}

#[derive(Debug, Serialize)]
pub struct PlayerRatingWithTier {
    #[serde(flatten)]
    pub rating: PlayerRating,
    pub tier_name: &'static str,
    pub tier_color: &'static str,
    pub next_tier_rating: Option<i32>,
}

#[derive(Debug, Serialize)]
pub struct RatingLeaderboardEntry {
    pub rank: i32,
    pub player_id: String,
    pub username: String,
    pub rating: i32,
    pub games_played: i32,
    pub wins: i32,
    pub tier_name: &'static str,
}

impl PlayerRating {
    /// Get or create a player's rating for a specific mode
    pub async fn get_or_create(
        db: &Database,
        player_id: &str,
        mode: &str,
    ) -> Result<Self, AppError> {
        // Try to find existing rating
        let row = sqlx::query(
            "SELECT * FROM player_ratings WHERE player_id = $1 AND mode = $2",
        )
        .bind(player_id)
        .bind(mode)
        .fetch_optional(db.pool())
        .await?;

        if let Some(r) = row {
            return Ok(Self::from_row(&r));
        }

        // Create new rating
        let id = uuid::Uuid::new_v4().to_string();
        let now = chrono::Utc::now().to_rfc3339();
        let default_rating = 1200;

        sqlx::query(
            r#"
            INSERT INTO player_ratings (id, player_id, mode, rating, games_played, wins, peak_rating, updated_at)
            VALUES ($1, $2, $3, $4, 0, 0, $5, $6)
            "#,
        )
        .bind(&id)
        .bind(player_id)
        .bind(mode)
        .bind(default_rating)
        .bind(default_rating)
        .bind(&now)
        .execute(db.pool())
        .await?;

        Ok(Self {
            id,
            player_id: player_id.to_string(),
            mode: mode.to_string(),
            rating: default_rating,
            games_played: 0,
            wins: 0,
            peak_rating: default_rating,
            updated_at: now,
        })
    }

    /// Update rating after a game result
    pub async fn update(
        db: &Database,
        player_id: &str,
        mode: &str,
        new_rating: i32,
        is_win: bool,
    ) -> Result<Self, AppError> {
        let now = chrono::Utc::now().to_rfc3339();

        // Get current rating to determine peak
        let current = Self::get_or_create(db, player_id, mode).await?;
        let new_peak = current.peak_rating.max(new_rating);

        sqlx::query(
            r#"
            UPDATE player_ratings
            SET rating = $1,
                games_played = games_played + 1,
                wins = wins + $2,
                peak_rating = $3,
                updated_at = $4
            WHERE player_id = $5 AND mode = $6
            "#,
        )
        .bind(new_rating)
        .bind(if is_win { 1 } else { 0 })
        .bind(new_peak)
        .bind(&now)
        .bind(player_id)
        .bind(mode)
        .execute(db.pool())
        .await?;

        Ok(Self {
            id: current.id,
            player_id: player_id.to_string(),
            mode: mode.to_string(),
            rating: new_rating,
            games_played: current.games_played + 1,
            wins: current.wins + if is_win { 1 } else { 0 },
            peak_rating: new_peak,
            updated_at: now,
        })
    }

    /// Get leaderboard for a mode (all-time)
    pub async fn get_leaderboard(
        db: &Database,
        mode: &str,
        limit: i32,
    ) -> Result<Vec<RatingLeaderboardEntry>, AppError> {
        Self::get_leaderboard_by_period(db, mode, limit, LeaderboardPeriod::AllTime).await
    }

    /// Get leaderboard for a mode filtered by time period
    pub async fn get_leaderboard_by_period(
        db: &Database,
        mode: &str,
        limit: i32,
        period: LeaderboardPeriod,
    ) -> Result<Vec<RatingLeaderboardEntry>, AppError> {
        let rows = match period.start_date() {
            Some(start_date) => {
                // Filter by players who were active during the period
                sqlx::query(
                    r#"
                    SELECT pr.player_id, pr.rating, pr.games_played, pr.wins, p.username
                    FROM player_ratings pr
                    JOIN players p ON pr.player_id = p.id
                    WHERE pr.mode = $1 AND pr.updated_at >= $3
                    ORDER BY pr.rating DESC
                    LIMIT $2
                    "#,
                )
                .bind(mode)
                .bind(limit)
                .bind(&start_date)
                .fetch_all(db.pool())
                .await?
            }
            None => {
                // All-time leaderboard
                sqlx::query(
                    r#"
                    SELECT pr.player_id, pr.rating, pr.games_played, pr.wins, p.username
                    FROM player_ratings pr
                    JOIN players p ON pr.player_id = p.id
                    WHERE pr.mode = $1
                    ORDER BY pr.rating DESC
                    LIMIT $2
                    "#,
                )
                .bind(mode)
                .bind(limit)
                .fetch_all(db.pool())
                .await?
            }
        };

        Ok(rows
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let rating: i32 = r.get("rating");
                RatingLeaderboardEntry {
                    rank: (i + 1) as i32,
                    player_id: r.get("player_id"),
                    username: r.get("username"),
                    rating,
                    games_played: r.get("games_played"),
                    wins: r.get("wins"),
                    tier_name: elo::get_tier(rating).name,
                }
            })
            .collect())
    }

    /// Add tier information to a rating
    pub fn with_tier(self) -> PlayerRatingWithTier {
        let tier = elo::get_tier(self.rating);
        let next_tier = elo::TIERS
            .iter()
            .find(|t| t.min_rating > self.rating)
            .map(|t| t.min_rating);

        PlayerRatingWithTier {
            rating: self,
            tier_name: tier.name,
            tier_color: tier.color,
            next_tier_rating: next_tier,
        }
    }

    fn from_row(row: &sqlx::any::AnyRow) -> Self {
        Self {
            id: row.get("id"),
            player_id: row.get("player_id"),
            mode: row.get("mode"),
            rating: row.get("rating"),
            games_played: row.get("games_played"),
            wins: row.get("wins"),
            peak_rating: row.get("peak_rating"),
            updated_at: row.get("updated_at"),
        }
    }
}
