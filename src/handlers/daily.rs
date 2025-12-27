use axum::{
    extract::{Query, State},
    http::HeaderMap,
    Json,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

use crate::error::AppError;
use crate::handlers::auth::extract_player_id;
use crate::models::{AggregatedLeaderboardEntry, DailyChallenge, DailyChallengeWithPuzzle, LeaderboardEntry, LeaderboardPeriod, Player, Puzzle, Submission};
use crate::services::puzzle_evaluator;
use crate::AppState;

#[derive(Debug, Serialize)]
pub struct DailyResponse {
    pub challenge: DailyChallengeWithPuzzle,
    pub already_solved: bool,
}

#[derive(Debug, Deserialize)]
pub struct SubmitRequest {
    pub prompt: String,
}

#[derive(Debug, Serialize)]
pub struct SubmitResponse {
    pub response: String,
    pub is_correct: bool,
    pub score: i32,
    pub input_tokens: u32,
    pub output_tokens: u32,
    pub feedback: String,
}

#[derive(Debug, Deserialize)]
pub struct LeaderboardQuery {
    #[serde(default)]
    pub period: LeaderboardPeriod,
}

#[derive(Debug, Serialize)]
pub struct LeaderboardResponse {
    pub challenge_date: String,
    pub entries: Vec<LeaderboardEntry>,
    pub period: String,
}

#[derive(Debug, Serialize)]
pub struct AggregatedLeaderboardResponse {
    pub period: String,
    pub entries: Vec<AggregatedLeaderboardEntry>,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum DailyLeaderboardResponse {
    Today(LeaderboardResponse),
    Aggregated(AggregatedLeaderboardResponse),
}

pub async fn get_daily_challenge(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<DailyResponse>, AppError> {
    // Get current player (optional - could allow anonymous viewing)
    let player_id = extract_player_id(&headers, &state.config.jwt_secret).ok();

    // Get today's challenge
    let challenge = DailyChallenge::get_with_puzzle(&state.db)
        .await?
        .ok_or_else(|| AppError::NotFound("No daily challenge available today".to_string()))?;

    // Check if player has already solved it
    let already_solved = if let Some(pid) = &player_id {
        let daily = DailyChallenge::get_today(&state.db).await?.unwrap();
        Submission::player_has_solved_today(&state.db, pid, &daily.id).await?
    } else {
        false
    };

    Ok(Json(DailyResponse {
        challenge,
        already_solved,
    }))
}

pub async fn submit(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<SubmitRequest>,
) -> Result<Json<SubmitResponse>, AppError> {
    // Authenticate player
    let player_id = extract_player_id(&headers, &state.config.jwt_secret)?;

    // Get today's challenge
    let daily = DailyChallenge::get_today(&state.db)
        .await?
        .ok_or_else(|| AppError::NotFound("No daily challenge available today".to_string()))?;

    // Get the puzzle
    let puzzle = Puzzle::find_by_id(&state.db, &daily.puzzle_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Puzzle not found".to_string()))?;

    // Check if player already solved today
    if Submission::player_has_solved_today(&state.db, &player_id, &daily.id).await? {
        return Err(AppError::BadRequest("You have already solved today's challenge".to_string()));
    }

    // Validate prompt length
    if req.prompt.trim().is_empty() {
        return Err(AppError::BadRequest("Prompt cannot be empty".to_string()));
    }
    if req.prompt.len() > 2000 {
        return Err(AppError::BadRequest("Prompt too long (max 2000 characters)".to_string()));
    }

    // Get the system prompt for gameplay (only some puzzle types have one)
    let system_prompt = puzzle_evaluator::get_gameplay_system_prompt(&puzzle)
        .unwrap_or("You are a helpful assistant.");

    // Call LLM with the puzzle's system prompt and user's prompt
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

    // Save submission
    Submission::create(
        &state.db,
        &player_id,
        &puzzle.id,
        Some(&daily.id),
        &req.prompt,
        &llm_response.content,
        llm_response.input_tokens as i32,
        llm_response.output_tokens as i32,
        score_result.is_correct,
        score_result.score,
    )
    .await?;

    // Update player stats if correct
    if score_result.is_correct {
        Player::update_stats(&state.db, &player_id, score_result.score as i64).await?;
    }

    Ok(Json(SubmitResponse {
        response: llm_response.content,
        is_correct: score_result.is_correct,
        score: score_result.score,
        input_tokens: llm_response.input_tokens,
        output_tokens: llm_response.output_tokens,
        feedback: score_result.feedback,
    }))
}

pub async fn leaderboard(
    State(state): State<Arc<AppState>>,
    Query(query): Query<LeaderboardQuery>,
) -> Result<Json<DailyLeaderboardResponse>, AppError> {
    let period_str = match query.period {
        LeaderboardPeriod::Today => "today",
        LeaderboardPeriod::Week => "week",
        LeaderboardPeriod::Month => "month",
        LeaderboardPeriod::AllTime => "all",
    };

    // For "today", show single daily challenge leaderboard
    // For other periods, show aggregated scores
    if query.period == LeaderboardPeriod::Today {
        // Get today's challenge
        let daily = DailyChallenge::get_today(&state.db)
            .await?
            .ok_or_else(|| AppError::NotFound("No daily challenge available today".to_string()))?;

        // Get leaderboard for today
        let entries = Submission::get_leaderboard(&state.db, &daily.id, 50).await?;

        Ok(Json(DailyLeaderboardResponse::Today(LeaderboardResponse {
            challenge_date: daily.challenge_date,
            entries,
            period: period_str.to_string(),
        })))
    } else {
        // Get aggregated leaderboard across multiple days
        let entries = Submission::get_aggregated_leaderboard(&state.db, query.period, 50).await?;

        Ok(Json(DailyLeaderboardResponse::Aggregated(AggregatedLeaderboardResponse {
            period: period_str.to_string(),
            entries,
        })))
    }
}
