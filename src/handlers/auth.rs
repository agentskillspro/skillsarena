use axum::{
    extract::State,
    http::{header, HeaderMap, StatusCode},
    Json,
};
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

use crate::error::AppError;
use crate::models::{CreatePlayer, Player};
use crate::AppState;

#[derive(Debug, Serialize, Deserialize)]
pub struct Claims {
    pub sub: String, // player_id
    pub exp: usize,
}

#[derive(Debug, Deserialize)]
pub struct RegisterRequest {
    pub username: String,
    pub email: String,
    pub password: String,
}

#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Serialize)]
pub struct AuthResponse {
    pub token: String,
    pub player: PlayerResponse,
}

#[derive(Debug, Serialize)]
pub struct PlayerResponse {
    pub id: String,
    pub username: String,
    pub email: String,
    pub total_score: i64,
    pub games_played: i64,
}

pub async fn register(
    State(state): State<Arc<AppState>>,
    Json(req): Json<RegisterRequest>,
) -> Result<(StatusCode, Json<AuthResponse>), AppError> {
    // Validate input
    if req.username.len() < 3 {
        return Err(AppError::BadRequest("Username must be at least 3 characters".to_string()));
    }
    if req.password.len() < 8 {
        return Err(AppError::BadRequest("Password must be at least 8 characters".to_string()));
    }
    if !req.email.contains('@') {
        return Err(AppError::BadRequest("Invalid email address".to_string()));
    }

    // Check if email already exists
    if Player::find_by_email(&state.db, &req.email).await?.is_some() {
        return Err(AppError::BadRequest("Email already registered".to_string()));
    }

    // Create player
    let player = Player::create(
        &state.db,
        CreatePlayer {
            username: req.username,
            email: req.email,
            password: req.password,
        },
    )
    .await?;

    // Generate token
    let token = create_token(&player.id, &state.config.jwt_secret)?;

    Ok((
        StatusCode::CREATED,
        Json(AuthResponse {
            token,
            player: PlayerResponse {
                id: player.id,
                username: player.username,
                email: player.email,
                total_score: player.total_score,
                games_played: player.games_played,
            },
        }),
    ))
}

pub async fn login(
    State(state): State<Arc<AppState>>,
    Json(req): Json<LoginRequest>,
) -> Result<Json<AuthResponse>, AppError> {
    // Find player by email
    let player = Player::find_by_email(&state.db, &req.email)
        .await?
        .ok_or_else(|| AppError::Auth("Invalid email or password".to_string()))?;

    // Verify password
    if !player.verify_password(&req.password) {
        return Err(AppError::Auth("Invalid email or password".to_string()));
    }

    // Generate token
    let token = create_token(&player.id, &state.config.jwt_secret)?;

    Ok(Json(AuthResponse {
        token,
        player: PlayerResponse {
            id: player.id,
            username: player.username,
            email: player.email,
            total_score: player.total_score,
            games_played: player.games_played,
        },
    }))
}

pub async fn me(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<PlayerResponse>, AppError> {
    let player_id = extract_player_id(&headers, &state.config.jwt_secret)?;

    let player = Player::find_by_id(&state.db, &player_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Player not found".to_string()))?;

    Ok(Json(PlayerResponse {
        id: player.id,
        username: player.username,
        email: player.email,
        total_score: player.total_score,
        games_played: player.games_played,
    }))
}

fn create_token(player_id: &str, secret: &str) -> Result<String, AppError> {
    let expiration = chrono::Utc::now()
        .checked_add_signed(chrono::Duration::days(7))
        .expect("valid timestamp")
        .timestamp() as usize;

    let claims = Claims {
        sub: player_id.to_string(),
        exp: expiration,
    };

    encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(secret.as_bytes()),
    )
    .map_err(|e| AppError::Internal(e.to_string()))
}

pub fn extract_player_id(headers: &HeaderMap, secret: &str) -> Result<String, AppError> {
    let auth_header = headers
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .ok_or_else(|| AppError::Auth("Missing authorization header".to_string()))?;

    let token = auth_header
        .strip_prefix("Bearer ")
        .ok_or_else(|| AppError::Auth("Invalid authorization header format".to_string()))?;

    let token_data = decode::<Claims>(
        token,
        &DecodingKey::from_secret(secret.as_bytes()),
        &Validation::default(),
    )
    .map_err(|e| AppError::Auth(format!("Invalid token: {}", e)))?;

    Ok(token_data.claims.sub)
}
