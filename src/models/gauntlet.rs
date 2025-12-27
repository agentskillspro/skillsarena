use serde::{Deserialize, Serialize};
use sqlx::Row;

use crate::db::Database;
use crate::error::AppError;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GauntletAttempt {
    pub id: String,
    pub player_id: String,
    pub puzzle_id: String,
    pub prompt_text: String,
    pub response_text: String,
    pub input_tokens: i32,
    pub output_tokens: i32,
    pub is_correct: bool,
    pub efficiency_score: i32,
    pub rating_change: i32,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateGauntletAttempt {
    pub player_id: String,
    pub puzzle_id: String,
    pub prompt_text: String,
    pub response_text: String,
    pub input_tokens: i32,
    pub output_tokens: i32,
    pub is_correct: bool,
    pub efficiency_score: i32,
    pub rating_change: i32,
}

#[derive(Debug, Serialize)]
pub struct GauntletAttemptWithPuzzle {
    #[serde(flatten)]
    pub attempt: GauntletAttempt,
    pub puzzle_title: String,
    pub puzzle_difficulty: i32,
}

#[derive(Debug, Serialize)]
pub struct GauntletStats {
    pub total_attempts: i32,
    pub total_wins: i32,
    pub win_rate: f64,
    pub avg_tokens: f64,
    pub best_efficiency: i32,
    pub current_streak: i32,
}

impl GauntletAttempt {
    pub async fn create(
        db: &Database,
        input: CreateGauntletAttempt,
    ) -> Result<Self, AppError> {
        let id = uuid::Uuid::new_v4().to_string();
        let now = chrono::Utc::now().to_rfc3339();

        sqlx::query(
            r#"
            INSERT INTO gauntlet_attempts
            (id, player_id, puzzle_id, prompt_text, response_text, input_tokens, output_tokens, is_correct, efficiency_score, rating_change, created_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
            "#,
        )
        .bind(&id)
        .bind(&input.player_id)
        .bind(&input.puzzle_id)
        .bind(&input.prompt_text)
        .bind(&input.response_text)
        .bind(input.input_tokens)
        .bind(input.output_tokens)
        .bind(input.is_correct as i32)
        .bind(input.efficiency_score)
        .bind(input.rating_change)
        .bind(&now)
        .execute(db.pool())
        .await?;

        Ok(Self {
            id,
            player_id: input.player_id,
            puzzle_id: input.puzzle_id,
            prompt_text: input.prompt_text,
            response_text: input.response_text,
            input_tokens: input.input_tokens,
            output_tokens: input.output_tokens,
            is_correct: input.is_correct,
            efficiency_score: input.efficiency_score,
            rating_change: input.rating_change,
            created_at: now,
        })
    }

    /// Get player's recent gauntlet attempts
    pub async fn get_player_history(
        db: &Database,
        player_id: &str,
        limit: i32,
    ) -> Result<Vec<GauntletAttemptWithPuzzle>, AppError> {
        let rows = sqlx::query(
            r#"
            SELECT ga.*, p.title as puzzle_title, p.difficulty as puzzle_difficulty
            FROM gauntlet_attempts ga
            JOIN puzzles p ON ga.puzzle_id = p.id
            WHERE ga.player_id = $1
            ORDER BY ga.created_at DESC
            LIMIT $2
            "#,
        )
        .bind(player_id)
        .bind(limit)
        .fetch_all(db.pool())
        .await?;

        Ok(rows.iter().map(|r| {
            let is_correct_int: i32 = r.get("is_correct");
            GauntletAttemptWithPuzzle {
                attempt: GauntletAttempt {
                    id: r.get("id"),
                    player_id: r.get("player_id"),
                    puzzle_id: r.get("puzzle_id"),
                    prompt_text: r.get("prompt_text"),
                    response_text: r.get("response_text"),
                    input_tokens: r.get("input_tokens"),
                    output_tokens: r.get("output_tokens"),
                    is_correct: is_correct_int != 0,
                    efficiency_score: r.get("efficiency_score"),
                    rating_change: r.get("rating_change"),
                    created_at: r.get("created_at"),
                },
                puzzle_title: r.get("puzzle_title"),
                puzzle_difficulty: r.get("puzzle_difficulty"),
            }
        }).collect())
    }

    /// Get player's gauntlet statistics
    pub async fn get_player_stats(
        db: &Database,
        player_id: &str,
    ) -> Result<GauntletStats, AppError> {
        let row = sqlx::query(
            r#"
            SELECT
                COUNT(*) as total_attempts,
                SUM(CASE WHEN is_correct = 1 THEN 1 ELSE 0 END) as total_wins,
                AVG(input_tokens + output_tokens) as avg_tokens,
                MAX(CASE WHEN is_correct = 1 THEN efficiency_score ELSE 0 END) as best_efficiency
            FROM gauntlet_attempts
            WHERE player_id = $1
            "#,
        )
        .bind(player_id)
        .fetch_one(db.pool())
        .await?;

        let total_attempts: i64 = row.get("total_attempts");
        let total_wins: i64 = row.get("total_wins");
        let avg_tokens: Option<f64> = row.get("avg_tokens");
        let best_efficiency: i64 = row.get("best_efficiency");

        let win_rate = if total_attempts > 0 {
            (total_wins as f64 / total_attempts as f64) * 100.0
        } else {
            0.0
        };

        // Calculate current streak
        let streak_rows = sqlx::query(
            r#"
            SELECT is_correct FROM gauntlet_attempts
            WHERE player_id = $1
            ORDER BY created_at DESC
            LIMIT 20
            "#,
        )
        .bind(player_id)
        .fetch_all(db.pool())
        .await?;

        let mut current_streak = 0;
        for r in streak_rows {
            let is_correct: i32 = r.get("is_correct");
            if is_correct != 0 {
                current_streak += 1;
            } else {
                break;
            }
        }

        Ok(GauntletStats {
            total_attempts: total_attempts as i32,
            total_wins: total_wins as i32,
            win_rate,
            avg_tokens: avg_tokens.unwrap_or(0.0),
            best_efficiency: best_efficiency as i32,
            current_streak,
        })
    }

    /// Get puzzles the player has recently attempted (to avoid repeats)
    pub async fn get_recent_puzzle_ids(
        db: &Database,
        player_id: &str,
        limit: i32,
    ) -> Result<Vec<String>, AppError> {
        let rows = sqlx::query(
            r#"
            SELECT DISTINCT puzzle_id FROM gauntlet_attempts
            WHERE player_id = $1
            ORDER BY created_at DESC
            LIMIT $2
            "#,
        )
        .bind(player_id)
        .bind(limit)
        .fetch_all(db.pool())
        .await?;

        Ok(rows.iter().map(|r| r.get("puzzle_id")).collect())
    }
}
