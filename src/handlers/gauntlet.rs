use axum::{
    extract::{Query, State},
    http::HeaderMap,
    Json,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

use crate::error::AppError;
use crate::handlers::auth::extract_player_id;
use crate::models::{
    CreateGauntletAttempt, GauntletAttempt, GauntletAttemptWithPuzzle, GauntletStats,
    LeaderboardPeriod, PlayerRating, PlayerRatingWithTier, Puzzle, RatingLeaderboardEntry,
};
use crate::services::{elo, puzzle_evaluator};
use crate::AppState;

/// Response for gauntlet status endpoint
#[derive(Debug, Serialize)]
pub struct GauntletStatusResponse {
    pub rating: PlayerRatingWithTier,
    pub stats: GauntletStats,
    pub current_puzzle: Option<PuzzleForGauntlet>,
}

/// Puzzle info for gauntlet (public fields only)
#[derive(Debug, Serialize)]
pub struct PuzzleForGauntlet {
    pub id: String,
    pub title: String,
    pub description: String,
    pub skill_tags: Vec<String>,
    pub difficulty: i32,
    pub puzzle_type_name: String,
}

impl From<Puzzle> for PuzzleForGauntlet {
    fn from(p: Puzzle) -> Self {
        Self {
            id: p.id,
            title: p.title,
            description: p.description,
            skill_tags: p.skill_tags,
            difficulty: p.difficulty,
            puzzle_type_name: p.puzzle_type.type_name().to_string(),
        }
    }
}

/// Request to submit a gauntlet attempt
#[derive(Debug, Deserialize)]
pub struct GauntletSubmitRequest {
    pub puzzle_id: String,
    pub prompt: String,
}

/// Response after submitting a gauntlet attempt
#[derive(Debug, Serialize)]
pub struct GauntletSubmitResponse {
    pub response: String,
    pub is_correct: bool,
    pub efficiency_score: i32,
    pub input_tokens: u32,
    pub output_tokens: u32,
    pub rating_change: i32,
    pub new_rating: i32,
    pub tier_name: &'static str,
    pub feedback: String,
}

/// Leaderboard query params
#[derive(Debug, Deserialize)]
pub struct LeaderboardQuery {
    #[serde(default)]
    pub period: LeaderboardPeriod,
}

/// Leaderboard response
#[derive(Debug, Serialize)]
pub struct GauntletLeaderboardResponse {
    pub entries: Vec<RatingLeaderboardEntry>,
    pub period: String,
}

/// History response
#[derive(Debug, Serialize)]
pub struct GauntletHistoryResponse {
    pub attempts: Vec<GauntletAttemptWithPuzzle>,
}

/// Get player's gauntlet status including rating and current puzzle
pub async fn get_status(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<GauntletStatusResponse>, AppError> {
    let player_id = extract_player_id(&headers, &state.config.jwt_secret)?;

    // Get or create player rating
    let rating = PlayerRating::get_or_create(&state.db, &player_id, "gauntlet").await?;
    let rating_with_tier = rating.with_tier();

    // Get player stats
    let stats = GauntletAttempt::get_player_stats(&state.db, &player_id).await?;

    // Get recently played puzzles to exclude
    let recent_puzzle_ids = GauntletAttempt::get_recent_puzzle_ids(&state.db, &player_id, 5).await?;

    // Select a puzzle based on player rating
    let (min_diff, max_diff) = elo::select_puzzle_difficulty(rating_with_tier.rating.rating, 200);
    let puzzle = Puzzle::find_for_gauntlet(&state.db, min_diff, max_diff, &recent_puzzle_ids).await?;

    // If no puzzle in range, try wider range
    let puzzle = match puzzle {
        Some(p) => Some(p),
        None => Puzzle::find_for_gauntlet(&state.db, 0, 3000, &recent_puzzle_ids).await?,
    };

    Ok(Json(GauntletStatusResponse {
        rating: rating_with_tier,
        stats,
        current_puzzle: puzzle.map(|p| p.into()),
    }))
}

/// Submit a gauntlet attempt
pub async fn submit(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<GauntletSubmitRequest>,
) -> Result<Json<GauntletSubmitResponse>, AppError> {
    let player_id = extract_player_id(&headers, &state.config.jwt_secret)?;

    // Validate prompt
    if req.prompt.trim().is_empty() {
        return Err(AppError::BadRequest("Prompt cannot be empty".to_string()));
    }
    if req.prompt.len() > 2000 {
        return Err(AppError::BadRequest("Prompt too long (max 2000 characters)".to_string()));
    }

    // Get the puzzle
    let puzzle = Puzzle::find_by_id(&state.db, &req.puzzle_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Puzzle not found".to_string()))?;

    // Get player's current rating
    let current_rating = PlayerRating::get_or_create(&state.db, &player_id, "gauntlet").await?;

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

    // Calculate rating change
    let (new_rating, rating_change) = elo::calculate_rating_change(
        current_rating.rating,
        puzzle.difficulty,
        score_result.is_correct,
        llm_response.input_tokens,
        llm_response.output_tokens,
        current_rating.games_played,
    );

    // Update player rating
    let updated_rating = PlayerRating::update(
        &state.db,
        &player_id,
        "gauntlet",
        new_rating,
        score_result.is_correct,
    )
    .await?;

    // Save the attempt
    GauntletAttempt::create(
        &state.db,
        CreateGauntletAttempt {
            player_id,
            puzzle_id: puzzle.id,
            prompt_text: req.prompt,
            response_text: llm_response.content.clone(),
            input_tokens: llm_response.input_tokens as i32,
            output_tokens: llm_response.output_tokens as i32,
            is_correct: score_result.is_correct,
            efficiency_score: score_result.score,
            rating_change,
        },
    )
    .await?;

    let tier = elo::get_tier(updated_rating.rating);

    // Build feedback message
    let feedback = if score_result.is_correct {
        let rating_msg = if rating_change >= 0 {
            format!("+{} rating", rating_change)
        } else {
            format!("{} rating", rating_change)
        };
        format!(
            "Correct! {} - {}",
            rating_msg,
            score_result.feedback.split('.').next().unwrap_or("")
        )
    } else {
        format!(
            "Incorrect. {} rating. {}",
            rating_change, score_result.feedback
        )
    };

    Ok(Json(GauntletSubmitResponse {
        response: llm_response.content,
        is_correct: score_result.is_correct,
        efficiency_score: score_result.score,
        input_tokens: llm_response.input_tokens,
        output_tokens: llm_response.output_tokens,
        rating_change,
        new_rating: updated_rating.rating,
        tier_name: tier.name,
        feedback,
    }))
}

/// Get gauntlet leaderboard
pub async fn leaderboard(
    State(state): State<Arc<AppState>>,
    Query(query): Query<LeaderboardQuery>,
) -> Result<Json<GauntletLeaderboardResponse>, AppError> {
    let period_str = match query.period {
        LeaderboardPeriod::Today => "today",
        LeaderboardPeriod::Week => "week",
        LeaderboardPeriod::Month => "month",
        LeaderboardPeriod::AllTime => "all",
    };

    let entries = PlayerRating::get_leaderboard_by_period(&state.db, "gauntlet", 50, query.period).await?;
    Ok(Json(GauntletLeaderboardResponse {
        entries,
        period: period_str.to_string(),
    }))
}

/// Get player's gauntlet history
pub async fn history(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<GauntletHistoryResponse>, AppError> {
    let player_id = extract_player_id(&headers, &state.config.jwt_secret)?;
    let attempts = GauntletAttempt::get_player_history(&state.db, &player_id, 20).await?;
    Ok(Json(GauntletHistoryResponse { attempts }))
}
