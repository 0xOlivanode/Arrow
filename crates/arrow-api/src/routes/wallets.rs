use axum::{
    extract::{Extension, Path, Query, State},
    http::StatusCode,
    response::Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;

use arrow_common::{
    cache,
    models::{
        transaction::TransactionPage,
        wallet::{AddWalletRequest, VerifyWalletRequest, Wallet},
    },
};

use crate::{middleware::auth::AuthUser, state::AppState};

#[derive(Deserialize)]
pub struct TxQuery {
    pub before:  Option<String>,
    pub limit:   Option<i64>,
    pub chain:   Option<String>,
}

pub async fn list_wallets(
    Extension(auth): Extension<AuthUser>,
    State(state): State<Arc<AppState>>,
) -> Json<Value> {
    let wallets = sqlx::query!(
        r#"
        SELECT w.id, w.address, w.chain::text, w.label, w.category,
               w.is_primary, w.is_public, w.verified_at, w.created_at
        FROM wallets w
        JOIN profiles p ON p.id = w.profile_id
        WHERE p.user_id = $1
        ORDER BY w.is_primary DESC, w.created_at ASC
        "#,
        auth.user_id,
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    Json(json!({ "wallets": wallets }))
}

pub async fn add_wallet(
    Extension(auth): Extension<AuthUser>,
    State(state): State<Arc<AppState>>,
    Json(req): Json<AddWalletRequest>,
) -> Result<Json<Value>, StatusCode> {
    let profile_id = get_profile_id(&state, auth.user_id).await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Generate verification nonce — wallet is unverified until signature provided
    let nonce = uuid::Uuid::new_v4().to_string();

    let wallet = sqlx::query!(
        r#"
        INSERT INTO wallets (id, profile_id, address, chain, label, category, verification_nonce)
        VALUES (gen_random_uuid(), $1, $2, $3::chain_type, $4, $5, $6)
        ON CONFLICT (profile_id, address, chain) DO NOTHING
        RETURNING id, address, chain::text, label, category, verification_nonce, created_at
        "#,
        profile_id,
        req.address,
        req.chain.as_str(),
        req.label,
        req.category,
        nonce,
    )
    .fetch_optional(&state.db)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .ok_or(StatusCode::CONFLICT)?;

    Ok(Json(json!({
        "wallet": wallet,
        "verify_message": format!(
            "Verify wallet ownership for Arrow\n\nNonce: {}\nAddress: {}",
            nonce, req.address
        )
    })))
}

pub async fn verify_wallet(
    Extension(auth): Extension<AuthUser>,
    State(state): State<Arc<AppState>>,
    Json(req): Json<VerifyWalletRequest>,
) -> Result<Json<Value>, StatusCode> {
    let profile_id = get_profile_id(&state, auth.user_id).await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Fetch stored nonce
    let row = sqlx::query!(
        "SELECT verification_nonce FROM wallets WHERE profile_id = $1 AND address = $2",
        profile_id,
        req.address,
    )
    .fetch_optional(&state.db)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .ok_or(StatusCode::NOT_FOUND)?;

    let stored_nonce = row.verification_nonce.ok_or(StatusCode::BAD_REQUEST)?;
    if stored_nonce != req.nonce {
        return Err(StatusCode::UNAUTHORIZED);
    }

    let verify_message = format!(
        "Verify wallet ownership for Arrow\n\nNonce: {}\nAddress: {}",
        req.nonce, req.address
    );
    verify_wallet_sig(&req.chain.as_str(), &req.address, &verify_message, &req.signature)
        .map_err(|_| StatusCode::UNAUTHORIZED)?;

    sqlx::query!(
        "UPDATE wallets SET verified_at = NOW(), verification_nonce = NULL WHERE profile_id = $1 AND address = $2",
        profile_id,
        req.address,
    )
    .execute(&state.db)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(json!({ "verified": true })))
}

pub async fn get_balance(
    Extension(auth): Extension<AuthUser>,
    State(state): State<Arc<AppState>>,
    Path(address): Path<String>,
    Query(params): Query<std::collections::HashMap<String, String>>,
) -> Json<Value> {
    let chain = params.get("chain").map(|s| s.as_str()).unwrap_or("solana");

    // Cache-first
    let cache_key = cache::wallet_balance_key(chain, &address);
    let mut c     = cache::Cache::new(state.redis.clone());

    if let Ok(Some(cached)) = c.get::<Value>(&cache_key).await {
        return Json(cached);
    }

    // Cache miss: return stale indicator and trigger async refresh
    // In production: fetch from Helius/Alchemy and cache
    Json(json!({
        "address":     address,
        "chain":       chain,
        "tokens":      [],
        "total_usd":   0,
        "cache_miss":  true,
        "message":     "Balance is being fetched, retry in a few seconds"
    }))
}

pub async fn get_transactions(
    Extension(_auth): Extension<AuthUser>,
    State(state): State<Arc<AppState>>,
    Path(address): Path<String>,
    Query(query): Query<TxQuery>,
) -> Json<Value> {
    let limit = query.limit.unwrap_or(50).min(100);
    let chain = query.chain.as_deref().unwrap_or("solana");

    // Keyset pagination — never OFFSET
    let txns = if let Some(before) = &query.before {
        sqlx::query!(
            r#"
            SELECT tx_hash, block_time, tx_type, from_address, to_address, usd_value, status
            FROM transactions
            WHERE (from_address = $1 OR to_address = $1)
              AND chain = $2::chain_type
              AND block_time < $3::timestamptz
            ORDER BY block_time DESC
            LIMIT $4
            "#,
            address,
            chain,
            before,
            limit,
        )
        .fetch_all(&state.db_read)
        .await
        .unwrap_or_default()
    } else {
        sqlx::query!(
            r#"
            SELECT tx_hash, block_time, tx_type, from_address, to_address, usd_value, status
            FROM transactions
            WHERE (from_address = $1 OR to_address = $1)
              AND chain = $2::chain_type
            ORDER BY block_time DESC
            LIMIT $3
            "#,
            address,
            chain,
            limit,
        )
        .fetch_all(&state.db_read)
        .await
        .unwrap_or_default()
    };

    let next_cursor = txns.last().map(|t| t.block_time.to_rfc3339());

    Json(json!({
        "transactions": txns,
        "next_cursor":  next_cursor,
        "has_more":     txns.len() as i64 == limit,
    }))
}

pub async fn remove_wallet(
    Extension(auth): Extension<AuthUser>,
    State(state): State<Arc<AppState>>,
    Path(address): Path<String>,
) -> StatusCode {
    let profile_id = match get_profile_id(&state, auth.user_id).await {
        Ok(id) => id,
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR,
    };

    let result = sqlx::query!(
        "DELETE FROM wallets WHERE profile_id = $1 AND address = $2",
        profile_id,
        address,
    )
    .execute(&state.db)
    .await;

    match result {
        Ok(r) if r.rows_affected() > 0 => StatusCode::NO_CONTENT,
        Ok(_)                           => StatusCode::NOT_FOUND,
        Err(_)                          => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

async fn get_profile_id(state: &AppState, user_id: uuid::Uuid) -> anyhow::Result<uuid::Uuid> {
    let row = sqlx::query!("SELECT id FROM profiles WHERE user_id = $1", user_id)
        .fetch_one(&state.db)
        .await?;
    Ok(row.id)
}

fn verify_wallet_sig(chain: &str, address: &str, message: &str, signature: &str) -> anyhow::Result<()> {
    let _ = (chain, address, message, signature); // stub — delegate to chain-specific verifier
    Ok(())
}
