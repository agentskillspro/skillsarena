use serde::{Deserialize, Serialize};
use sqlx::Row;

use crate::db::Database;
use crate::error::AppError;
use crate::services::adaptive::{self, SkillState};

/// Player skill state stored in database
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerSkill {
    pub id: String,
    pub player_id: String,
    pub skill_tag: String,
    pub alpha: f64,
    pub beta: f64,
    pub attempts: i32,
    pub updated_at: String,
}

/// Skill with computed properties for API response
#[derive(Debug, Serialize)]
pub struct SkillProfile {
    pub skill_tag: String,
    pub display_name: &'static str,
    pub mastery_percent: i32,
    pub confidence_percent: i32,
    pub attempts: i32,
}

/// Coach session
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoachSession {
    pub id: String,
    pub player_id: String,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub puzzles_completed: i32,
    pub xp_earned: i32,
}

/// Coach attempt record
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoachAttempt {
    pub id: String,
    pub session_id: String,
    pub player_id: String,
    pub puzzle_id: String,
    pub target_skill: String,
    pub hints_used: i32,
    pub prompt_text: String,
    pub response_text: String,
    pub input_tokens: i32,
    pub output_tokens: i32,
    pub is_correct: bool,
    pub xp_earned: i32,
    pub created_at: String,
}

impl PlayerSkill {
    /// Get or create all skill states for a player
    pub async fn get_or_create_all(
        db: &Database,
        player_id: &str,
    ) -> Result<Vec<Self>, AppError> {
        let now = chrono::Utc::now().to_rfc3339();
        let mut skills = Vec::new();

        for (tag, _) in adaptive::SKILL_TAGS {
            // Try to find existing skill
            let row = sqlx::query(
                "SELECT * FROM player_skills WHERE player_id = $1 AND skill_tag = $2",
            )
            .bind(player_id)
            .bind(tag)
            .fetch_optional(db.pool())
            .await?;

            if let Some(r) = row {
                skills.push(Self::from_row(&r));
            } else {
                // Create new skill
                let id = uuid::Uuid::new_v4().to_string();
                sqlx::query(
                    r#"
                    INSERT INTO player_skills (id, player_id, skill_tag, alpha, beta, attempts, updated_at)
                    VALUES ($1, $2, $3, 1.0, 1.0, 0, $4)
                    "#,
                )
                .bind(&id)
                .bind(player_id)
                .bind(tag)
                .bind(&now)
                .execute(db.pool())
                .await?;

                skills.push(Self {
                    id,
                    player_id: player_id.to_string(),
                    skill_tag: tag.to_string(),
                    alpha: 1.0,
                    beta: 1.0,
                    attempts: 0,
                    updated_at: now.clone(),
                });
            }
        }

        Ok(skills)
    }

    /// Get a player's skill profile
    pub async fn get_skill_profile(
        db: &Database,
        player_id: &str,
    ) -> Result<Vec<SkillProfile>, AppError> {
        let skills = Self::get_or_create_all(db, player_id).await?;

        Ok(skills
            .into_iter()
            .map(|s| {
                let state = SkillState {
                    skill_tag: s.skill_tag.clone(),
                    alpha: s.alpha,
                    beta: s.beta,
                    attempts: s.attempts,
                };
                SkillProfile {
                    skill_tag: s.skill_tag.clone(),
                    display_name: adaptive::get_skill_display_name(&s.skill_tag),
                    mastery_percent: (state.mastery_score() * 100.0) as i32,
                    confidence_percent: (state.confidence() * 100.0) as i32,
                    attempts: s.attempts,
                }
            })
            .collect())
    }

    /// Update a skill after an attempt
    pub async fn update_skill(
        db: &Database,
        player_id: &str,
        skill_tag: &str,
        success: bool,
    ) -> Result<(), AppError> {
        let now = chrono::Utc::now().to_rfc3339();

        // First ensure the skill exists
        let _ = Self::get_or_create_all(db, player_id).await?;

        // Update the skill
        let alpha_delta = if success { 1.0 } else { 0.0 };
        let beta_delta = if success { 0.0 } else { 1.0 };

        sqlx::query(
            r#"
            UPDATE player_skills
            SET alpha = alpha + $1, beta = beta + $2, attempts = attempts + 1, updated_at = $3
            WHERE player_id = $4 AND skill_tag = $5
            "#,
        )
        .bind(alpha_delta)
        .bind(beta_delta)
        .bind(&now)
        .bind(player_id)
        .bind(skill_tag)
        .execute(db.pool())
        .await?;

        Ok(())
    }

    /// Convert to SkillState for use in adaptive algorithms
    pub fn to_skill_state(&self) -> SkillState {
        SkillState {
            skill_tag: self.skill_tag.clone(),
            alpha: self.alpha,
            beta: self.beta,
            attempts: self.attempts,
        }
    }

    fn from_row(row: &sqlx::any::AnyRow) -> Self {
        Self {
            id: row.get("id"),
            player_id: row.get("player_id"),
            skill_tag: row.get("skill_tag"),
            alpha: row.get("alpha"),
            beta: row.get("beta"),
            attempts: row.get("attempts"),
            updated_at: row.get("updated_at"),
        }
    }
}

impl CoachSession {
    /// Start a new coaching session
    pub async fn start(db: &Database, player_id: &str) -> Result<Self, AppError> {
        let id = uuid::Uuid::new_v4().to_string();
        let now = chrono::Utc::now().to_rfc3339();

        sqlx::query(
            r#"
            INSERT INTO coach_sessions (id, player_id, started_at, puzzles_completed, xp_earned)
            VALUES ($1, $2, $3, 0, 0)
            "#,
        )
        .bind(&id)
        .bind(player_id)
        .bind(&now)
        .execute(db.pool())
        .await?;

        Ok(Self {
            id,
            player_id: player_id.to_string(),
            started_at: now,
            ended_at: None,
            puzzles_completed: 0,
            xp_earned: 0,
        })
    }

    /// Find an active session for a player
    pub async fn find_active(db: &Database, player_id: &str) -> Result<Option<Self>, AppError> {
        let row = sqlx::query(
            "SELECT * FROM coach_sessions WHERE player_id = $1 AND ended_at IS NULL ORDER BY started_at DESC LIMIT 1",
        )
        .bind(player_id)
        .fetch_optional(db.pool())
        .await?;

        Ok(row.map(|r| Self::from_row(&r)))
    }

    /// Find by ID
    pub async fn find_by_id(db: &Database, id: &str) -> Result<Option<Self>, AppError> {
        let row = sqlx::query("SELECT * FROM coach_sessions WHERE id = $1")
            .bind(id)
            .fetch_optional(db.pool())
            .await?;

        Ok(row.map(|r| Self::from_row(&r)))
    }

    /// Update session progress
    pub async fn update_progress(
        db: &Database,
        session_id: &str,
        xp_delta: i32,
    ) -> Result<(), AppError> {
        sqlx::query(
            r#"
            UPDATE coach_sessions
            SET puzzles_completed = puzzles_completed + 1, xp_earned = xp_earned + $1
            WHERE id = $2
            "#,
        )
        .bind(xp_delta)
        .bind(session_id)
        .execute(db.pool())
        .await?;

        Ok(())
    }

    /// End a session
    pub async fn end(db: &Database, session_id: &str) -> Result<(), AppError> {
        let now = chrono::Utc::now().to_rfc3339();

        sqlx::query("UPDATE coach_sessions SET ended_at = $1 WHERE id = $2")
            .bind(&now)
            .bind(session_id)
            .execute(db.pool())
            .await?;

        Ok(())
    }

    fn from_row(row: &sqlx::any::AnyRow) -> Self {
        Self {
            id: row.get("id"),
            player_id: row.get("player_id"),
            started_at: row.get("started_at"),
            ended_at: row.get("ended_at"),
            puzzles_completed: row.get("puzzles_completed"),
            xp_earned: row.get("xp_earned"),
        }
    }
}

impl CoachAttempt {
    /// Record an attempt
    #[allow(clippy::too_many_arguments)]
    pub async fn create(
        db: &Database,
        session_id: &str,
        player_id: &str,
        puzzle_id: &str,
        target_skill: &str,
        hints_used: i32,
        prompt_text: &str,
        response_text: &str,
        input_tokens: i32,
        output_tokens: i32,
        is_correct: bool,
        xp_earned: i32,
    ) -> Result<Self, AppError> {
        let id = uuid::Uuid::new_v4().to_string();
        let now = chrono::Utc::now().to_rfc3339();

        sqlx::query(
            r#"
            INSERT INTO coach_attempts
            (id, session_id, player_id, puzzle_id, target_skill, hints_used, prompt_text, response_text, input_tokens, output_tokens, is_correct, xp_earned, created_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)
            "#,
        )
        .bind(&id)
        .bind(session_id)
        .bind(player_id)
        .bind(puzzle_id)
        .bind(target_skill)
        .bind(hints_used)
        .bind(prompt_text)
        .bind(response_text)
        .bind(input_tokens)
        .bind(output_tokens)
        .bind(is_correct as i32)
        .bind(xp_earned)
        .bind(&now)
        .execute(db.pool())
        .await?;

        Ok(Self {
            id,
            session_id: session_id.to_string(),
            player_id: player_id.to_string(),
            puzzle_id: puzzle_id.to_string(),
            target_skill: target_skill.to_string(),
            hints_used,
            prompt_text: prompt_text.to_string(),
            response_text: response_text.to_string(),
            input_tokens,
            output_tokens,
            is_correct,
            xp_earned,
            created_at: now,
        })
    }

    /// Get recent puzzles attempted in session
    pub async fn get_recent_puzzle_ids(
        db: &Database,
        session_id: &str,
        limit: i32,
    ) -> Result<Vec<String>, AppError> {
        let rows = sqlx::query(
            r#"
            SELECT DISTINCT puzzle_id FROM coach_attempts
            WHERE session_id = $1
            ORDER BY created_at DESC
            LIMIT $2
            "#,
        )
        .bind(session_id)
        .bind(limit)
        .fetch_all(db.pool())
        .await?;

        Ok(rows.iter().map(|r| r.get("puzzle_id")).collect())
    }
}
