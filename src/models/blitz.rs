use serde::{Deserialize, Serialize};
use sqlx::Row;

use crate::db::Database;
use crate::error::AppError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchStatus {
    Waiting,    // Waiting for opponent
    Active,     // Match in progress
    Completed,  // Match finished normally
    Abandoned,  // Player left
}

impl MatchStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Active => "active",
            Self::Completed => "completed",
            Self::Abandoned => "abandoned",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "waiting" => Self::Waiting,
            "active" => Self::Active,
            "completed" => Self::Completed,
            "abandoned" => Self::Abandoned,
            _ => Self::Waiting,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlitzMatch {
    pub id: String,
    pub player1_id: String,
    pub player2_id: Option<String>,
    pub puzzle_id: String,
    pub status: MatchStatus,
    pub winner_id: Option<String>,
    pub player1_solved: bool,
    pub player2_solved: bool,
    pub player1_turns: i32,
    pub player2_turns: i32,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub time_limit_seconds: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlitzTurn {
    pub id: String,
    pub match_id: String,
    pub player_id: String,
    pub turn_number: i32,
    pub prompt_text: String,
    pub response_text: String,
    pub input_tokens: i32,
    pub output_tokens: i32,
    pub is_correct: bool,
    pub submitted_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueueEntry {
    pub id: String,
    pub player_id: String,
    pub rating: i32,
    pub joined_at: String,
}

#[derive(Debug, Serialize)]
pub struct MatchWithDetails {
    pub match_info: BlitzMatch,
    pub puzzle_title: String,
    pub puzzle_description: String,
    pub opponent_username: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct MatchHistoryEntry {
    pub id: String,
    pub opponent_username: Option<String>,
    pub puzzle_title: String,
    pub won: bool,
    pub your_turns: i32,
    pub opponent_turns: i32,
    pub ended_at: Option<String>,
}

impl BlitzMatch {
    pub async fn create(
        db: &Database,
        player1_id: &str,
        puzzle_id: &str,
        time_limit: i32,
    ) -> Result<Self, AppError> {
        let id = uuid::Uuid::new_v4().to_string();
        let now = chrono::Utc::now().to_rfc3339();

        sqlx::query(
            r#"
            INSERT INTO blitz_matches (id, player1_id, player2_id, puzzle_id, status, started_at, time_limit_seconds)
            VALUES ($1, $2, NULL, $3, $4, $5, $6)
            "#,
        )
        .bind(&id)
        .bind(player1_id)
        .bind(puzzle_id)
        .bind(MatchStatus::Waiting.as_str())
        .bind(&now)
        .bind(time_limit)
        .execute(db.pool())
        .await?;

        Ok(Self {
            id,
            player1_id: player1_id.to_string(),
            player2_id: None,
            puzzle_id: puzzle_id.to_string(),
            status: MatchStatus::Waiting,
            winner_id: None,
            player1_solved: false,
            player2_solved: false,
            player1_turns: 0,
            player2_turns: 0,
            started_at: now,
            ended_at: None,
            time_limit_seconds: time_limit,
        })
    }

    pub async fn find_by_id(db: &Database, id: &str) -> Result<Option<Self>, AppError> {
        let row = sqlx::query("SELECT * FROM blitz_matches WHERE id = $1")
            .bind(id)
            .fetch_optional(db.pool())
            .await?;

        Ok(row.map(|r| Self::from_row(&r)))
    }

    pub async fn find_active_for_player(
        db: &Database,
        player_id: &str,
    ) -> Result<Option<Self>, AppError> {
        let row = sqlx::query(
            r#"
            SELECT * FROM blitz_matches
            WHERE (player1_id = $1 OR player2_id = $1)
            AND status IN ('waiting', 'active')
            ORDER BY started_at DESC
            LIMIT 1
            "#,
        )
        .bind(player_id)
        .fetch_optional(db.pool())
        .await?;

        Ok(row.map(|r| Self::from_row(&r)))
    }

    pub async fn join(db: &Database, match_id: &str, player2_id: &str) -> Result<(), AppError> {
        let now = chrono::Utc::now().to_rfc3339();

        sqlx::query(
            r#"
            UPDATE blitz_matches
            SET player2_id = $1, status = $2, started_at = $3
            WHERE id = $4 AND status = 'waiting'
            "#,
        )
        .bind(player2_id)
        .bind(MatchStatus::Active.as_str())
        .bind(&now)
        .bind(match_id)
        .execute(db.pool())
        .await?;

        Ok(())
    }

    pub async fn update_player_progress(
        db: &Database,
        match_id: &str,
        player_id: &str,
        solved: bool,
        turns: i32,
    ) -> Result<(), AppError> {
        // First get the match to determine if this is player1 or player2
        let match_opt = Self::find_by_id(db, match_id).await?;
        let m = match_opt.ok_or_else(|| AppError::NotFound("Match not found".to_string()))?;

        if m.player1_id == player_id {
            sqlx::query(
                "UPDATE blitz_matches SET player1_solved = $1, player1_turns = $2 WHERE id = $3",
            )
            .bind(solved as i32)
            .bind(turns)
            .bind(match_id)
            .execute(db.pool())
            .await?;
        } else if m.player2_id.as_deref() == Some(player_id) {
            sqlx::query(
                "UPDATE blitz_matches SET player2_solved = $1, player2_turns = $2 WHERE id = $3",
            )
            .bind(solved as i32)
            .bind(turns)
            .bind(match_id)
            .execute(db.pool())
            .await?;
        }

        Ok(())
    }

    pub async fn complete(
        db: &Database,
        match_id: &str,
        winner_id: Option<&str>,
    ) -> Result<(), AppError> {
        let now = chrono::Utc::now().to_rfc3339();

        sqlx::query(
            r#"
            UPDATE blitz_matches
            SET status = $1, winner_id = $2, ended_at = $3
            WHERE id = $4
            "#,
        )
        .bind(MatchStatus::Completed.as_str())
        .bind(winner_id)
        .bind(&now)
        .bind(match_id)
        .execute(db.pool())
        .await?;

        Ok(())
    }

    pub async fn abandon(db: &Database, match_id: &str) -> Result<(), AppError> {
        let now = chrono::Utc::now().to_rfc3339();

        sqlx::query(
            r#"
            UPDATE blitz_matches
            SET status = $1, ended_at = $2
            WHERE id = $3
            "#,
        )
        .bind(MatchStatus::Abandoned.as_str())
        .bind(&now)
        .bind(match_id)
        .execute(db.pool())
        .await?;

        Ok(())
    }

    pub async fn get_player_history(
        db: &Database,
        player_id: &str,
        limit: i32,
    ) -> Result<Vec<MatchHistoryEntry>, AppError> {
        let rows = sqlx::query(
            r#"
            SELECT
                m.id,
                m.player1_id,
                m.player2_id,
                m.winner_id,
                m.player1_turns,
                m.player2_turns,
                m.ended_at,
                p.title as puzzle_title,
                p1.username as player1_username,
                p2.username as player2_username
            FROM blitz_matches m
            JOIN puzzles p ON m.puzzle_id = p.id
            JOIN players p1 ON m.player1_id = p1.id
            LEFT JOIN players p2 ON m.player2_id = p2.id
            WHERE (m.player1_id = $1 OR m.player2_id = $1)
            AND m.status = 'completed'
            ORDER BY m.ended_at DESC
            LIMIT $2
            "#,
        )
        .bind(player_id)
        .bind(limit)
        .fetch_all(db.pool())
        .await?;

        Ok(rows
            .iter()
            .map(|r| {
                let player1_id: String = r.get("player1_id");
                let player2_id: Option<String> = r.get("player2_id");
                let winner_id: Option<String> = r.get("winner_id");
                let is_player1 = player1_id == player_id;

                let opponent_username = if is_player1 {
                    r.get("player2_username")
                } else {
                    Some(r.get("player1_username"))
                };

                let your_turns: i32 = if is_player1 {
                    r.get("player1_turns")
                } else {
                    r.get("player2_turns")
                };

                let opponent_turns: i32 = if is_player1 {
                    r.get("player2_turns")
                } else {
                    r.get("player1_turns")
                };

                MatchHistoryEntry {
                    id: r.get("id"),
                    opponent_username,
                    puzzle_title: r.get("puzzle_title"),
                    won: winner_id.as_deref() == Some(player_id),
                    your_turns,
                    opponent_turns,
                    ended_at: r.get("ended_at"),
                }
            })
            .collect())
    }

    fn from_row(row: &sqlx::any::AnyRow) -> Self {
        let status_str: String = row.get("status");
        let player1_solved: i32 = row.get("player1_solved");
        let player2_solved: i32 = row.get("player2_solved");

        Self {
            id: row.get("id"),
            player1_id: row.get("player1_id"),
            player2_id: row.get("player2_id"),
            puzzle_id: row.get("puzzle_id"),
            status: MatchStatus::from_str(&status_str),
            winner_id: row.get("winner_id"),
            player1_solved: player1_solved != 0,
            player2_solved: player2_solved != 0,
            player1_turns: row.get("player1_turns"),
            player2_turns: row.get("player2_turns"),
            started_at: row.get("started_at"),
            ended_at: row.get("ended_at"),
            time_limit_seconds: row.get("time_limit_seconds"),
        }
    }
}

impl BlitzTurn {
    pub async fn create(
        db: &Database,
        match_id: &str,
        player_id: &str,
        turn_number: i32,
        prompt_text: &str,
        response_text: &str,
        input_tokens: i32,
        output_tokens: i32,
        is_correct: bool,
    ) -> Result<Self, AppError> {
        let id = uuid::Uuid::new_v4().to_string();
        let now = chrono::Utc::now().to_rfc3339();

        sqlx::query(
            r#"
            INSERT INTO blitz_turns (id, match_id, player_id, turn_number, prompt_text, response_text, input_tokens, output_tokens, is_correct, submitted_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
            "#,
        )
        .bind(&id)
        .bind(match_id)
        .bind(player_id)
        .bind(turn_number)
        .bind(prompt_text)
        .bind(response_text)
        .bind(input_tokens)
        .bind(output_tokens)
        .bind(is_correct as i32)
        .bind(&now)
        .execute(db.pool())
        .await?;

        Ok(Self {
            id,
            match_id: match_id.to_string(),
            player_id: player_id.to_string(),
            turn_number,
            prompt_text: prompt_text.to_string(),
            response_text: response_text.to_string(),
            input_tokens,
            output_tokens,
            is_correct,
            submitted_at: now,
        })
    }

    pub async fn get_player_turns_in_match(
        db: &Database,
        match_id: &str,
        player_id: &str,
    ) -> Result<i32, AppError> {
        let row = sqlx::query(
            "SELECT COUNT(*) as count FROM blitz_turns WHERE match_id = $1 AND player_id = $2",
        )
        .bind(match_id)
        .bind(player_id)
        .fetch_one(db.pool())
        .await?;

        Ok(row.get::<i64, _>("count") as i32)
    }
}

impl QueueEntry {
    pub async fn join_queue(
        db: &Database,
        player_id: &str,
        rating: i32,
    ) -> Result<Self, AppError> {
        let id = uuid::Uuid::new_v4().to_string();
        let now = chrono::Utc::now().to_rfc3339();

        // Remove any existing entry first
        sqlx::query("DELETE FROM matchmaking_queue WHERE player_id = $1")
            .bind(player_id)
            .execute(db.pool())
            .await?;

        sqlx::query(
            r#"
            INSERT INTO matchmaking_queue (id, player_id, rating, joined_at)
            VALUES ($1, $2, $3, $4)
            "#,
        )
        .bind(&id)
        .bind(player_id)
        .bind(rating)
        .bind(&now)
        .execute(db.pool())
        .await?;

        Ok(Self {
            id,
            player_id: player_id.to_string(),
            rating,
            joined_at: now,
        })
    }

    pub async fn leave_queue(db: &Database, player_id: &str) -> Result<(), AppError> {
        sqlx::query("DELETE FROM matchmaking_queue WHERE player_id = $1")
            .bind(player_id)
            .execute(db.pool())
            .await?;
        Ok(())
    }

    pub async fn find_opponent(
        db: &Database,
        player_id: &str,
        rating: i32,
        max_rating_diff: i32,
    ) -> Result<Option<Self>, AppError> {
        let row = sqlx::query(
            r#"
            SELECT * FROM matchmaking_queue
            WHERE player_id != $1
            AND rating BETWEEN $2 AND $3
            ORDER BY joined_at ASC
            LIMIT 1
            "#,
        )
        .bind(player_id)
        .bind(rating - max_rating_diff)
        .bind(rating + max_rating_diff)
        .fetch_optional(db.pool())
        .await?;

        Ok(row.map(|r| Self {
            id: r.get("id"),
            player_id: r.get("player_id"),
            rating: r.get("rating"),
            joined_at: r.get("joined_at"),
        }))
    }

    pub async fn get_queue_position(db: &Database, player_id: &str) -> Result<i32, AppError> {
        let row = sqlx::query(
            r#"
            SELECT COUNT(*) as position FROM matchmaking_queue
            WHERE joined_at <= (SELECT joined_at FROM matchmaking_queue WHERE player_id = $1)
            "#,
        )
        .bind(player_id)
        .fetch_one(db.pool())
        .await?;

        Ok(row.get::<i64, _>("position") as i32)
    }
}
