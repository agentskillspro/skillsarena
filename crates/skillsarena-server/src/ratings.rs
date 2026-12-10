//! Reading and writing Elo ratings.

use crate::db::{self, Pool};
use skillsarena_core::elo::{self, Outcome};
use sqlx::Row;

#[derive(Debug, Clone, serde::Serialize)]
pub struct Rating {
    pub rating: i64,
    pub games: i64,
    pub wins: i64,
    pub losses: i64,
    pub draws: i64,
    pub peak: i64,
}

impl Default for Rating {
    fn default() -> Self {
        let r = elo::INITIAL_RATING as i64;
        Self {
            rating: r,
            games: 0,
            wins: 0,
            losses: 0,
            draws: 0,
            peak: r,
        }
    }
}

pub async fn get(
    pool: &Pool,
    subject_type: &str,
    subject_id: &str,
    arena: &str,
) -> anyhow::Result<Rating> {
    let row = sqlx::query("SELECT rating, games, wins, losses, draws, peak FROM ratings WHERE subject_type = $1 AND subject_id = $2 AND arena = $3")
        .bind(subject_type)
        .bind(subject_id)
        .bind(arena)
        .fetch_optional(pool)
        .await?;
    Ok(row
        .map(|r| Rating {
            rating: r.get("rating"),
            games: r.get("games"),
            wins: r.get("wins"),
            losses: r.get("losses"),
            draws: r.get("draws"),
            peak: r.get("peak"),
        })
        .unwrap_or_default())
}

/// A rating change: the new rating, the delta, and the result from this
/// subject's side (1 win, 0.5 draw, 0 loss).
#[derive(Debug, Clone, Copy)]
pub struct Change {
    pub rating: i32,
    pub delta: i32,
    pub result: f64,
}

/// Store a rating change.
pub async fn apply(
    pool: &Pool,
    subject_type: &str,
    subject_id: &str,
    arena: &str,
    change: Change,
    source: &str,
) -> anyhow::Result<()> {
    let Change {
        rating: new_rating,
        delta,
        result,
    } = change;
    let (w, l, d) = if result > 0.5 {
        (1, 0, 0)
    } else if result < 0.5 {
        (0, 1, 0)
    } else {
        (0, 0, 1)
    };
    let now = db::now();
    sqlx::query(
        "INSERT INTO ratings (subject_type, subject_id, arena, rating, games, wins, losses, draws, peak, updated_at)
         VALUES ($1, $2, $3, $4, 1, $5, $6, $7, $4, $8)
         ON CONFLICT (subject_type, subject_id, arena) DO UPDATE SET rating = $4, games = ratings.games + 1,
           wins = ratings.wins + $5, losses = ratings.losses + $6, draws = ratings.draws + $7,
           peak = CASE WHEN ratings.peak > $4 THEN ratings.peak ELSE $4 END, updated_at = $8",
    )
    .bind(subject_type)
    .bind(subject_id)
    .bind(arena)
    .bind(new_rating as i64)
    .bind(w as i64)
    .bind(l as i64)
    .bind(d as i64)
    .bind(&now)
    .execute(pool)
    .await?;
    sqlx::query("INSERT INTO rating_events (id, subject_type, subject_id, arena, source, delta, rating_after, at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)")
        .bind(db::id("rte"))
        .bind(subject_type)
        .bind(subject_id)
        .bind(arena)
        .bind(source)
        .bind(delta as i64)
        .bind(new_rating as i64)
        .bind(&now)
        .execute(pool)
        .await?;
    Ok(())
}

/// A pairwise game between two subjects of the same type in one arena.
pub async fn pairwise(
    pool: &Pool,
    subject_type: &str,
    a: &str,
    b: &str,
    arena: &str,
    outcome: Outcome,
    source: &str,
) -> anyhow::Result<(i32, i32)> {
    let ra = get(pool, subject_type, a, arena).await?;
    let rb = get(pool, subject_type, b, arena).await?;
    let ((na, da), (nb, db_)) = elo::pairwise(
        ra.rating as i32,
        ra.games,
        rb.rating as i32,
        rb.games,
        outcome,
    );
    let sa = match outcome {
        Outcome::AWins => 1.0,
        Outcome::BWins => 0.0,
        Outcome::Draw => 0.5,
    };
    apply(
        pool,
        subject_type,
        a,
        arena,
        Change {
            rating: na,
            delta: da,
            result: sa,
        },
        source,
    )
    .await?;
    apply(
        pool,
        subject_type,
        b,
        arena,
        Change {
            rating: nb,
            delta: db_,
            result: 1.0 - sa,
        },
        source,
    )
    .await?;
    Ok((da, db_))
}
