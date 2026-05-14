use axum::{
    extract::{Extension, Path, State},
    http::StatusCode,
    response::Json,
};
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;

use arrow_common::cache;
use crate::{middleware::auth::AuthUser, state::AppState};

pub async fn follow(
    Extension(auth): Extension<AuthUser>,
    State(state): State<Arc<AppState>>,
    Path(username): Path<String>,
) -> Result<Json<Value>, StatusCode> {
    let follower_profile_id = get_profile_id(&state, auth.user_id).await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let followee = sqlx::query!(
        "SELECT id FROM profiles WHERE username = $1 AND is_public = true",
        username,
    )
    .fetch_optional(&state.db)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .ok_or(StatusCode::NOT_FOUND)?;

    if follower_profile_id == followee.id {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }

    sqlx::query!(
        r#"
        INSERT INTO profile_follows (follower_id, followee_id)
        VALUES ($1, $2)
        ON CONFLICT DO NOTHING
        "#,
        follower_profile_id,
        followee.id,
    )
    .execute(&state.db)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(json!({ "following": true })))
}

pub async fn unfollow(
    Extension(auth): Extension<AuthUser>,
    State(state): State<Arc<AppState>>,
    Path(username): Path<String>,
) -> Result<StatusCode, StatusCode> {
    let follower_profile_id = get_profile_id(&state, auth.user_id).await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let followee = sqlx::query!(
        "SELECT id FROM profiles WHERE username = $1",
        username,
    )
    .fetch_optional(&state.db)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .ok_or(StatusCode::NOT_FOUND)?;

    sqlx::query!(
        "DELETE FROM profile_follows WHERE follower_id = $1 AND followee_id = $2",
        follower_profile_id,
        followee.id,
    )
    .execute(&state.db)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn followers(
    Extension(auth): Extension<AuthUser>,
    State(state): State<Arc<AppState>>,
) -> Json<Value> {
    let profile_id = get_profile_id(&state, auth.user_id).await.unwrap_or_default();

    let followers = sqlx::query!(
        r#"
        SELECT p.username, p.reputation_score, pf.created_at AS followed_at
        FROM profile_follows pf
        JOIN profiles p ON p.id = pf.follower_id
        WHERE pf.followee_id = $1
        ORDER BY pf.created_at DESC
        LIMIT 100
        "#,
        profile_id,
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    Json(json!({ "followers": followers }))
}

pub async fn following(
    Extension(auth): Extension<AuthUser>,
    State(state): State<Arc<AppState>>,
) -> Json<Value> {
    let profile_id = get_profile_id(&state, auth.user_id).await.unwrap_or_default();

    let following = sqlx::query!(
        r#"
        SELECT p.username, p.reputation_score, pf.created_at AS followed_at
        FROM profile_follows pf
        JOIN profiles p ON p.id = pf.followee_id
        WHERE pf.follower_id = $1
        ORDER BY pf.created_at DESC
        LIMIT 100
        "#,
        profile_id,
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    Json(json!({ "following": following }))
}

pub async fn get_feed(
    Extension(auth): Extension<AuthUser>,
    State(state): State<Arc<AppState>>,
) -> Json<Value> {
    let profile_id = get_profile_id(&state, auth.user_id).await.unwrap_or_default();
    let cache_key  = cache::feed_key(&profile_id.to_string(), 0);
    let mut c      = cache::Cache::new(state.redis.clone());

    if let Ok(Some(cached)) = c.get::<Value>(&cache_key).await {
        return Json(cached);
    }

    // Activity from followed profiles' public wallets
    let feed = sqlx::query!(
        r#"
        SELECT t.tx_hash, t.tx_type, t.from_address, t.to_address,
               t.usd_value, t.block_time, t.chain::text,
               w.label AS wallet_label, p.username
        FROM transactions t
        JOIN wallets w ON (t.from_address = w.address OR t.to_address = w.address)
        JOIN profiles p ON p.id = w.profile_id
        JOIN profile_follows pf ON pf.followee_id = p.id
        WHERE pf.follower_id = $1
          AND w.is_public = true
          AND t.block_time > NOW() - INTERVAL '7 days'
        ORDER BY t.block_time DESC
        LIMIT 50
        "#,
        profile_id,
    )
    .fetch_all(&state.db_read)
    .await
    .unwrap_or_default();

    let result = json!({ "feed": feed, "computed_at": chrono::Utc::now() });
    let _ = c.set(&cache_key, &result, Duration::from_secs(30)).await;

    Json(result)
}

async fn get_profile_id(state: &AppState, user_id: uuid::Uuid) -> anyhow::Result<uuid::Uuid> {
    let row = sqlx::query!("SELECT id FROM profiles WHERE user_id = $1", user_id)
        .fetch_one(&state.db)
        .await?;
    Ok(row.id)
}
