use axum::{
    extract::{Extension, Query, State},
    response::Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;

use arrow_common::cache;
use crate::{middleware::auth::AuthUser, state::AppState};

#[derive(Deserialize)]
pub struct HistoryQuery {
    pub period: Option<String>, // "7d" | "30d" | "90d" | "1y" | "all"
}

pub async fn get_portfolio(
    Extension(auth): Extension<AuthUser>,
    State(state): State<Arc<AppState>>,
) -> Json<Value> {
    let cache_key = cache::portfolio_key(&auth.user_id.to_string());
    let mut c     = cache::Cache::new(state.redis.clone());

    if let Ok(Some(cached)) = c.get::<Value>(&cache_key).await {
        return Json(cached);
    }

    // Compute from latest balance snapshots across all wallets
    let portfolio = compute_portfolio(&state, auth.user_id).await;
    let _ = c.set(&cache_key, &portfolio, Duration::from_secs(60)).await;

    Json(portfolio)
}

pub async fn get_portfolio_history(
    Extension(auth): Extension<AuthUser>,
    State(state): State<Arc<AppState>>,
    Query(query): Query<HistoryQuery>,
) -> Json<Value> {
    let period   = query.period.as_deref().unwrap_or("30d");
    let interval = match period {
        "7d"  => ("7 days",  "1 hour"),
        "30d" => ("30 days", "1 day"),
        "90d" => ("90 days", "1 day"),
        "1y"  => ("1 year",  "1 week"),
        _     => ("30 days", "1 day"),
    };

    // TimescaleDB continuous aggregate query
    let rows = sqlx::query!(
        r#"
        SELECT
            time_bucket($1::interval, snapshot_at) AS bucket,
            AVG(total_usd_value)                   AS avg_usd,
            MAX(total_usd_value)                   AS max_usd,
            MIN(total_usd_value)                   AS min_usd
        FROM portfolio_snapshots
        WHERE profile_id = $2
          AND snapshot_at > NOW() - $3::interval
        GROUP BY bucket
        ORDER BY bucket ASC
        "#,
        interval.1,
        auth.user_id,
        interval.0,
    )
    .fetch_all(&state.db_read)
    .await
    .unwrap_or_default();

    Json(json!({
        "profile_id": auth.user_id,
        "period":     period,
        "data":       rows,
    }))
}

pub async fn get_pnl(
    Extension(auth): Extension<AuthUser>,
    State(state): State<Arc<AppState>>,
) -> Json<Value> {
    // PnL is expensive to compute — always read from pre-computed snapshot
    let row = sqlx::query!(
        r#"
        SELECT total_usd_value, breakdown, snapshot_at
        FROM portfolio_snapshots
        WHERE profile_id = $1
        ORDER BY snapshot_at DESC
        LIMIT 1
        "#,
        auth.user_id,
    )
    .fetch_optional(&state.db_read)
    .await
    .unwrap_or(None);

    Json(json!({
        "profile_id": auth.user_id,
        "snapshot":   row,
        "note":       "Full PnL computation available in Phase 2"
    }))
}

pub async fn get_behavior(
    Extension(auth): Extension<AuthUser>,
    State(state): State<Arc<AppState>>,
) -> Json<Value> {
    // Wallet behavior analytics: tx frequency, dex usage, NFT activity, etc.
    let stats = sqlx::query!(
        r#"
        SELECT
            COUNT(*)                                                    AS total_txns,
            COUNT(*) FILTER (WHERE tx_type = 'SWAP')                   AS swap_count,
            COUNT(*) FILTER (WHERE tx_type LIKE 'NFT_%')               AS nft_count,
            COUNT(*) FILTER (WHERE tx_type = 'TRANSFER')               AS transfer_count,
            AVG(usd_value)                                              AS avg_txn_usd,
            MAX(usd_value)                                              AS largest_txn_usd,
            COUNT(DISTINCT DATE_TRUNC('day', block_time))               AS active_days
        FROM transactions t
        JOIN wallets w ON (t.from_address = w.address OR t.to_address = w.address)
        JOIN profiles p ON p.id = w.profile_id
        WHERE p.user_id = $1
          AND t.block_time > NOW() - INTERVAL '90 days'
        "#,
        auth.user_id,
    )
    .fetch_optional(&state.db_read)
    .await
    .unwrap_or(None);

    Json(json!({
        "profile_id":  auth.user_id,
        "period":      "90d",
        "statistics":  stats,
    }))
}

async fn compute_portfolio(state: &AppState, profile_id: uuid::Uuid) -> Value {
    // Aggregate latest balance across all owned wallets
    let rows = sqlx::query!(
        r#"
        SELECT
            bs.token_address,
            bs.token_symbol,
            bs.chain::text,
            SUM(bs.usd_value) AS total_usd
        FROM balance_snapshots bs
        JOIN wallets w ON w.address = bs.wallet_address AND w.chain::text = bs.chain::text
        JOIN profiles p ON p.id = w.profile_id
        WHERE p.user_id = $1
          AND bs.snapshot_at = (
              SELECT MAX(snapshot_at)
              FROM balance_snapshots
              WHERE wallet_address = bs.wallet_address AND chain = bs.chain
          )
        GROUP BY bs.token_address, bs.token_symbol, bs.chain
        ORDER BY total_usd DESC
        "#,
        profile_id,
    )
    .fetch_all(&state.db_read)
    .await
    .unwrap_or_default();

    let total: f64 = rows.iter().filter_map(|r| r.total_usd).sum();

    json!({
        "profile_id":  profile_id,
        "total_usd":   total,
        "breakdown":   rows,
        "computed_at": chrono::Utc::now(),
    })
}
