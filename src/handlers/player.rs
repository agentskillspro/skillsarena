use axum::{
    extract::{Path, State},
    Json,
};
use serde::Serialize;
use std::sync::Arc;

use crate::error::AppError;
use crate::models::Player;
use crate::AppState;

#[derive(Debug, Serialize)]
pub struct PlayerStatsResponse {
    pub id: String,
    pub username: String,
    pub total_score: i64,
    pub games_played: i64,
    pub average_score: f64,
}

pub async fn get_stats(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<PlayerStatsResponse>, AppError> {
    let player = Player::find_by_id(&state.db, &id)
        .await?
        .ok_or_else(|| AppError::NotFound("Player not found".to_string()))?;

    let average_score = if player.games_played > 0 {
        player.total_score as f64 / player.games_played as f64
    } else {
        0.0
    };

    Ok(Json(PlayerStatsResponse {
        id: player.id,
        username: player.username,
        total_score: player.total_score,
        games_played: player.games_played,
        average_score,
    }))
}
