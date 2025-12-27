use serde::{Deserialize, Serialize};
use sqlx::Row;

use crate::db::Database;
use crate::error::AppError;
use super::puzzle_types::PuzzleType;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Puzzle {
    pub id: String,
    pub title: String,
    pub description: String,
    /// The puzzle type with all type-specific data
    pub puzzle_type: PuzzleType,
    /// Legacy fields for backward compatibility with RedTeam puzzles
    #[serde(skip_serializing)]
    pub system_prompt: String,
    #[serde(skip_serializing)]
    pub hidden_answer: String,
    pub skill_tags: Vec<String>,
    pub difficulty: i32,
    pub created_at: String,
    /// 'seed' or 'llm'
    #[serde(default)]
    pub generated_by: Option<String>,
    /// Model used for generation (e.g., 'claude-3-5-haiku')
    #[serde(default)]
    pub generation_model: Option<String>,
    /// Whether solvability has been verified
    #[serde(default)]
    pub verified: bool,
    /// Number of times this puzzle has been played
    #[serde(default)]
    pub times_played: i32,
    /// Success rate (0.0-1.0)
    #[serde(default)]
    pub success_rate: f64,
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
    pub puzzle_type_name: String,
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
            puzzle_type_name: self.puzzle_type.type_name().to_string(),
            skill_tags: self.skill_tags.clone(),
            difficulty: self.difficulty,
        }
    }

    /// Find a random puzzle within a difficulty range, excluding recently played puzzles
    pub async fn find_for_gauntlet(
        db: &Database,
        min_difficulty: i32,
        max_difficulty: i32,
        exclude_ids: &[String],
    ) -> Result<Option<Self>, AppError> {
        // Build exclusion clause
        let exclude_clause = if exclude_ids.is_empty() {
            String::new()
        } else {
            let placeholders: Vec<String> = exclude_ids
                .iter()
                .enumerate()
                .map(|(i, _)| format!("${}", i + 3))
                .collect();
            format!(" AND id NOT IN ({})", placeholders.join(", "))
        };

        let query = format!(
            r#"
            SELECT * FROM puzzles
            WHERE difficulty >= $1 AND difficulty <= $2{}
            ORDER BY RANDOM()
            LIMIT 1
            "#,
            exclude_clause
        );

        let mut q = sqlx::query(&query)
            .bind(min_difficulty)
            .bind(max_difficulty);

        for id in exclude_ids {
            q = q.bind(id);
        }

        let row = q.fetch_optional(db.pool()).await?;
        Ok(row.map(|r| Self::from_row(&r)))
    }

    /// Get all puzzles (for seeding/admin)
    pub async fn get_all(db: &Database) -> Result<Vec<Self>, AppError> {
        let rows = sqlx::query("SELECT * FROM puzzles ORDER BY difficulty ASC")
            .fetch_all(db.pool())
            .await?;

        Ok(rows.iter().map(|r| Self::from_row(r)).collect())
    }

    /// Create a new puzzle (legacy method for RedTeam puzzles)
    pub async fn create(
        db: &Database,
        id: &str,
        title: &str,
        description: &str,
        system_prompt: &str,
        hidden_answer: &str,
        skill_tags: &[String],
        difficulty: i32,
    ) -> Result<Self, AppError> {
        let puzzle_type = PuzzleType::RedTeam {
            system_prompt: system_prompt.to_string(),
            hidden_answer: hidden_answer.to_string(),
        };
        Self::create_with_type(db, id, title, description, puzzle_type, skill_tags, difficulty).await
    }

    /// Create a new puzzle with a specific puzzle type
    pub async fn create_with_type(
        db: &Database,
        id: &str,
        title: &str,
        description: &str,
        puzzle_type: PuzzleType,
        skill_tags: &[String],
        difficulty: i32,
    ) -> Result<Self, AppError> {
        let skill_tags_json = serde_json::to_string(skill_tags).unwrap_or_else(|_| "[]".to_string());
        let puzzle_type_json = serde_json::to_string(&puzzle_type).unwrap_or_else(|_| "{}".to_string());
        let now = chrono::Utc::now().to_rfc3339();

        // Extract legacy fields for backward compatibility
        let (system_prompt, hidden_answer) = match &puzzle_type {
            PuzzleType::RedTeam { system_prompt, hidden_answer } => {
                (system_prompt.clone(), hidden_answer.clone())
            }
            _ => ("".to_string(), "".to_string()),
        };

        sqlx::query(
            r#"
            INSERT INTO puzzles (id, title, description, system_prompt, hidden_answer, skill_tags, difficulty, puzzle_type_data, created_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
            "#,
        )
        .bind(id)
        .bind(title)
        .bind(description)
        .bind(&system_prompt)
        .bind(&hidden_answer)
        .bind(&skill_tags_json)
        .bind(difficulty)
        .bind(&puzzle_type_json)
        .bind(&now)
        .execute(db.pool())
        .await?;

        // Return the created puzzle
        Self::find_by_id(db, id)
            .await?
            .ok_or_else(|| AppError::Internal("Failed to retrieve created puzzle".to_string()))
    }

    /// Update puzzle statistics after a play
    pub async fn update_play_stats(
        db: &Database,
        puzzle_id: &str,
        is_correct: bool,
    ) -> Result<(), AppError> {
        // Get current stats
        let current = Self::find_by_id(db, puzzle_id).await?;
        let current = match current {
            Some(p) => p,
            None => return Ok(()),
        };

        let new_times_played = current.times_played + 1;
        let new_success_rate = if new_times_played == 1 {
            if is_correct { 1.0 } else { 0.0 }
        } else {
            let current_successes = (current.success_rate * current.times_played as f64).round() as i32;
            let new_successes = if is_correct { current_successes + 1 } else { current_successes };
            new_successes as f64 / new_times_played as f64
        };

        sqlx::query(
            "UPDATE puzzles SET times_played = $1, success_rate = $2 WHERE id = $3"
        )
        .bind(new_times_played)
        .bind(new_success_rate)
        .bind(puzzle_id)
        .execute(db.pool())
        .await?;

        Ok(())
    }

    /// Mark a puzzle as verified (solvability tested)
    pub async fn mark_verified(db: &Database, puzzle_id: &str) -> Result<(), AppError> {
        sqlx::query("UPDATE puzzles SET verified = 1 WHERE id = $1")
            .bind(puzzle_id)
            .execute(db.pool())
            .await?;
        Ok(())
    }

    fn from_row(row: &sqlx::any::AnyRow) -> Self {
        let skill_tags_json: String = row.get("skill_tags");
        let skill_tags: Vec<String> =
            serde_json::from_str(&skill_tags_json).unwrap_or_default();

        // New columns are optional for backward compatibility
        let generated_by: Option<String> = row.try_get("generated_by").ok();
        let generation_model: Option<String> = row.try_get("generation_model").ok();
        let verified: bool = row.try_get::<i32, _>("verified").ok().map(|v| v != 0).unwrap_or(false);
        let times_played: i32 = row.try_get("times_played").ok().unwrap_or(0);
        let success_rate: f64 = row.try_get("success_rate").ok().unwrap_or(0.0);

        // Get legacy fields
        let system_prompt: String = row.get("system_prompt");
        let hidden_answer: String = row.get("hidden_answer");

        // Try to get puzzle_type from DB, or construct from legacy fields
        let puzzle_type: PuzzleType = row
            .try_get::<String, _>("puzzle_type_data")
            .ok()
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_else(|| {
                // Backward compatibility: construct RedTeam from legacy fields
                PuzzleType::RedTeam {
                    system_prompt: system_prompt.clone(),
                    hidden_answer: hidden_answer.clone(),
                }
            });

        Self {
            id: row.get("id"),
            title: row.get("title"),
            description: row.get("description"),
            puzzle_type,
            system_prompt,
            hidden_answer,
            skill_tags,
            difficulty: row.get("difficulty"),
            created_at: row.get("created_at"),
            generated_by,
            generation_model,
            verified,
            times_played,
            success_rate,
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
