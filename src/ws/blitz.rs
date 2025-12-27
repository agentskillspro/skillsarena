use axum::{
    extract::{
        ws::{Message, WebSocket},
        Query, State, WebSocketUpgrade,
    },
    response::IntoResponse,
};
use futures::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::mpsc;

use crate::db::Database;
use crate::models::{BlitzMatch, BlitzTurn, MatchStatus, PlayerRating, Puzzle, QueueEntry};
use crate::services::puzzle_evaluator;
use crate::ws::{ClientMessage, SharedWsState};
use crate::AppState;

/// Query parameters for WebSocket connection
#[derive(Debug, Deserialize)]
pub struct WsQuery {
    pub token: String,
}

/// Messages sent from client to server
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientWsMessage {
    JoinQueue,
    LeaveQueue,
    SubmitPrompt { prompt: String },
    LeaveMatch,
}

/// Messages sent from server to client
#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerWsMessage {
    Connected {
        player_id: String,
    },
    QueueJoined {
        position: i32,
    },
    QueueLeft,
    MatchFound {
        match_id: String,
        puzzle_id: String,
        puzzle_title: String,
        puzzle_description: String,
        puzzle_type_name: String,
        opponent_username: String,
        time_limit: i32,
    },
    PromptResult {
        response: String,
        is_correct: bool,
        input_tokens: u32,
        output_tokens: u32,
        turn_number: i32,
    },
    OpponentProgress {
        turns: i32,
        solved: bool,
    },
    MatchEnded {
        winner_id: Option<String>,
        you_won: bool,
        your_turns: i32,
        opponent_turns: i32,
    },
    TimeUpdate {
        seconds_remaining: i32,
    },
    Error {
        message: String,
    },
}

/// Handle WebSocket upgrade
pub async fn ws_handler(
    ws: WebSocketUpgrade,
    Query(query): Query<WsQuery>,
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    // Validate JWT token
    let player_id = match validate_token(&query.token, &state.config.jwt_secret) {
        Ok(id) => id,
        Err(_) => {
            return ws.on_upgrade(|mut socket| async move {
                let _ = socket
                    .send(Message::Text(
                        serde_json::to_string(&ServerWsMessage::Error {
                            message: "Invalid token".to_string(),
                        })
                        .unwrap().into(),
                    ))
                    .await;
                let _ = socket.close().await;
            });
        }
    };

    let ws_state = state.ws.clone();
    ws.on_upgrade(move |socket| handle_socket(socket, player_id, state, ws_state))
}

/// Validate JWT token and extract player ID
fn validate_token(token: &str, secret: &str) -> Result<String, ()> {
    use jsonwebtoken::{decode, DecodingKey, Validation};

    #[derive(Debug, Deserialize)]
    struct Claims {
        sub: String,
    }

    let token_data = decode::<Claims>(
        token,
        &DecodingKey::from_secret(secret.as_bytes()),
        &Validation::default(),
    )
    .map_err(|_| ())?;

    Ok(token_data.claims.sub)
}

/// Handle a WebSocket connection
async fn handle_socket(
    socket: WebSocket,
    player_id: String,
    state: Arc<AppState>,
    ws_state: SharedWsState,
) {
    let (mut sender, mut receiver) = socket.split();

    // Create channel for sending messages to this client
    let (tx, mut rx) = mpsc::unbounded_channel::<ClientMessage>();

    // Register client
    ws_state.register(&player_id, tx);

    // Send connected message
    let connected_msg = serde_json::to_string(&ServerWsMessage::Connected {
        player_id: player_id.clone(),
    })
    .unwrap();
    let _ = sender.send(Message::Text(connected_msg.into())).await;

    // Spawn task to forward messages from channel to WebSocket
    let player_id_clone = player_id.clone();
    let send_task = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            if sender.send(Message::Text(msg.payload.into())).await.is_err() {
                break;
            }
        }
    });

    // Handle incoming messages
    let player_id_for_recv = player_id.clone();
    let state_for_recv = state.clone();
    let ws_state_for_recv = ws_state.clone();

    while let Some(result) = receiver.next().await {
        match result {
            Ok(Message::Text(text)) => {
                if let Ok(msg) = serde_json::from_str::<ClientWsMessage>(&text) {
                    handle_client_message(
                        &player_id_for_recv,
                        msg,
                        &state_for_recv,
                        &ws_state_for_recv,
                    )
                    .await;
                }
            }
            Ok(Message::Close(_)) => break,
            Err(_) => break,
            _ => {}
        }
    }

    // Cleanup
    ws_state.unregister(&player_id);
    QueueEntry::leave_queue(&state.db, &player_id).await.ok();
    send_task.abort();
}

/// Handle a message from the client
async fn handle_client_message(
    player_id: &str,
    message: ClientWsMessage,
    state: &Arc<AppState>,
    ws_state: &SharedWsState,
) {
    match message {
        ClientWsMessage::JoinQueue => {
            handle_join_queue(player_id, state, ws_state).await;
        }
        ClientWsMessage::LeaveQueue => {
            handle_leave_queue(player_id, state, ws_state).await;
        }
        ClientWsMessage::SubmitPrompt { prompt } => {
            handle_submit_prompt(player_id, &prompt, state, ws_state).await;
        }
        ClientWsMessage::LeaveMatch => {
            handle_leave_match(player_id, state, ws_state).await;
        }
    }
}

/// Handle player joining the matchmaking queue
async fn handle_join_queue(player_id: &str, state: &Arc<AppState>, ws_state: &SharedWsState) {
    // Get player's rating for matchmaking
    let rating = PlayerRating::get_or_create(&state.db, player_id, "blitz")
        .await
        .map(|r| r.rating)
        .unwrap_or(1200);

    // Check if player already in an active match
    if let Ok(Some(_)) = BlitzMatch::find_active_for_player(&state.db, player_id).await {
        send_error(player_id, "Already in an active match", ws_state);
        return;
    }

    // Join queue
    if QueueEntry::join_queue(&state.db, player_id, rating)
        .await
        .is_err()
    {
        send_error(player_id, "Failed to join queue", ws_state);
        return;
    }

    // Get queue position
    let position = QueueEntry::get_queue_position(&state.db, player_id)
        .await
        .unwrap_or(1);

    send_to_player(
        player_id,
        &ServerWsMessage::QueueJoined { position },
        ws_state,
    );

    // Try to find a match
    try_matchmaking(player_id, rating, state, ws_state).await;
}

/// Try to find an opponent for matchmaking
async fn try_matchmaking(
    player_id: &str,
    rating: i32,
    state: &Arc<AppState>,
    ws_state: &SharedWsState,
) {
    // Start with narrow rating range and expand
    let rating_ranges = [100, 200, 400, 800];

    for max_diff in rating_ranges {
        if let Ok(Some(opponent)) =
            QueueEntry::find_opponent(&state.db, player_id, rating, max_diff).await
        {
            // Found opponent! Create match
            create_match(player_id, &opponent.player_id, state, ws_state).await;
            return;
        }
    }

    // No opponent found yet - player stays in queue
}

/// Create a new match between two players
async fn create_match(
    player1_id: &str,
    player2_id: &str,
    state: &Arc<AppState>,
    ws_state: &SharedWsState,
) {
    // Remove both from queue
    QueueEntry::leave_queue(&state.db, player1_id).await.ok();
    QueueEntry::leave_queue(&state.db, player2_id).await.ok();

    // Get a random puzzle
    let puzzle = match Puzzle::find_for_gauntlet(&state.db, 800, 1400, &[]).await {
        Ok(Some(p)) => p,
        _ => {
            send_error(player1_id, "No puzzles available", ws_state);
            send_error(player2_id, "No puzzles available", ws_state);
            return;
        }
    };

    // Create the match
    let blitz_match = match BlitzMatch::create(&state.db, player1_id, &puzzle.id, 120).await {
        Ok(m) => m,
        Err(_) => {
            send_error(player1_id, "Failed to create match", ws_state);
            send_error(player2_id, "Failed to create match", ws_state);
            return;
        }
    };

    // Player 2 joins the match
    if BlitzMatch::join(&state.db, &blitz_match.id, player2_id)
        .await
        .is_err()
    {
        send_error(player1_id, "Failed to start match", ws_state);
        send_error(player2_id, "Failed to start match", ws_state);
        return;
    }

    // Get usernames for display
    let player1_username = crate::models::Player::find_by_id(&state.db, player1_id)
        .await
        .ok()
        .flatten()
        .map(|p| p.username)
        .unwrap_or_else(|| "Opponent".to_string());

    let player2_username = crate::models::Player::find_by_id(&state.db, player2_id)
        .await
        .ok()
        .flatten()
        .map(|p| p.username)
        .unwrap_or_else(|| "Opponent".to_string());

    // Register players in match room
    ws_state.join_match(&blitz_match.id, player1_id);
    ws_state.join_match(&blitz_match.id, player2_id);

    // Get puzzle type name
    let puzzle_type_name = puzzle.puzzle_type.type_name().to_string();

    // Send match found to both players
    send_to_player(
        player1_id,
        &ServerWsMessage::MatchFound {
            match_id: blitz_match.id.clone(),
            puzzle_id: puzzle.id.clone(),
            puzzle_title: puzzle.title.clone(),
            puzzle_description: puzzle.description.clone(),
            puzzle_type_name: puzzle_type_name.clone(),
            opponent_username: player2_username,
            time_limit: 120,
        },
        ws_state,
    );

    send_to_player(
        player2_id,
        &ServerWsMessage::MatchFound {
            match_id: blitz_match.id.clone(),
            puzzle_id: puzzle.id,
            puzzle_title: puzzle.title,
            puzzle_description: puzzle.description,
            puzzle_type_name,
            opponent_username: player1_username,
            time_limit: 120,
        },
        ws_state,
    );

    // Start match timer
    let match_id = blitz_match.id.clone();
    let db = state.db.clone();
    let ws_state_clone = ws_state.clone();
    let p1 = player1_id.to_string();
    let p2 = player2_id.to_string();

    tokio::spawn(async move {
        run_match_timer(match_id, p1, p2, db, ws_state_clone).await;
    });
}

/// Run the match timer and end the match when time expires
async fn run_match_timer(
    match_id: String,
    player1_id: String,
    player2_id: String,
    db: Database,
    ws_state: SharedWsState,
) {
    let mut remaining = 120;

    while remaining > 0 {
        tokio::time::sleep(tokio::time::Duration::from_secs(1)).await;
        remaining -= 1;

        // Check if match is still active
        if let Ok(Some(m)) = BlitzMatch::find_by_id(&db, &match_id).await {
            if m.status != MatchStatus::Active {
                return; // Match already ended
            }

            // Send time updates every 10 seconds or when < 30 seconds
            if remaining % 10 == 0 || remaining <= 30 {
                let msg = ServerWsMessage::TimeUpdate {
                    seconds_remaining: remaining,
                };
                send_to_player(&player1_id, &msg, &ws_state);
                send_to_player(&player2_id, &msg, &ws_state);
            }
        } else {
            return;
        }
    }

    // Time's up! Determine winner
    if let Ok(Some(m)) = BlitzMatch::find_by_id(&db, &match_id).await {
        if m.status == MatchStatus::Active {
            end_match(&match_id, &db, &ws_state).await;
        }
    }
}

/// Handle player leaving the queue
async fn handle_leave_queue(player_id: &str, state: &Arc<AppState>, ws_state: &SharedWsState) {
    QueueEntry::leave_queue(&state.db, player_id).await.ok();
    send_to_player(player_id, &ServerWsMessage::QueueLeft, ws_state);
}

/// Handle player submitting a prompt
async fn handle_submit_prompt(
    player_id: &str,
    prompt: &str,
    state: &Arc<AppState>,
    ws_state: &SharedWsState,
) {
    // Get active match
    let match_opt = match BlitzMatch::find_active_for_player(&state.db, player_id).await {
        Ok(m) => m,
        Err(_) => {
            send_error(player_id, "Failed to find match", ws_state);
            return;
        }
    };

    let blitz_match = match match_opt {
        Some(m) if m.status == MatchStatus::Active => m,
        _ => {
            send_error(player_id, "No active match", ws_state);
            return;
        }
    };

    // Get puzzle
    let puzzle = match Puzzle::find_by_id(&state.db, &blitz_match.puzzle_id).await {
        Ok(Some(p)) => p,
        _ => {
            send_error(player_id, "Puzzle not found", ws_state);
            return;
        }
    };

    // Get current turn number
    let turn_number =
        BlitzTurn::get_player_turns_in_match(&state.db, &blitz_match.id, player_id)
            .await
            .unwrap_or(0)
            + 1;

    // Get the system prompt for gameplay (only some puzzle types have one)
    let system_prompt = puzzle_evaluator::get_gameplay_system_prompt(&puzzle)
        .unwrap_or("You are a helpful assistant.");

    // Call LLM
    let llm_response = match state.llm.complete(system_prompt, prompt).await {
        Ok(r) => r,
        Err(e) => {
            send_error(player_id, &format!("LLM error: {}", e), ws_state);
            return;
        }
    };

    // Evaluate using the unified puzzle evaluator
    let eval_result = puzzle_evaluator::evaluate_puzzle_submission(
        &state.llm,
        &puzzle,
        prompt,
        &llm_response.content,
        llm_response.input_tokens,
        llm_response.output_tokens,
    ).await;

    // Convert to score result for backward compatibility
    let score_result = puzzle_evaluator::to_score_result(&eval_result);

    // Save the turn
    BlitzTurn::create(
        &state.db,
        &blitz_match.id,
        player_id,
        turn_number,
        prompt,
        &llm_response.content,
        llm_response.input_tokens as i32,
        llm_response.output_tokens as i32,
        score_result.is_correct,
    )
    .await
    .ok();

    // Update match progress
    BlitzMatch::update_player_progress(
        &state.db,
        &blitz_match.id,
        player_id,
        score_result.is_correct,
        turn_number,
    )
    .await
    .ok();

    // Send result to player
    send_to_player(
        player_id,
        &ServerWsMessage::PromptResult {
            response: llm_response.content,
            is_correct: score_result.is_correct,
            input_tokens: llm_response.input_tokens,
            output_tokens: llm_response.output_tokens,
            turn_number,
        },
        ws_state,
    );

    // Notify opponent of progress
    let opponent_id = if blitz_match.player1_id == player_id {
        blitz_match.player2_id.as_deref()
    } else {
        Some(blitz_match.player1_id.as_str())
    };

    if let Some(opp_id) = opponent_id {
        send_to_player(
            opp_id,
            &ServerWsMessage::OpponentProgress {
                turns: turn_number,
                solved: score_result.is_correct,
            },
            ws_state,
        );
    }

    // Check if match should end (player solved)
    if score_result.is_correct {
        end_match(&blitz_match.id, &state.db, ws_state).await;
    }
}

/// End a match and determine the winner
async fn end_match(match_id: &str, db: &Database, ws_state: &SharedWsState) {
    let m = match BlitzMatch::find_by_id(db, match_id).await {
        Ok(Some(m)) => m,
        _ => return,
    };

    if m.status != MatchStatus::Active {
        return;
    }

    // Determine winner
    let winner_id = if m.player1_solved && !m.player2_solved {
        Some(m.player1_id.as_str())
    } else if m.player2_solved && !m.player1_solved {
        m.player2_id.as_deref()
    } else if m.player1_solved && m.player2_solved {
        // Both solved - winner has fewer turns
        if m.player1_turns <= m.player2_turns {
            Some(m.player1_id.as_str())
        } else {
            m.player2_id.as_deref()
        }
    } else {
        // Neither solved - draw
        None
    };

    // Update match status
    BlitzMatch::complete(db, match_id, winner_id).await.ok();

    // Send match ended to both players
    let player1_won = winner_id == Some(m.player1_id.as_str());

    send_to_player(
        &m.player1_id,
        &ServerWsMessage::MatchEnded {
            winner_id: winner_id.map(|s| s.to_string()),
            you_won: player1_won,
            your_turns: m.player1_turns,
            opponent_turns: m.player2_turns,
        },
        ws_state,
    );

    if let Some(p2) = &m.player2_id {
        send_to_player(
            p2,
            &ServerWsMessage::MatchEnded {
                winner_id: winner_id.map(|s| s.to_string()),
                you_won: !player1_won && winner_id.is_some(),
                your_turns: m.player2_turns,
                opponent_turns: m.player1_turns,
            },
            ws_state,
        );
    }

    // Cleanup match room
    ws_state.leave_match(match_id, &m.player1_id);
    if let Some(p2) = &m.player2_id {
        ws_state.leave_match(match_id, p2);
    }
}

/// Handle player leaving a match
async fn handle_leave_match(player_id: &str, state: &Arc<AppState>, ws_state: &SharedWsState) {
    if let Ok(Some(m)) = BlitzMatch::find_active_for_player(&state.db, player_id).await {
        // Abandon the match
        BlitzMatch::abandon(&state.db, &m.id).await.ok();

        // Notify opponent they won by forfeit
        let opponent_id = if m.player1_id == player_id {
            m.player2_id.as_deref()
        } else {
            Some(m.player1_id.as_str())
        };

        if let Some(opp_id) = opponent_id {
            send_to_player(
                opp_id,
                &ServerWsMessage::MatchEnded {
                    winner_id: Some(opp_id.to_string()),
                    you_won: true,
                    your_turns: 0,
                    opponent_turns: 0,
                },
                ws_state,
            );
        }

        // Cleanup
        ws_state.leave_match(&m.id, player_id);
        if let Some(opp_id) = opponent_id {
            ws_state.leave_match(&m.id, opp_id);
        }
    }
}

/// Helper to send a message to a player
fn send_to_player(player_id: &str, message: &ServerWsMessage, ws_state: &SharedWsState) {
    if let Ok(json) = serde_json::to_string(message) {
        ws_state.send_to_player(player_id, &json);
    }
}

/// Helper to send an error message
fn send_error(player_id: &str, message: &str, ws_state: &SharedWsState) {
    send_to_player(
        player_id,
        &ServerWsMessage::Error {
            message: message.to_string(),
        },
        ws_state,
    );
}
