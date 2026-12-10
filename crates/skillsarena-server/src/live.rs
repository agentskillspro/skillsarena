//! Head-to-head: two people get the same challenge and a clock, and write
//! the best skill they can. Submit as often as you like; your best run counts.
//! When the clock runs out (or both lock in) the better best wins.
//!
//! Internal arenas are small, so nobody waits forever: after a short wait you
//! can play a *ghost*, someone's best stored run on the challenge. Ghost
//! matches are unrated.
//!
//! State is in memory (one replica); matches are recorded in `live_matches`.

use crate::auth::Caller;
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::jobs::RunEvent;
use crate::state::AppState;
use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::HeaderMap;
use axum::response::Response;
use dashmap::DashMap;
use rand::seq::IndexedRandom;
use serde::Deserialize;
use serde_json::{Value, json};
use skillsarena_core::challenge::Mode;
use skillsarena_core::elo::Outcome;
use sqlx::Row;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

/// How long before a ghost is offered.
const GHOST_AFTER: Duration = Duration::from_secs(20);

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ClientMsg {
    JoinQueue {
        #[serde(default = "yes")]
        ghost_ok: bool,
    },
    LeaveQueue,
    Submit {
        skill_md: String,
    },
    LockIn,
    Leave,
}

fn yes() -> bool {
    true
}

struct Waiting {
    user_id: String,
    rating: i64,
    joined: Instant,
    ghost_ok: bool,
}

#[derive(Clone)]
struct Side {
    user_id: String,
    handle: String,
    best: i64,
    attempts: u32,
    locked: bool,
}

struct Match {
    challenge_id: String,
    a: Side,
    /// `None` for a ghost match.
    b: Option<Side>,
    ghost: Option<(String, i64)>, // (label, points)
    ends_at: Instant,
    ends_at_ms: i64,
}

#[derive(Default)]
pub struct LiveHub {
    conns: DashMap<String, mpsc::UnboundedSender<Value>>,
    queue: Mutex<Vec<Waiting>>,
    matches: DashMap<String, Match>,
    by_user: DashMap<String, String>,
}

impl LiveHub {
    fn send(&self, user_id: &str, msg: Value) {
        if let Some(tx) = self.conns.get(user_id) {
            let _ = tx.send(msg);
        }
    }

    pub fn queue_len(&self) -> usize {
        self.queue.lock().unwrap().len()
    }

    pub fn active_matches(&self) -> usize {
        self.matches.len()
    }
}

fn unix_ms(at: Instant) -> i64 {
    let delta = at.saturating_duration_since(Instant::now());
    chrono::Utc::now().timestamp_millis() + delta.as_millis() as i64
}

/// Public view of a challenge for a match (visible tasks only).
pub fn challenge_view(c: &skillsarena_core::Challenge) -> Value {
    json!({
        "id": c.global_id(),
        "title": c.spec.title,
        "difficulty": c.spec.difficulty,
        "brief": c.brief,
        "starter": c.starter_skill(),
        "budget": c.spec.budget,
        "competencies": c.spec.competencies,
        "tasks": c.spec.tasks.iter().filter(|t| !t.hidden).map(|t| json!({"id": t.id, "prompt": t.prompt, "files": t.files})).collect::<Vec<_>>(),
        "hidden_tasks": c.spec.tasks.iter().filter(|t| t.hidden).count(),
    })
}

/// `GET /v1/live/ws`
pub async fn ws(
    State(state): State<AppState>,
    caller: Caller,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> ApiResult<Response> {
    // Browsers don't apply CORS to WebSockets: check the origin ourselves.
    if state.cfg.auth_mode == crate::config::AuthMode::Connected {
        let origin = headers
            .get("origin")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if origin.trim_end_matches('/') != state.cfg.origin() {
            return Err(ApiError::forbidden("cross-site WebSocket refused"));
        }
    }
    Ok(upgrade.on_upgrade(move |socket| session(state, caller, socket)))
}

async fn session(state: AppState, caller: Caller, socket: WebSocket) {
    use futures::{SinkExt, StreamExt};
    let (mut sink, mut stream) = socket.split();
    let (tx, mut rx) = mpsc::unbounded_channel::<Value>();
    let hub = state.live.clone();
    hub.conns.insert(caller.user_id.clone(), tx.clone());
    let _ = tx.send(json!({"type": "hello", "handle": caller.handle}));
    // Reconnecting mid-match: resend it.
    if let Some(mid) = hub.by_user.get(&caller.user_id).map(|m| m.clone()) {
        send_match_found(&state, &mid, &caller.user_id);
    }
    let writer = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            if sink.send(Message::Text(msg.to_string())).await.is_err() {
                break;
            }
        }
    });
    while let Some(Ok(msg)) = stream.next().await {
        let Message::Text(text) = msg else { continue };
        let reply = match serde_json::from_str::<ClientMsg>(&text) {
            Ok(m) => handle(&state, &caller, m).await,
            Err(e) => Err(format!("bad message: {e}")),
        };
        if let Err(e) = reply {
            let _ = tx.send(json!({"type": "error", "message": e}));
        }
    }
    hub.conns.remove(&caller.user_id);
    hub.queue
        .lock()
        .unwrap()
        .retain(|w| w.user_id != caller.user_id);
    writer.abort();
}

async fn handle(state: &AppState, caller: &Caller, msg: ClientMsg) -> Result<(), String> {
    let hub = &state.live;
    match msg {
        ClientMsg::JoinQueue { ghost_ok } => {
            if hub.by_user.contains_key(&caller.user_id) {
                return Err("you're already in a match".into());
            }
            let r = crate::ratings::get(&state.db, "user", &caller.user_id, "live")
                .await
                .map_err(|e| e.to_string())?;
            let mut q = hub.queue.lock().unwrap();
            q.retain(|w| w.user_id != caller.user_id);
            q.push(Waiting {
                user_id: caller.user_id.clone(),
                rating: r.rating,
                joined: Instant::now(),
                ghost_ok,
            });
            let pos = q.len();
            drop(q);
            hub.send(&caller.user_id, json!({"type": "queued", "position": pos, "ghost_after_secs": GHOST_AFTER.as_secs()}));
            Ok(())
        }
        ClientMsg::LeaveQueue => {
            hub.queue
                .lock()
                .unwrap()
                .retain(|w| w.user_id != caller.user_id);
            hub.send(&caller.user_id, json!({"type": "left_queue"}));
            Ok(())
        }
        ClientMsg::Submit { skill_md } => {
            let mid = hub
                .by_user
                .get(&caller.user_id)
                .map(|m| m.clone())
                .ok_or("you're not in a match")?;
            let (challenge_id, over) = {
                let m = hub.matches.get(&mid).ok_or("the match is over")?;
                (m.challenge_id.clone(), Instant::now() >= m.ends_at)
            };
            if over {
                return Err("time's up".into());
            }
            let run_id = crate::api::runs::submit(
                state,
                caller,
                &challenge_id,
                &skill_md,
                "live",
                Some(mid.clone()),
            )
            .await
            .map_err(|e| e.message)?;
            if let Some(mut m) = hub.matches.get_mut(&mid) {
                let side = if m.a.user_id == caller.user_id {
                    Some(&mut m.a)
                } else {
                    m.b.as_mut()
                };
                if let Some(s) = side {
                    s.attempts += 1;
                }
            }
            hub.send(
                &caller.user_id,
                json!({"type": "run_started", "run_id": run_id}),
            );
            Ok(())
        }
        ClientMsg::LockIn => {
            let mid = hub
                .by_user
                .get(&caller.user_id)
                .map(|m| m.clone())
                .ok_or("you're not in a match")?;
            let done = {
                let mut m = hub.matches.get_mut(&mid).ok_or("the match is over")?;
                if m.a.user_id == caller.user_id {
                    m.a.locked = true;
                } else if let Some(b) = m.b.as_mut() {
                    b.locked = true;
                }
                m.a.locked && m.b.as_ref().is_none_or(|b| b.locked)
            };
            if done {
                finish(state, &mid).await;
            }
            Ok(())
        }
        ClientMsg::Leave => {
            if let Some(mid) = hub.by_user.get(&caller.user_id).map(|m| m.clone()) {
                // Leaving forfeits: you're out, the clock decides the rest.
                if let Some(mut m) = hub.matches.get_mut(&mid) {
                    if m.a.user_id == caller.user_id {
                        m.a.locked = true;
                    } else if let Some(b) = m.b.as_mut() {
                        b.locked = true;
                    }
                }
                finish(state, &mid).await;
            }
            Ok(())
        }
    }
}

fn send_match_found(state: &AppState, mid: &str, user_id: &str) {
    let hub = &state.live;
    let Some(m) = hub.matches.get(mid) else {
        return;
    };
    let challenges = state.challenges();
    let Some(c) = challenges.get(&m.challenge_id) else {
        return;
    };
    let (me, opp) = if m.a.user_id == user_id {
        (Some(&m.a), m.b.as_ref())
    } else {
        (m.b.as_ref(), Some(&m.a))
    };
    let opponent = match (opp, &m.ghost) {
        (Some(o), _) => json!({"handle": o.handle, "ghost": false}),
        (None, Some((label, _))) => json!({"handle": label, "ghost": true}),
        _ => json!(null),
    };
    hub.send(
        user_id,
        json!({
            "type": "match_found",
            "match_id": mid,
            "challenge": challenge_view(c),
            "opponent": opponent,
            "ends_at_ms": m.ends_at_ms,
            "your_best": me.map(|s| s.best),
        }),
    );
}

async fn playable_live(state: &AppState) -> Vec<String> {
    let challenges = state.challenges();
    challenges
        .in_mode(Mode::Live)
        .filter(|c| !c.needs_agent() && state.runners.can_play(c))
        .map(|c| c.global_id())
        .collect()
}

async fn create_match(
    state: &AppState,
    a: &str,
    b: Option<&str>,
    challenge_id: String,
    ghost: Option<(String, i64, String)>,
) -> anyhow::Result<()> {
    let handle = |uid: &str| {
        let uid = uid.to_string();
        let pool = state.db.clone();
        async move {
            sqlx::query_scalar::<_, String>("SELECT handle FROM users WHERE id = $1")
                .bind(uid)
                .fetch_one(&pool)
                .await
        }
    };
    let dur = Duration::from_secs(state.cfg.live_minutes as u64 * 60);
    let ends_at = Instant::now() + dur;
    let mid = db::id("lvm");
    let side = |uid: &str, handle: String| Side {
        user_id: uid.into(),
        handle,
        best: 0,
        attempts: 0,
        locked: false,
    };
    let a_side = side(a, handle(a).await?);
    let b_side = match b {
        Some(b) => Some(side(b, handle(b).await?)),
        None => None,
    };
    sqlx::query("INSERT INTO live_matches (id, challenge_id, player_a, player_b, ghost_run, status, started_at, ends_at) VALUES ($1, $2, $3, $4, $5, 'active', $6, $7)")
        .bind(&mid)
        .bind(&challenge_id)
        .bind(a)
        .bind(b)
        .bind(ghost.as_ref().map(|g| g.2.clone()))
        .bind(db::now())
        .bind(db::in_secs(dur.as_secs() as i64))
        .execute(&state.db)
        .await?;
    let hub = &state.live;
    hub.matches.insert(
        mid.clone(),
        Match {
            challenge_id,
            a: a_side,
            b: b_side,
            ghost: ghost.map(|g| (g.0, g.1)),
            ends_at,
            ends_at_ms: unix_ms(ends_at),
        },
    );
    hub.by_user.insert(a.to_string(), mid.clone());
    send_match_found(state, &mid, a);
    if let Some(b) = b {
        hub.by_user.insert(b.to_string(), mid.clone());
        send_match_found(state, &mid, b);
    }
    Ok(())
}

/// A ghost for a challenge: someone else's best scored run on it.
async fn ghost_for(
    state: &AppState,
    user_id: &str,
    challenges: &[String],
) -> Option<(String, String, i64, String)> {
    let mut options = Vec::new();
    for cid in challenges {
        let row = sqlx::query(
            "SELECT r.id, r.points, u.handle FROM runs r JOIN users u ON u.id = r.user_id
             WHERE r.challenge_id = $1 AND r.outcome = 'scored' AND r.user_id <> $2 AND r.kind <> 'showdown'
             ORDER BY r.points DESC LIMIT 1",
        )
        .bind(cid)
        .bind(user_id)
        .fetch_optional(&state.db)
        .await
        .ok()
        .flatten();
        if let Some(r) = row {
            options.push((
                cid.clone(),
                r.get::<String, _>("id"),
                r.get::<Option<i64>, _>("points").unwrap_or(0),
                r.get::<String, _>("handle"),
            ));
        }
    }
    let (cid, run, points, handle) = options.choose(&mut rand::rng())?.clone();
    Some((cid, format!("@{handle} (ghost)"), points, run))
}

/// Background loop: pair the queue, offer ghosts, end matches on time, and
/// fold finished runs into matches.
pub fn spawn(state: AppState) {
    let mut events = state.events.subscribe();
    let s2 = state.clone();
    tokio::spawn(async move {
        while let Ok(ev) = events.recv().await {
            if ev.kind == "live" {
                on_run(&s2, ev);
            }
        }
    });
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(2));
        loop {
            tick.tick().await;
            if let Err(e) = step(&state).await {
                tracing::warn!(error = %e, "live matchmaking step failed");
            }
        }
    });
}

fn on_run(state: &AppState, ev: RunEvent) {
    let hub = &state.live;
    let (Some(mid), Some(uid)) = (ev.context.clone(), ev.user_id.clone()) else {
        return;
    };
    let points = if ev.outcome.as_deref() == Some("scored") {
        ev.points.unwrap_or(0)
    } else {
        0
    };
    let mut notify_opp = None;
    if let Some(mut m) = hub.matches.get_mut(&mid) {
        let opp_id = if m.a.user_id == uid {
            m.b.as_ref().map(|b| b.user_id.clone())
        } else {
            Some(m.a.user_id.clone())
        };
        let side = if m.a.user_id == uid {
            Some(&mut m.a)
        } else {
            m.b.as_mut()
        };
        if let Some(s) = side {
            s.best = s.best.max(points);
            notify_opp = opp_id.map(|o| (o, s.attempts, s.best));
        }
    }
    hub.send(&uid, json!({"type": "run_result", "run_id": ev.run_id, "outcome": ev.outcome, "points": ev.points}));
    if let Some((opp, attempts, best)) = notify_opp {
        hub.send(
            &opp,
            json!({"type": "opponent_progress", "attempts": attempts, "best": best}),
        );
    }
}

async fn step(state: &AppState) -> anyhow::Result<()> {
    let hub = &state.live;
    // End matches whose time is up.
    let due: Vec<String> = hub
        .matches
        .iter()
        .filter(|m| Instant::now() >= m.ends_at)
        .map(|m| m.key().clone())
        .collect();
    for mid in due {
        finish(state, &mid).await;
    }
    let pool = playable_live(state).await;
    if pool.is_empty() {
        return Ok(());
    }
    // Pair people whose ratings are close; the window widens as they wait.
    let pairs = {
        let mut q = hub.queue.lock().unwrap();
        let mut pairs = Vec::new();
        let mut i = 0;
        while i < q.len() {
            let window = 100 + 50 * q[i].joined.elapsed().as_secs() as i64 / 5;
            if let Some(j) = (i + 1..q.len()).find(|&j| {
                (q[i].rating - q[j].rating).abs()
                    <= window.max(100 + 50 * q[j].joined.elapsed().as_secs() as i64 / 5)
            }) {
                let b = q.remove(j);
                let a = q.remove(i);
                pairs.push((a.user_id, Some(b.user_id)));
            } else {
                i += 1;
            }
        }
        // Ghosts for whoever has waited long enough.
        let ghosts: Vec<String> = q
            .iter()
            .filter(|w| w.ghost_ok && w.joined.elapsed() >= GHOST_AFTER)
            .map(|w| w.user_id.clone())
            .collect();
        q.retain(|w| !ghosts.contains(&w.user_id));
        pairs.extend(ghosts.into_iter().map(|g| (g, None)));
        pairs
    };
    for (a, b) in pairs {
        match b {
            Some(b) => {
                let cid = pool.choose(&mut rand::rng()).cloned().expect("non-empty");
                create_match(state, &a, Some(&b), cid, None).await?;
            }
            None => match ghost_for(state, &a, &pool).await {
                Some((cid, label, points, run)) => create_match(state, &a, None, cid, Some((label, points, run))).await?,
                None => hub.send(&a, json!({"type": "no_opponent", "message": "nobody's around and there are no ghosts yet. Play a Daily or Ladder challenge first, then come back."})),
            },
        }
    }
    Ok(())
}

async fn finish(state: &AppState, mid: &str) {
    let hub = &state.live;
    let Some((_, m)) = hub.matches.remove(mid) else {
        return;
    };
    hub.by_user.remove(&m.a.user_id);
    if let Some(b) = &m.b {
        hub.by_user.remove(&b.user_id);
    }
    let b_best =
        m.b.as_ref()
            .map(|b| b.best)
            .or(m.ghost.as_ref().map(|g| g.1))
            .unwrap_or(0);
    let outcome = Outcome::compare(m.a.best as f64, b_best as f64, 0.0);
    let winner = match outcome {
        Outcome::AWins => "a",
        Outcome::BWins => "b",
        Outcome::Draw => "draw",
    };
    let mut deltas = (0, 0);
    if let Some(b) = &m.b {
        match crate::ratings::pairwise(
            &state.db,
            "user",
            &m.a.user_id,
            &b.user_id,
            "live",
            outcome,
            mid,
        )
        .await
        {
            Ok(d) => deltas = d,
            Err(e) => tracing::warn!(error = %e, "live rating update failed"),
        }
    }
    let _ = sqlx::query("UPDATE live_matches SET status = 'done', best_a = $1, best_b = $2, winner = $3, ended_at = $4 WHERE id = $5")
        .bind(m.a.best)
        .bind(b_best)
        .bind(winner)
        .bind(db::now())
        .bind(mid)
        .execute(&state.db)
        .await;
    let result = |me_a: bool| match (outcome, me_a) {
        (Outcome::Draw, _) => "draw",
        (Outcome::AWins, true) | (Outcome::BWins, false) => "won",
        _ => "lost",
    };
    hub.send(&m.a.user_id, json!({"type": "match_ended", "result": result(true), "your_best": m.a.best, "opponent_best": b_best, "rating_delta": deltas.0, "rated": m.b.is_some()}));
    if let Some(b) = &m.b {
        hub.send(&b.user_id, json!({"type": "match_ended", "result": result(false), "your_best": b.best, "opponent_best": m.a.best, "rating_delta": deltas.1, "rated": true}));
    }
}

/// `GET /v1/live` — queue size, live leaderboard and recent matches.
pub async fn overview(State(state): State<AppState>) -> ApiResult<axum::Json<Value>> {
    let leaders = sqlx::query("SELECT u.handle, r.rating, r.games, r.wins FROM ratings r JOIN users u ON u.id = r.subject_id WHERE r.subject_type = 'user' AND r.arena = 'live' ORDER BY r.rating DESC LIMIT 50")
        .fetch_all(&state.db)
        .await?;
    let recent = sqlx::query(
        "SELECT m.id, m.challenge_id, ua.handle AS a, ub.handle AS b, m.best_a, m.best_b, m.winner, m.ended_at FROM live_matches m
         JOIN users ua ON ua.id = m.player_a LEFT JOIN users ub ON ub.id = m.player_b WHERE m.status = 'done' ORDER BY m.ended_at DESC LIMIT 20",
    )
    .fetch_all(&state.db)
    .await?;
    let mut tiers: HashMap<i64, &str> = HashMap::new();
    let leaders: Vec<Value> = leaders
        .iter()
        .map(|r| {
            let rating: i64 = r.get("rating");
            let tier = *tiers.entry(rating).or_insert(skillsarena_core::elo::tier(rating as i32).name);
            json!({"handle": r.get::<String, _>("handle"), "rating": rating, "tier": tier, "games": r.get::<i64, _>("games"), "wins": r.get::<i64, _>("wins")})
        })
        .collect();
    let recent: Vec<Value> = recent
        .iter()
        .map(|r| {
            json!({"id": r.get::<String, _>("id"), "challenge_id": r.get::<String, _>("challenge_id"), "a": r.get::<String, _>("a"), "b": r.get::<Option<String>, _>("b"),
                   "best_a": r.get::<Option<i64>, _>("best_a"), "best_b": r.get::<Option<i64>, _>("best_b"), "winner": r.get::<Option<String>, _>("winner"), "ended_at": r.get::<Option<String>, _>("ended_at")})
        })
        .collect();
    Ok(axum::Json(
        json!({"queue": state.live.queue_len(), "active_matches": state.live.active_matches(), "minutes": state.cfg.live_minutes, "leaderboard": leaders, "recent": recent}),
    ))
}
