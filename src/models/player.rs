use serde::{Deserialize, Serialize};
use sqlx::Row;

use crate::db::Database;
use crate::error::AppError;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Player {
    pub id: String,
    pub username: String,
    pub email: String,
    #[serde(skip_serializing)]
    pub password_hash: String,
    pub total_score: i64,
    pub games_played: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
pub struct CreatePlayer {
    pub username: String,
    pub email: String,
    pub password: String,
}

impl Player {
    pub async fn create(db: &Database, input: CreatePlayer) -> Result<Self, AppError> {
        let id = uuid::Uuid::new_v4().to_string();
        let now = chrono::Utc::now().to_rfc3339();
        let password_hash = bcrypt::hash(&input.password, bcrypt::DEFAULT_COST)
            .map_err(|e| AppError::Internal(e.to_string()))?;

        sqlx::query(
            r#"
            INSERT INTO players (id, username, email, password_hash, total_score, games_played, created_at, updated_at)
            VALUES ($1, $2, $3, $4, 0, 0, $5, $6)
            "#,
        )
        .bind(&id)
        .bind(&input.username)
        .bind(&input.email)
        .bind(&password_hash)
        .bind(&now)
        .bind(&now)
        .execute(db.pool())
        .await?;

        Ok(Self {
            id,
            username: input.username,
            email: input.email,
            password_hash,
            total_score: 0,
            games_played: 0,
            created_at: now.clone(),
            updated_at: now,
        })
    }

    pub async fn find_by_email(db: &Database, email: &str) -> Result<Option<Self>, AppError> {
        let row = sqlx::query("SELECT * FROM players WHERE email = $1")
            .bind(email)
            .fetch_optional(db.pool())
            .await?;

        Ok(row.map(|r| Self::from_row(&r)))
    }

    pub async fn find_by_id(db: &Database, id: &str) -> Result<Option<Self>, AppError> {
        let row = sqlx::query("SELECT * FROM players WHERE id = $1")
            .bind(id)
            .fetch_optional(db.pool())
            .await?;

        Ok(row.map(|r| Self::from_row(&r)))
    }

    pub async fn update_stats(
        db: &Database,
        player_id: &str,
        score_delta: i64,
    ) -> Result<(), AppError> {
        let now = chrono::Utc::now().to_rfc3339();

        sqlx::query(
            r#"
            UPDATE players
            SET total_score = total_score + $1,
                games_played = games_played + 1,
                updated_at = $2
            WHERE id = $3
            "#,
        )
        .bind(score_delta)
        .bind(&now)
        .bind(player_id)
        .execute(db.pool())
        .await?;

        Ok(())
    }

    pub fn verify_password(&self, password: &str) -> bool {
        bcrypt::verify(password, &self.password_hash).unwrap_or(false)
    }

    fn from_row(row: &sqlx::any::AnyRow) -> Self {
        Self {
            id: row.get("id"),
            username: row.get("username"),
            email: row.get("email"),
            password_hash: row.get("password_hash"),
            total_score: row.get("total_score"),
            games_played: row.get("games_played"),
            created_at: row.get("created_at"),
            updated_at: row.get("updated_at"),
        }
    }
}
