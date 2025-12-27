pub mod blitz;

use dashmap::DashMap;
use std::sync::Arc;
use tokio::sync::mpsc;

/// Message that can be sent to a connected client
#[derive(Debug, Clone)]
pub struct ClientMessage {
    pub payload: String,
}

/// Represents a connected WebSocket client
pub struct ConnectedClient {
    pub player_id: String,
    pub sender: mpsc::UnboundedSender<ClientMessage>,
}

/// Global state for WebSocket connections
pub struct WsState {
    /// Map of player_id -> sender channel
    pub clients: DashMap<String, mpsc::UnboundedSender<ClientMessage>>,
    /// Map of match_id -> list of player_ids in that match
    pub match_players: DashMap<String, Vec<String>>,
}

impl WsState {
    pub fn new() -> Self {
        Self {
            clients: DashMap::new(),
            match_players: DashMap::new(),
        }
    }

    /// Register a new client connection
    pub fn register(&self, player_id: &str, sender: mpsc::UnboundedSender<ClientMessage>) {
        self.clients.insert(player_id.to_string(), sender);
    }

    /// Unregister a client connection
    pub fn unregister(&self, player_id: &str) {
        self.clients.remove(player_id);
    }

    /// Send a message to a specific player
    pub fn send_to_player(&self, player_id: &str, message: &str) {
        if let Some(sender) = self.clients.get(player_id) {
            let _ = sender.send(ClientMessage {
                payload: message.to_string(),
            });
        }
    }

    /// Send a message to all players in a match
    pub fn send_to_match(&self, match_id: &str, message: &str) {
        if let Some(players) = self.match_players.get(match_id) {
            for player_id in players.iter() {
                self.send_to_player(player_id, message);
            }
        }
    }

    /// Add a player to a match room
    pub fn join_match(&self, match_id: &str, player_id: &str) {
        self.match_players
            .entry(match_id.to_string())
            .or_insert_with(Vec::new)
            .push(player_id.to_string());
    }

    /// Remove a player from a match room
    pub fn leave_match(&self, match_id: &str, player_id: &str) {
        if let Some(mut players) = self.match_players.get_mut(match_id) {
            players.retain(|p| p != player_id);
        }
    }

    /// Check if a player is connected
    pub fn is_connected(&self, player_id: &str) -> bool {
        self.clients.contains_key(player_id)
    }
}

impl Default for WsState {
    fn default() -> Self {
        Self::new()
    }
}

pub type SharedWsState = Arc<WsState>;
