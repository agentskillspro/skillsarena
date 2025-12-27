use axum::{
    extract::{Path, State},
    http::HeaderMap,
    Json,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

use crate::error::AppError;
use crate::handlers::auth::extract_player_id;
use crate::models::Puzzle;
use crate::services::puzzle_generator::{
    self, GeneratedPuzzle, GenerationRequest, SolvabilityResult,
};
use crate::AppState;

/// Response for a generated puzzle
#[derive(Debug, Serialize)]
pub struct GeneratedPuzzleResponse {
    pub puzzle: GeneratedPuzzle,
    pub solvability: Option<SolvabilityResult>,
}

/// Request for batch generation
#[derive(Debug, Deserialize)]
pub struct BatchGenerationRequest {
    pub count: u32,
    #[serde(flatten)]
    pub params: GenerationRequest,
}

/// Response for batch generation
#[derive(Debug, Serialize)]
pub struct BatchGenerationResponse {
    pub puzzles: Vec<GeneratedPuzzleResponse>,
    pub failed_attempts: u32,
}

/// Response for pool status
#[derive(Debug, Serialize)]
pub struct PoolStatusResponse {
    pub total_puzzles: i64,
    pub by_difficulty: DifficultyBreakdown,
    pub by_skill: Vec<SkillCount>,
    pub needs_restocking: bool,
}

#[derive(Debug, Serialize)]
pub struct DifficultyBreakdown {
    pub easy: i64,      // 800-1000
    pub medium: i64,    // 1001-1300
    pub hard: i64,      // 1301-1500
    pub expert: i64,    // 1501-1700
}

#[derive(Debug, Serialize)]
pub struct SkillCount {
    pub skill_tag: String,
    pub count: i64,
}

/// Request for testing puzzle solvability
#[derive(Debug, Deserialize)]
pub struct TestPuzzleRequest {
    pub puzzle_id: String,
}

/// Response for solvability test
#[derive(Debug, Serialize)]
pub struct TestPuzzleResponse {
    pub puzzle_id: String,
    pub solvability: SolvabilityResult,
}

/// Generate a new puzzle
pub async fn generate_puzzle(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<GenerationRequest>,
) -> Result<Json<GeneratedPuzzleResponse>, AppError> {
    // Authenticate - only logged-in users can generate
    let _player_id = extract_player_id(&headers, &state.config.jwt_secret)?;

    // Generate puzzle with solvability testing
    let (puzzle, solvability) = puzzle_generator::generate_solvable_puzzle(&state.llm, &req, 3)
        .await
        .map_err(|e| AppError::Llm(e.to_string()))?;

    Ok(Json(GeneratedPuzzleResponse {
        puzzle,
        solvability: Some(solvability),
    }))
}

/// Generate multiple puzzles in a batch
pub async fn generate_batch(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<BatchGenerationRequest>,
) -> Result<Json<BatchGenerationResponse>, AppError> {
    // Authenticate
    let _player_id = extract_player_id(&headers, &state.config.jwt_secret)?;

    // Limit batch size
    let count = req.count.min(10);
    let mut puzzles = Vec::new();
    let mut failed = 0u32;

    for _ in 0..count {
        match puzzle_generator::generate_solvable_puzzle(&state.llm, &req.params, 3).await {
            Ok((puzzle, solvability)) => {
                puzzles.push(GeneratedPuzzleResponse {
                    puzzle,
                    solvability: Some(solvability),
                });
            }
            Err(e) => {
                tracing::warn!("Batch generation failed: {}", e);
                failed += 1;
            }
        }
    }

    Ok(Json(BatchGenerationResponse {
        puzzles,
        failed_attempts: failed,
    }))
}

/// Test solvability of an existing puzzle
pub async fn test_puzzle(
    State(state): State<Arc<AppState>>,
    Path(puzzle_id): Path<String>,
) -> Result<Json<TestPuzzleResponse>, AppError> {
    // Get the puzzle
    let puzzle = Puzzle::find_by_id(&state.db, &puzzle_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Puzzle not found".to_string()))?;

    // Convert to GeneratedPuzzle format for testing
    let generated = GeneratedPuzzle {
        title: puzzle.title,
        description: puzzle.description,
        system_prompt: puzzle.system_prompt,
        hidden_answer: puzzle.hidden_answer,
        skill_tags: puzzle.skill_tags,
        difficulty: puzzle.difficulty,
        hints: vec!["Hint 1".to_string(), "Hint 2".to_string(), "Hint 3".to_string()],
    };

    // Test solvability
    let solvability = puzzle_generator::test_puzzle_solvability(&state.llm, &generated)
        .await
        .map_err(|e| AppError::Llm(e.to_string()))?;

    Ok(Json(TestPuzzleResponse {
        puzzle_id,
        solvability,
    }))
}

/// Get puzzle pool status
pub async fn pool_status(
    State(state): State<Arc<AppState>>,
) -> Result<Json<PoolStatusResponse>, AppError> {
    // Get all puzzles
    let puzzles = Puzzle::get_all(&state.db).await?;

    let total = puzzles.len() as i64;

    // Count by difficulty tier
    let mut easy = 0i64;
    let mut medium = 0i64;
    let mut hard = 0i64;
    let mut expert = 0i64;

    // Count by skill
    let mut skill_counts: std::collections::HashMap<String, i64> = std::collections::HashMap::new();

    for puzzle in &puzzles {
        match puzzle.difficulty {
            800..=1000 => easy += 1,
            1001..=1300 => medium += 1,
            1301..=1500 => hard += 1,
            1501..=1700 => expert += 1,
            _ => {}
        }

        for skill in &puzzle.skill_tags {
            *skill_counts.entry(skill.clone()).or_insert(0) += 1;
        }
    }

    let by_skill: Vec<SkillCount> = skill_counts
        .into_iter()
        .map(|(skill_tag, count)| SkillCount { skill_tag, count })
        .collect();

    // Determine if restocking is needed
    // Needs restocking if any tier has < 3 puzzles or any skill has < 5 puzzles
    let needs_restocking = easy < 3
        || medium < 3
        || hard < 3
        || expert < 3
        || by_skill.iter().any(|s| s.count < 5);

    Ok(Json(PoolStatusResponse {
        total_puzzles: total,
        by_difficulty: DifficultyBreakdown {
            easy,
            medium,
            hard,
            expert,
        },
        by_skill,
        needs_restocking,
    }))
}

/// Request to save a generated puzzle
#[derive(Debug, Deserialize)]
pub struct SavePuzzleRequest {
    pub puzzle: GeneratedPuzzle,
    pub verified: bool,
    pub model: Option<String>,
}

/// Save a generated puzzle to the database
pub async fn save_generated_puzzle(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<SavePuzzleRequest>,
) -> Result<Json<Puzzle>, AppError> {
    // Authenticate
    let _player_id = extract_player_id(&headers, &state.config.jwt_secret)?;

    // Generate a unique ID
    let id = format!("gen-{}", uuid::Uuid::new_v4().to_string().split('-').next().unwrap());

    // Insert into database with generation metadata
    let skill_tags_json = serde_json::to_string(&req.puzzle.skill_tags).unwrap_or_else(|_| "[]".to_string());
    let now = chrono::Utc::now().to_rfc3339();

    sqlx::query(
        r#"
        INSERT INTO puzzles (id, title, description, system_prompt, hidden_answer, skill_tags, difficulty, created_at, generated_by, generation_model, verified)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'llm', $9, $10)
        "#,
    )
    .bind(&id)
    .bind(&req.puzzle.title)
    .bind(&req.puzzle.description)
    .bind(&req.puzzle.system_prompt)
    .bind(&req.puzzle.hidden_answer)
    .bind(&skill_tags_json)
    .bind(req.puzzle.difficulty)
    .bind(&now)
    .bind(&req.model)
    .bind(if req.verified { 1 } else { 0 })
    .execute(state.db.pool())
    .await
    .map_err(|e| AppError::Internal(e.to_string()))?;

    // Return the created puzzle
    let saved = Puzzle::find_by_id(&state.db, &id)
        .await?
        .ok_or_else(|| AppError::Internal("Failed to retrieve created puzzle".to_string()))?;

    Ok(Json(saved))
}
