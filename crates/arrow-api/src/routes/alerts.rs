use axum::{
    extract::{Extension, Path, State},
    http::StatusCode,
    response::Json,
};
use serde_json::{json, Value};
use std::sync::Arc;

use arrow_common::models::alert::CreateAlertRequest;
use crate::{middleware::auth::AuthUser, state::AppState};

const MAX_ALERTS_PER_PROFILE: i64 = 20;

pub async fn list(
    Extension(auth): Extension<AuthUser>,
    State(state): State<Arc<AppState>>,
) -> Json<Value> {
    let profile_id = get_profile_id(&state, auth.user_id).await.unwrap_or_default();
    let alerts = sqlx::query!(
        r#"
        SELECT a.id, a.name, a.alert_type::text, a.chain, a.conditions,
               a.channels, a.is_active, a.cooldown_seconds, a.created_at,
               ARRAY_AGG(aww.wallet_address) AS wallet_addresses
        FROM alerts a
        LEFT JOIN alert_wallet_watches aww ON aww.alert_id = a.id
        WHERE a.profile_id = $1
        GROUP BY a.id
        ORDER BY a.created_at DESC
        "#,
        profile_id,
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    Json(json!({ "alerts": alerts }))
}

pub async fn create(
    Extension(auth): Extension<AuthUser>,
    State(state): State<Arc<AppState>>,
    Json(req): Json<CreateAlertRequest>,
) -> Result<Json<Value>, StatusCode> {
    let profile_id = get_profile_id(&state, auth.user_id).await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Enforce per-profile alert limit
    let count: i64 = sqlx::query_scalar!(
        "SELECT COUNT(*) FROM alerts WHERE profile_id = $1",
        profile_id
    )
    .fetch_one(&state.db)
    .await
    .unwrap_or(Some(0))
    .unwrap_or(0);

    if count >= MAX_ALERTS_PER_PROFILE {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }

    let alert_id = sqlx::query_scalar!(
        r#"
        INSERT INTO alerts (id, profile_id, name, alert_type, chain, conditions, channels, cooldown_seconds)
        VALUES (gen_random_uuid(), $1, $2, $3::alert_type, $4, $5, $6, $7)
        RETURNING id
        "#,
        profile_id,
        req.name,
        format!("{:?}", req.alert_type).to_lowercase(),
        req.chain,
        serde_json::to_value(&req.conditions).unwrap(),
        serde_json::to_value(&req.channels).unwrap(),
        req.cooldown_seconds.unwrap_or(300),
    )
    .fetch_one(&state.db)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // Register wallet watches
    for address in &req.wallet_addresses {
        let chain = req.chain.as_deref().unwrap_or("solana");
        let _ = sqlx::query!(
            "INSERT INTO alert_wallet_watches (alert_id, wallet_address, chain) VALUES ($1, $2, $3::chain_type) ON CONFLICT DO NOTHING",
            alert_id,
            address,
            chain,
        )
        .execute(&state.db)
        .await;
    }

    Ok(Json(json!({ "alert_id": alert_id, "created": true })))
}

pub async fn delete_alert(
    Extension(auth): Extension<AuthUser>,
    State(state): State<Arc<AppState>>,
    Path(id): Path<uuid::Uuid>,
) -> StatusCode {
    let profile_id = match get_profile_id(&state, auth.user_id).await {
        Ok(id) => id,
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR,
    };

    let result = sqlx::query!(
        "DELETE FROM alerts WHERE id = $1 AND profile_id = $2",
        id,
        profile_id,
    )
    .execute(&state.db)
    .await;

    match result {
        Ok(r) if r.rows_affected() > 0 => StatusCode::NO_CONTENT,
        Ok(_)                           => StatusCode::NOT_FOUND,
        Err(_)                          => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

pub async fn toggle(
    Extension(auth): Extension<AuthUser>,
    State(state): State<Arc<AppState>>,
    Path(id): Path<uuid::Uuid>,
) -> Result<Json<Value>, StatusCode> {
    let profile_id = get_profile_id(&state, auth.user_id).await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let row = sqlx::query!(
        r#"
        UPDATE alerts SET is_active = NOT is_active
        WHERE id = $1 AND profile_id = $2
        RETURNING is_active
        "#,
        id,
        profile_id,
    )
    .fetch_optional(&state.db)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .ok_or(StatusCode::NOT_FOUND)?;

    Ok(Json(json!({ "is_active": row.is_active })))
}

pub async fn history(
    Extension(auth): Extension<AuthUser>,
    State(state): State<Arc<AppState>>,
) -> Json<Value> {
    let profile_id = get_profile_id(&state, auth.user_id).await.unwrap_or_default();

    let events = sqlx::query!(
        r#"
        SELECT ae.id, ae.alert_id, a.name AS alert_name, ae.triggered_at,
               ae.tx_signature, ae.delivery_status
        FROM alert_events ae
        JOIN alerts a ON a.id = ae.alert_id
        WHERE a.profile_id = $1
        ORDER BY ae.triggered_at DESC
        LIMIT 100
        "#,
        profile_id,
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    Json(json!({ "events": events }))
}

async fn get_profile_id(state: &AppState, user_id: uuid::Uuid) -> anyhow::Result<uuid::Uuid> {
    let row = sqlx::query!("SELECT id FROM profiles WHERE user_id = $1", user_id)
        .fetch_one(&state.db)
        .await?;
    Ok(row.id)
}
