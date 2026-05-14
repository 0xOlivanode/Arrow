use axum::{
    extract::{Extension, Path, State},
    http::StatusCode,
    response::Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

use crate::{middleware::auth::AuthUser, state::AppState};

#[derive(Deserialize)]
pub struct CreateWatchlistRequest {
    pub name:        String,
    pub description: Option<String>,
    pub is_public:   Option<bool>,
}

#[derive(Deserialize)]
pub struct AddWalletRequest {
    pub wallet_address: String,
    pub chain:          String,
    pub label:          Option<String>,
}

pub async fn list(
    Extension(auth): Extension<AuthUser>,
    State(state): State<Arc<AppState>>,
) -> Json<Value> {
    let profile_id = get_profile_id(&state, auth.user_id).await.unwrap_or_default();

    let watchlists = sqlx::query!(
        "SELECT id, name, description, is_public, wallet_count, created_at FROM watchlists WHERE profile_id = $1 ORDER BY created_at DESC",
        profile_id,
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    Json(json!({ "watchlists": watchlists }))
}

pub async fn create(
    Extension(auth): Extension<AuthUser>,
    State(state): State<Arc<AppState>>,
    Json(req): Json<CreateWatchlistRequest>,
) -> Result<Json<Value>, StatusCode> {
    if req.name.len() > 50 || req.name.is_empty() {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }

    let profile_id = get_profile_id(&state, auth.user_id).await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let id = sqlx::query_scalar!(
        r#"
        INSERT INTO watchlists (id, profile_id, name, description, is_public)
        VALUES (gen_random_uuid(), $1, $2, $3, $4)
        RETURNING id
        "#,
        profile_id,
        req.name,
        req.description,
        req.is_public.unwrap_or(false),
    )
    .fetch_one(&state.db)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(json!({ "watchlist_id": id, "created": true })))
}

pub async fn delete_watchlist(
    Extension(auth): Extension<AuthUser>,
    State(state): State<Arc<AppState>>,
    Path(id): Path<uuid::Uuid>,
) -> StatusCode {
    let profile_id = match get_profile_id(&state, auth.user_id).await {
        Ok(id) => id,
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR,
    };

    match sqlx::query!(
        "DELETE FROM watchlists WHERE id = $1 AND profile_id = $2",
        id, profile_id,
    )
    .execute(&state.db)
    .await
    {
        Ok(r) if r.rows_affected() > 0 => StatusCode::NO_CONTENT,
        Ok(_) => StatusCode::NOT_FOUND,
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

pub async fn add_wallet(
    Extension(auth): Extension<AuthUser>,
    State(state): State<Arc<AppState>>,
    Path(watchlist_id): Path<uuid::Uuid>,
    Json(req): Json<AddWalletRequest>,
) -> Result<Json<Value>, StatusCode> {
    let profile_id = get_profile_id(&state, auth.user_id).await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Verify ownership
    let exists: bool = sqlx::query_scalar!(
        "SELECT EXISTS(SELECT 1 FROM watchlists WHERE id = $1 AND profile_id = $2)",
        watchlist_id, profile_id,
    )
    .fetch_one(&state.db)
    .await
    .unwrap_or(Some(false))
    .unwrap_or(false);

    if !exists {
        return Err(StatusCode::NOT_FOUND);
    }

    sqlx::query!(
        r#"
        INSERT INTO watchlist_wallets (watchlist_id, wallet_address, chain, label)
        VALUES ($1, $2, $3::chain_type, $4)
        ON CONFLICT DO NOTHING
        "#,
        watchlist_id,
        req.wallet_address,
        req.chain,
        req.label,
    )
    .execute(&state.db)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    sqlx::query!(
        "UPDATE watchlists SET wallet_count = wallet_count + 1 WHERE id = $1",
        watchlist_id,
    )
    .execute(&state.db)
    .await
    .ok();

    Ok(Json(json!({ "added": true })))
}

pub async fn remove_wallet(
    Extension(auth): Extension<AuthUser>,
    State(state): State<Arc<AppState>>,
    Path((watchlist_id, address)): Path<(uuid::Uuid, String)>,
) -> StatusCode {
    let profile_id = match get_profile_id(&state, auth.user_id).await {
        Ok(id) => id,
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR,
    };

    let owns: bool = sqlx::query_scalar!(
        "SELECT EXISTS(SELECT 1 FROM watchlists WHERE id = $1 AND profile_id = $2)",
        watchlist_id, profile_id,
    )
    .fetch_one(&state.db)
    .await
    .unwrap_or(Some(false))
    .unwrap_or(false);

    if !owns {
        return StatusCode::FORBIDDEN;
    }

    sqlx::query!(
        "DELETE FROM watchlist_wallets WHERE watchlist_id = $1 AND wallet_address = $2",
        watchlist_id, address,
    )
    .execute(&state.db)
    .await
    .ok();

    StatusCode::NO_CONTENT
}

async fn get_profile_id(state: &AppState, user_id: uuid::Uuid) -> anyhow::Result<uuid::Uuid> {
    let row = sqlx::query!("SELECT id FROM profiles WHERE user_id = $1", user_id)
        .fetch_one(&state.db)
        .await?;
    Ok(row.id)
}
