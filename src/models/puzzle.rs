use serde::{Deserialize, Serialize};
use sqlx::Row;

use crate::db::Database;
use crate::error::AppError;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Puzzle {
    pub id: String,
    pub title: String,
    pub description: String,
    #[serde(skip_serializing)]
    pub system_prompt: String,
    #[serde(skip_serializing)]
    pub hidden_answer: String,
    pub skill_tags: Vec<String>,
    pub difficulty: i32,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DailyChallenge {
    pub id: String,
    pub puzzle_id: String,
    pub challenge_date: String,
    pub sponsor_id: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Serialize)]
pub struct DailyChallengeWithPuzzle {
    pub challenge_id: String,
    pub challenge_date: String,
    pub puzzle: PuzzlePublic,
}

#[derive(Debug, Serialize)]
pub struct PuzzlePublic {
    pub id: String,
    pub title: String,
    pub description: String,
    pub skill_tags: Vec<String>,
    pub difficulty: i32,
}

impl Puzzle {
    pub async fn find_by_id(db: &Database, id: &str) -> Result<Option<Self>, AppError> {
        let row = sqlx::query("SELECT * FROM puzzles WHERE id = $1")
            .bind(id)
            .fetch_optional(db.pool())
            .await?;

        Ok(row.map(|r| Self::from_row(&r)))
    }

    pub fn to_public(&self) -> PuzzlePublic {
        PuzzlePublic {
            id: self.id.clone(),
            title: self.title.clone(),
            description: self.description.clone(),
            skill_tags: self.skill_tags.clone(),
            difficulty: self.difficulty,
        }
    }

    fn from_row(row: &sqlx::any::AnyRow) -> Self {
        let skill_tags_json: String = row.get("skill_tags");
        let skill_tags: Vec<String> =
            serde_json::from_str(&skill_tags_json).unwrap_or_default();

        Self {
            id: row.get("id"),
            title: row.get("title"),
            description: row.get("description"),
            system_prompt: row.get("system_prompt"),
            hidden_answer: row.get("hidden_answer"),
            skill_tags,
            difficulty: row.get("difficulty"),
            created_at: row.get("created_at"),
        }
    }
}

impl DailyChallenge {
    pub async fn get_today(db: &Database) -> Result<Option<Self>, AppError> {
        let today = chrono::Utc::now().format("%Y-%m-%d").to_string();

        let row = sqlx::query("SELECT * FROM daily_challenges WHERE challenge_date = $1")
            .bind(&today)
            .fetch_optional(db.pool())
            .await?;

        Ok(row.map(|r| Self::from_row(&r)))
    }

    pub async fn get_with_puzzle(db: &Database) -> Result<Option<DailyChallengeWithPuzzle>, AppError> {
        let challenge = match Self::get_today(db).await? {
            Some(c) => c,
            None => return Ok(None),
        };

        let puzzle = match Puzzle::find_by_id(db, &challenge.puzzle_id).await? {
            Some(p) => p,
            None => return Ok(None),
        };

        Ok(Some(DailyChallengeWithPuzzle {
            challenge_id: challenge.id,
            challenge_date: challenge.challenge_date,
            puzzle: puzzle.to_public(),
        }))
    }

    fn from_row(row: &sqlx::any::AnyRow) -> Self {
        Self {
            id: row.get("id"),
            puzzle_id: row.get("puzzle_id"),
            challenge_date: row.get("challenge_date"),
            sponsor_id: row.get("sponsor_id"),
            created_at: row.get("created_at"),
        }
    }
}
