//! Daily token budgets, per person and for the whole instance, so a busy
//! week can't produce a surprise model bill.

use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;

async fn used(state: &AppState, user: &str) -> ApiResult<u64> {
    let n: Option<i64> =
        sqlx::query_scalar("SELECT tokens FROM token_usage WHERE day = $1 AND user_id = $2")
            .bind(db::today())
            .bind(user)
            .fetch_optional(&state.db)
            .await?;
    Ok(n.unwrap_or(0).max(0) as u64)
}

/// Refuse new runs once today's budget is spent.
pub async fn check(state: &AppState, user_id: &str) -> ApiResult<()> {
    if let Some(limit) = state.cfg.tokens_per_day
        && used(state, "*").await? >= limit
    {
        return Err(ApiError::too_many(
            "this arena has used today's model budget; runs resume tomorrow (UTC)",
        ));
    }
    if let Some(limit) = state.cfg.tokens_per_user_per_day
        && used(state, user_id).await? >= limit
    {
        return Err(ApiError::too_many(
            "you've used today's model budget; come back tomorrow (UTC)",
        ));
    }
    Ok(())
}

/// Add tokens to today's totals.
pub async fn record(state: &AppState, user_id: Option<&str>, tokens: u64) -> anyhow::Result<()> {
    let day = db::today();
    let mut who = vec!["*".to_string()];
    who.extend(user_id.map(str::to_string));
    for u in who {
        sqlx::query("INSERT INTO token_usage (day, user_id, tokens) VALUES ($1, $2, $3) ON CONFLICT (day, user_id) DO UPDATE SET tokens = token_usage.tokens + $3")
            .bind(&day)
            .bind(&u)
            .bind(tokens as i64)
            .execute(&state.db)
            .await?;
    }
    Ok(())
}
