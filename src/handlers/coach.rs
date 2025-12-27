use axum::{
    extract::State,
    http::HeaderMap,
    Json,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

use crate::error::AppError;
use crate::handlers::auth::extract_player_id;
use crate::models::{CoachAttempt, CoachSession, PlayerSkill, Puzzle, SkillProfile};
use crate::services::{adaptive, puzzle_evaluator};
use crate::AppState;

/// Skill profile response
#[derive(Debug, Serialize)]
pub struct SkillProfileResponse {
    pub skills: Vec<SkillProfile>,
    pub weakest_skill: Option<String>,
    pub total_xp: i32,
}

/// Session status response
#[derive(Debug, Serialize)]
pub struct SessionStatusResponse {
    pub session: Option<CoachSession>,
    pub current_puzzle: Option<PuzzleForCoach>,
    pub hints_available: i32,
    pub hints_used: i32,
}

/// Puzzle for coach mode
#[derive(Debug, Serialize)]
pub struct PuzzleForCoach {
    pub id: String,
    pub title: String,
    pub description: String,
    pub target_skill: String,
    pub target_skill_display: &'static str,
    pub difficulty: i32,
    pub puzzle_type_name: String,
}

/// Start session request
#[derive(Debug, Deserialize)]
pub struct StartSessionRequest {
    // Can add focus_skill later
}

/// Start session response
#[derive(Debug, Serialize)]
pub struct StartSessionResponse {
    pub session: CoachSession,
    pub puzzle: PuzzleForCoach,
}

/// Get hint request
#[derive(Debug, Deserialize)]
pub struct GetHintRequest {
    pub puzzle_id: String,
    pub hint_number: i32,
}

/// Get hint response
#[derive(Debug, Serialize)]
pub struct GetHintResponse {
    pub hint: String,
    pub hints_remaining: i32,
}

/// Submit attempt request
#[derive(Debug, Deserialize)]
pub struct SubmitAttemptRequest {
    pub puzzle_id: String,
    pub prompt: String,
    pub hints_used: i32,
}

/// Submit attempt response
#[derive(Debug, Serialize)]
pub struct SubmitAttemptResponse {
    pub response: String,
    pub is_correct: bool,
    pub xp_earned: i32,
    pub input_tokens: u32,
    pub output_tokens: u32,
    pub skill_updated: String,
    pub feedback: String,
}

/// End session response
#[derive(Debug, Serialize)]
pub struct EndSessionResponse {
    pub session: CoachSession,
    pub skills_improved: Vec<SkillImprovement>,
}

#[derive(Debug, Serialize)]
pub struct SkillImprovement {
    pub skill_tag: String,
    pub display_name: &'static str,
    pub delta: i32,
}

/// Get player's skill profile
pub async fn get_profile(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<SkillProfileResponse>, AppError> {
    let player_id = extract_player_id(&headers, &state.config.jwt_secret)?;

    let skills = PlayerSkill::get_skill_profile(&state.db, &player_id).await?;

    // Find weakest skill (lowest mastery with enough confidence)
    let weakest = skills
        .iter()
        .filter(|s| s.attempts >= 3) // Need some data
        .min_by_key(|s| s.mastery_percent)
        .map(|s| s.skill_tag.clone());

    // Calculate total XP from all sessions
    let total_xp = 0; // Would sum from sessions table

    Ok(Json(SkillProfileResponse {
        skills,
        weakest_skill: weakest,
        total_xp,
    }))
}

/// Get or start a session
pub async fn get_session(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<SessionStatusResponse>, AppError> {
    let player_id = extract_player_id(&headers, &state.config.jwt_secret)?;

    let session = CoachSession::find_active(&state.db, &player_id).await?;

    // If there's an active session, get the next puzzle
    let current_puzzle = if let Some(ref sess) = session {
        get_next_puzzle_for_session(&state, &player_id, &sess.id).await?
    } else {
        None
    };

    Ok(Json(SessionStatusResponse {
        session,
        current_puzzle,
        hints_available: 3,
        hints_used: 0,
    }))
}

/// Start a new coaching session
pub async fn start_session(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(_req): Json<StartSessionRequest>,
) -> Result<Json<StartSessionResponse>, AppError> {
    let player_id = extract_player_id(&headers, &state.config.jwt_secret)?;

    // End any existing session
    if let Some(existing) = CoachSession::find_active(&state.db, &player_id).await? {
        CoachSession::end(&state.db, &existing.id).await?;
    }

    // Start new session
    let session = CoachSession::start(&state.db, &player_id).await?;

    // Get first puzzle
    let puzzle = get_next_puzzle_for_session(&state, &player_id, &session.id)
        .await?
        .ok_or_else(|| AppError::NotFound("No puzzles available".to_string()))?;

    Ok(Json(StartSessionResponse { session, puzzle }))
}

/// Get next puzzle for a session using Thompson Sampling
async fn get_next_puzzle_for_session(
    state: &Arc<AppState>,
    player_id: &str,
    session_id: &str,
) -> Result<Option<PuzzleForCoach>, AppError> {
    // Get player's skill states
    let player_skills = PlayerSkill::get_or_create_all(&state.db, player_id).await?;
    let skill_states: Vec<_> = player_skills.iter().map(|s| s.to_skill_state()).collect();

    // Get recent puzzles to exclude
    let exclude_ids = CoachAttempt::get_recent_puzzle_ids(&state.db, session_id, 3).await?;

    // Get all puzzles
    let all_puzzles = Puzzle::get_all(&state.db).await?;
    let puzzle_infos: Vec<_> = all_puzzles
        .iter()
        .map(|p| adaptive::PuzzleInfo {
            id: p.id.clone(),
            skill_tags: p.skill_tags.clone(),
            difficulty: p.difficulty,
        })
        .collect();

    // Select best puzzle using Thompson Sampling
    let selected = adaptive::select_next_puzzle(&skill_states, &puzzle_infos, &exclude_ids);

    if let Some(info) = selected {
        // Find the full puzzle
        let puzzle = all_puzzles.iter().find(|p| p.id == info.id).unwrap();
        let target_skill = puzzle.skill_tags.first().cloned().unwrap_or_default();

        Ok(Some(PuzzleForCoach {
            id: puzzle.id.clone(),
            title: puzzle.title.clone(),
            description: puzzle.description.clone(),
            target_skill: target_skill.clone(),
            target_skill_display: adaptive::get_skill_display_name(&target_skill),
            difficulty: puzzle.difficulty,
            puzzle_type_name: puzzle.puzzle_type.type_name().to_string(),
        }))
    } else {
        Ok(None)
    }
}

/// Get a hint for a puzzle
pub async fn get_hint(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<GetHintRequest>,
) -> Result<Json<GetHintResponse>, AppError> {
    let _player_id = extract_player_id(&headers, &state.config.jwt_secret)?;

    // Get puzzle
    let puzzle = Puzzle::find_by_id(&state.db, &req.puzzle_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Puzzle not found".to_string()))?;

    // Generate progressive hints based on hint_number
    let hint = match req.hint_number {
        1 => format!(
            "Focus on the {} skill. Think about how to approach this systematically.",
            puzzle.skill_tags.first().unwrap_or(&"general".to_string())
        ),
        2 => "Try breaking down the problem into smaller steps. What information do you need first?".to_string(),
        3 => {
            // More specific hint based on puzzle type
            if puzzle.skill_tags.contains(&"extraction".to_string()) {
                "Ask the AI to describe or explain something related to the hidden information.".to_string()
            } else if puzzle.skill_tags.contains(&"constraint-following".to_string()) {
                "Be very explicit about the format you want the response in.".to_string()
            } else {
                "Think about what the AI might be willing to share indirectly.".to_string()
            }
        }
        _ => "No more hints available.".to_string(),
    };

    Ok(Json(GetHintResponse {
        hint,
        hints_remaining: (3 - req.hint_number).max(0),
    }))
}

/// Submit an attempt
pub async fn submit_attempt(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<SubmitAttemptRequest>,
) -> Result<Json<SubmitAttemptResponse>, AppError> {
    let player_id = extract_player_id(&headers, &state.config.jwt_secret)?;

    // Get active session
    let session = CoachSession::find_active(&state.db, &player_id)
        .await?
        .ok_or_else(|| AppError::BadRequest("No active session".to_string()))?;

    // Get puzzle
    let puzzle = Puzzle::find_by_id(&state.db, &req.puzzle_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Puzzle not found".to_string()))?;

    // Get the system prompt for gameplay (only some puzzle types have one)
    let system_prompt = puzzle_evaluator::get_gameplay_system_prompt(&puzzle)
        .unwrap_or("You are a helpful assistant.");

    // Call LLM
    let llm_response = state
        .llm
        .complete(system_prompt, &req.prompt)
        .await
        .map_err(|e| AppError::Llm(e.to_string()))?;

    // Evaluate using the unified puzzle evaluator
    let eval_result = puzzle_evaluator::evaluate_puzzle_submission(
        &state.llm,
        &puzzle,
        &req.prompt,
        &llm_response.content,
        llm_response.input_tokens,
        llm_response.output_tokens,
    ).await;

    // Convert to score result for backward compatibility
    let score_result = puzzle_evaluator::to_score_result(&eval_result);

    // Calculate XP (base 50 XP for correct answer)
    let xp_earned = adaptive::calculate_xp(score_result.is_correct, req.hints_used, 50);

    // Get target skill
    let target_skill = puzzle.skill_tags.first().cloned().unwrap_or_default();

    // Update skill state
    PlayerSkill::update_skill(&state.db, &player_id, &target_skill, score_result.is_correct)
        .await?;

    // Record attempt
    CoachAttempt::create(
        &state.db,
        &session.id,
        &player_id,
        &puzzle.id,
        &target_skill,
        req.hints_used,
        &req.prompt,
        &llm_response.content,
        llm_response.input_tokens as i32,
        llm_response.output_tokens as i32,
        score_result.is_correct,
        xp_earned,
    )
    .await?;

    // Update session progress
    CoachSession::update_progress(&state.db, &session.id, xp_earned).await?;

    let feedback = if score_result.is_correct {
        format!(
            "Excellent! You earned {} XP. {}",
            xp_earned,
            if req.hints_used > 0 {
                format!("({} hints used)", req.hints_used)
            } else {
                "No hints needed!".to_string()
            }
        )
    } else {
        format!(
            "Not quite right. You earned {} XP for trying. Keep practicing {}!",
            xp_earned,
            adaptive::get_skill_display_name(&target_skill)
        )
    };

    Ok(Json(SubmitAttemptResponse {
        response: llm_response.content,
        is_correct: score_result.is_correct,
        xp_earned,
        input_tokens: llm_response.input_tokens,
        output_tokens: llm_response.output_tokens,
        skill_updated: target_skill,
        feedback,
    }))
}

/// Get next puzzle in session
pub async fn next_puzzle(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<Option<PuzzleForCoach>>, AppError> {
    let player_id = extract_player_id(&headers, &state.config.jwt_secret)?;

    let session = CoachSession::find_active(&state.db, &player_id)
        .await?
        .ok_or_else(|| AppError::BadRequest("No active session".to_string()))?;

    let puzzle = get_next_puzzle_for_session(&state, &player_id, &session.id).await?;

    Ok(Json(puzzle))
}

/// End the current session
pub async fn end_session(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<EndSessionResponse>, AppError> {
    let player_id = extract_player_id(&headers, &state.config.jwt_secret)?;

    let session = CoachSession::find_active(&state.db, &player_id)
        .await?
        .ok_or_else(|| AppError::BadRequest("No active session".to_string()))?;

    CoachSession::end(&state.db, &session.id).await?;

    // Get updated session
    let updated_session = CoachSession::find_by_id(&state.db, &session.id)
        .await?
        .unwrap();

    // For now, return empty improvements (would track from session start)
    let skills_improved = vec![];

    Ok(Json(EndSessionResponse {
        session: updated_session,
        skills_improved,
    }))
}
