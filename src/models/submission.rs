use serde::{Deserialize, Serialize};
use sqlx::Row;

use crate::db::Database;
use crate::error::AppError;
use super::rating::LeaderboardPeriod;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Submission {
    pub id: String,
    pub player_id: String,
    pub puzzle_id: String,
    pub daily_challenge_id: Option<String>,
    pub prompt_text: String,
    pub response_text: String,
    pub input_tokens: i32,
    pub output_tokens: i32,
    pub is_correct: bool,
    pub score: i32,
    pub solved_at: String,
}

#[derive(Debug, Serialize)]
pub struct DailyLeaderboardEntry {
    pub rank: i32,
    pub player_id: String,
    pub username: String,
    pub score: i32,
    pub input_tokens: i32,
    pub output_tokens: i32,
    pub solved_at: String,
}

/// Aggregated leaderboard entry for multi-day periods
#[derive(Debug, Serialize)]
pub struct AggregatedLeaderboardEntry {
    pub rank: i32,
    pub player_id: String,
    pub username: String,
    pub total_score: i32,
    pub puzzles_solved: i32,
    pub avg_score: f64,
}

impl Submission {
    pub async fn create(
        db: &Database,
        player_id: &str,
        puzzle_id: &str,
        daily_challenge_id: Option<&str>,
        prompt_text: &str,
        response_text: &str,
        input_tokens: i32,
        output_tokens: i32,
        is_correct: bool,
        score: i32,
    ) -> Result<Self, AppError> {
        let id = uuid::Uuid::new_v4().to_string();
        let now = chrono::Utc::now().to_rfc3339();

        sqlx::query(
            r#"
            INSERT INTO submissions (id, player_id, puzzle_id, daily_challenge_id, prompt_text, response_text, input_tokens, output_tokens, is_correct, score, solved_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
            "#,
        )
        .bind(&id)
        .bind(player_id)
        .bind(puzzle_id)
        .bind(daily_challenge_id)
        .bind(prompt_text)
        .bind(response_text)
        .bind(input_tokens)
        .bind(output_tokens)
        .bind(is_correct as i32)
        .bind(score)
        .bind(&now)
        .execute(db.pool())
        .await?;

        Ok(Self {
            id,
            player_id: player_id.to_string(),
            puzzle_id: puzzle_id.to_string(),
            daily_challenge_id: daily_challenge_id.map(String::from),
            prompt_text: prompt_text.to_string(),
            response_text: response_text.to_string(),
            input_tokens,
            output_tokens,
            is_correct,
            score,
            solved_at: now,
        })
    }

    /// Get leaderboard for a single daily challenge
    pub async fn get_leaderboard(
        db: &Database,
        daily_challenge_id: &str,
        limit: i32,
    ) -> Result<Vec<DailyLeaderboardEntry>, AppError> {
        let rows = sqlx::query(
            r#"
            SELECT s.player_id, p.username, s.score, s.input_tokens, s.output_tokens, s.solved_at
            FROM submissions s
            JOIN players p ON s.player_id = p.id
            WHERE s.daily_challenge_id = $1 AND s.is_correct = 1
            ORDER BY s.score DESC, s.solved_at ASC
            LIMIT $2
            "#,
        )
        .bind(daily_challenge_id)
        .bind(limit)
        .fetch_all(db.pool())
        .await?;

        let entries = rows
            .iter()
            .enumerate()
            .map(|(i, row)| DailyLeaderboardEntry {
                rank: (i + 1) as i32,
                player_id: row.get("player_id"),
                username: row.get("username"),
                score: row.get("score"),
                input_tokens: row.get("input_tokens"),
                output_tokens: row.get("output_tokens"),
                solved_at: row.get("solved_at"),
            })
            .collect();

        Ok(entries)
    }

    /// Get aggregated leaderboard across multiple daily challenges for a time period
    pub async fn get_aggregated_leaderboard(
        db: &Database,
        period: LeaderboardPeriod,
        limit: i32,
    ) -> Result<Vec<AggregatedLeaderboardEntry>, AppError> {
        let rows = match period.start_date() {
            Some(start_date) => {
                sqlx::query(
                    r#"
                    SELECT
                        s.player_id,
                        p.username,
                        SUM(s.score) as total_score,
                        COUNT(*) as puzzles_solved,
                        CAST(AVG(s.score) AS REAL) as avg_score
                    FROM submissions s
                    JOIN players p ON s.player_id = p.id
                    JOIN daily_challenges dc ON s.daily_challenge_id = dc.id
                    WHERE s.is_correct = 1 AND dc.challenge_date >= $2
                    GROUP BY s.player_id, p.username
                    ORDER BY total_score DESC, avg_score DESC
                    LIMIT $1
                    "#,
                )
                .bind(limit)
                .bind(&start_date)
                .fetch_all(db.pool())
                .await?
            }
            None => {
                // All-time aggregated
                sqlx::query(
                    r#"
                    SELECT
                        s.player_id,
                        p.username,
                        SUM(s.score) as total_score,
                        COUNT(*) as puzzles_solved,
                        CAST(AVG(s.score) AS REAL) as avg_score
                    FROM submissions s
                    JOIN players p ON s.player_id = p.id
                    WHERE s.is_correct = 1 AND s.daily_challenge_id IS NOT NULL
                    GROUP BY s.player_id, p.username
                    ORDER BY total_score DESC, avg_score DESC
                    LIMIT $1
                    "#,
                )
                .bind(limit)
                .fetch_all(db.pool())
                .await?
            }
        };

        let entries = rows
            .iter()
            .enumerate()
            .map(|(i, row)| AggregatedLeaderboardEntry {
                rank: (i + 1) as i32,
                player_id: row.get("player_id"),
                username: row.get("username"),
                total_score: row.get("total_score"),
                puzzles_solved: row.get("puzzles_solved"),
                avg_score: row.get("avg_score"),
            })
            .collect();

        Ok(entries)
    }

    pub async fn player_has_solved_today(
        db: &Database,
        player_id: &str,
        daily_challenge_id: &str,
    ) -> Result<bool, AppError> {
        let row = sqlx::query(
            r#"
            SELECT COUNT(*) as count FROM submissions
            WHERE player_id = $1 AND daily_challenge_id = $2 AND is_correct = 1
            "#,
        )
        .bind(player_id)
        .bind(daily_challenge_id)
        .fetch_one(db.pool())
        .await?;

        let count: i64 = row.get("count");
        Ok(count > 0)
    }
}
