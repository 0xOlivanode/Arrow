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
pub struct UpdateProfileRequest {
    pub username:  Option<String>,
    pub bio:       Option<String>,
    pub is_public: Option<bool>,
}

pub async fn get_me(
    Extension(auth): Extension<AuthUser>,
    State(state): State<Arc<AppState>>,
) -> Json<Value> {
    let row = sqlx::query!(
        r#"
        SELECT p.id, p.username, p.bio, p.is_public, p.reputation_score, p.created_at,
               COUNT(w.id) AS wallet_count
        FROM profiles p
        LEFT JOIN wallets w ON w.profile_id = p.id
        WHERE p.user_id = $1
        GROUP BY p.id
        "#,
        auth.user_id,
    )
    .fetch_optional(&state.db)
    .await
    .unwrap_or(None);

    Json(json!({ "profile": row }))
}

pub async fn update_profile(
    Extension(auth): Extension<AuthUser>,
    State(state): State<Arc<AppState>>,
    Json(req): Json<UpdateProfileRequest>,
) -> Result<Json<Value>, StatusCode> {
    if let Some(ref username) = req.username {
        if username.len() > 32 || username.is_empty() {
            return Err(StatusCode::UNPROCESSABLE_ENTITY);
        }
    }

    let row = sqlx::query!(
        r#"
        UPDATE profiles
        SET username  = COALESCE($1, username),
            bio       = COALESCE($2, bio),
            is_public = COALESCE($3, is_public),
            updated_at = NOW()
        WHERE user_id = $4
        RETURNING id, username, bio, is_public, updated_at
        "#,
        req.username,
        req.bio,
        req.is_public,
        auth.user_id,
    )
    .fetch_optional(&state.db)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .ok_or(StatusCode::NOT_FOUND)?;

    Ok(Json(json!({ "profile": row })))
}

pub async fn get_public_profile(
    State(state): State<Arc<AppState>>,
    Path(username): Path<String>,
) -> Result<Json<Value>, StatusCode> {
    let profile = sqlx::query!(
        r#"
        SELECT p.id, p.username, p.bio, p.reputation_score, p.follower_count, p.created_at
        FROM profiles p
        WHERE p.username = $1 AND p.is_public = true
        "#,
        username,
    )
    .fetch_optional(&state.db)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .ok_or(StatusCode::NOT_FOUND)?;

    // Only expose public wallets
    let wallets = sqlx::query!(
        "SELECT address, chain::text, label FROM wallets WHERE profile_id = $1 AND is_public = true",
        profile.id,
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    Ok(Json(json!({
        "profile": profile,
        "wallets": wallets,
    })))
}
